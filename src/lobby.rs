//! Host-ordered control messages. File transfers use separate streams.
pub(crate) mod presence;
use anyhow::{Context, Result, anyhow, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use shortroom::{
    BROADCAST, Compat, End, GuestEvent, GuestRoom, HOST_SLOT, Hello, HostConfig, HostEvent,
    HostRoom, JoinError, JoinOptions, MAX_SLOTS, Member, Node, NodeOptions, Refusal, RequestToken,
    RoomCode, ShortCode, code,
};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub(crate) const COOLDOWN: Duration = Duration::from_secs(3);
// Local commands have an independent receiver. This is just an upper bound
// on how long an idle network listener can hold the room open after leaving.
const CLOSE_WAIT: Duration = Duration::from_millis(100);

fn compat() -> Compat {
    Compat::new("clipsync/2").with_field("signal", "1")
}

pub fn valid_invite(text: &str) -> bool {
    text.len() <= 4096
        && (ShortCode::parse(text).is_some() || RoomCode::decode(text.trim()).is_ok())
}

pub(crate) fn nickname(name: &str) -> Result<&str> {
    let name = name.trim();
    ensure!(
        (1..=18).contains(&name.chars().count())
            && !name.chars().any(|c| c.is_control()
                || matches!(c,
                '\u{061c}' | '\u{200b}' | '\u{200e}'..='\u{200f}' |
                '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'))
            && name
                .chars()
                .any(|c| !c.is_whitespace() && c != '\u{200c}' && c != '\u{200d}'),
        "Use a nickname of 1–18 visible characters."
    );
    Ok(name)
}

fn checked_roster(mut members: Vec<Member>, me: u8) -> Result<Vec<Member>> {
    let mut seen = [false; MAX_SLOTS as usize + 1];
    for member in &mut members {
        let slot = usize::from(member.slot);
        ensure!(
            slot > 0 && slot < seen.len() && !seen[slot],
            "Invalid lobby roster."
        );
        seen[slot] = true;
        // A peer using a different client can supply an arbitrary nickname.
        // Keep it out of the roster and notifications if it could spoof text.
        if nickname(&member.name).is_err() {
            member.name = format!("Player {}", member.slot);
        } else {
            member.name = member.name.trim().to_owned();
        }
    }
    ensure!(
        seen[HOST_SLOT as usize] && seen.get(me as usize) == Some(&true),
        "Incomplete lobby roster."
    );
    Ok(members)
}

fn join_error(error: JoinError) -> anyhow::Error {
    // Refusals can include arbitrary strings from the remote host.
    anyhow!(match error {
        JoinError::Refused(Refusal::Full, _) => "This lobby is full.",
        JoinError::Refused(Refusal::Closed, _) => "The lobby is locked. Ask the host to unlock it.",
        JoinError::Refused(Refusal::Kicked, _) => "The host removed you from this lobby.",
        JoinError::Refused(Refusal::Secret, _) =>
            "This invite expired. Ask the host for a new one.",
        JoinError::Refused(..) =>
            "Cannot join. Check that everyone is using the same ClipSync version.",
        _ => "Couldn’t reach the host. Check your connection and ask for a fresh invite.",
    })
}

pub enum Action {
    Clip,
    Lock(bool),
    Remove(u8, String),
}

pub enum Event {
    Members(Vec<Member>),
    Save(u8),
    Busy,
    Locked(bool),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Signal {
    id: u64,
    from: u8,
}

#[derive(Default)]
struct Gate {
    last: Option<Instant>,
    id: u64,
}

impl Gate {
    fn accept(&mut self, signal: &Signal, now: Instant) -> bool {
        if signal.id <= self.id || !(HOST_SLOT..=MAX_SLOTS).contains(&signal.from) {
            return false;
        }
        self.id = signal.id;
        if self
            .last
            .is_some_and(|then| now.duration_since(then) < COOLDOWN)
        {
            return false;
        }
        self.last = Some(now);
        true
    }
}

enum Link {
    Host(HostRoom),
    Guest(GuestRoom),
}

pub struct Lobby {
    link: Link,
    gate: Mutex<Gate>,
    published: Option<ShortCode>,
}

pub struct Welcome {
    pub me: u8,
    pub code: String,
    pub invite: String,
    pub members: Vec<Member>,
}

impl Lobby {
    pub fn open(
        name: &str,
        invite: Option<&str>,
        active: impl Fn() -> bool,
    ) -> Result<(Self, Welcome)> {
        let name = nickname(name)?;
        if let Some(text) = invite {
            ensure!(valid_invite(text), "Check the six-character lobby code.");
        }
        ensure!(active(), "Connection canceled.");
        #[cfg(not(test))]
        let node =
            Node::start(NodeOptions::default()).context("Could not start the lobby network.")?;
        #[cfg(not(test))]
        let (discovery, addrs) = (&node as &dyn code::ShortStore, vec![]);
        #[cfg(test)]
        let node = tests::local_node();
        #[cfg(test)]
        let (discovery, addrs) = tests::local_discovery(&node, invite.is_none());
        ensure!(active(), "Connection canceled.");
        let (link, published, display, full) = match invite {
            None => {
                let host = node.host(HostConfig {
                    compat: compat(),
                    name: name.into(),
                    capacity: MAX_SLOTS,
                })?;
                let full = host.code().encode();
                // If short-code lookup is down, a full invite can still connect via iroh.
                let short = code::publish_short(discovery, &host.code()).ok();
                let display = short.as_ref().map(ShortCode::text).unwrap_or_default();
                (Link::Host(host), short, display, full)
            }
            Some(text) => {
                let text = text.trim();
                let resolved = code::resolve_code(discovery, text).map_err(|_| {
                    anyhow!("Couldn’t find that lobby. Ask the host for a full invite.")
                })?;
                ensure!(active(), "Connection canceled.");
                let guest = node
                    .join(
                        &resolved,
                        &Hello::new(compat(), name),
                        &JoinOptions {
                            timeout: Duration::from_secs(16),
                            addrs,
                        },
                    )
                    .map_err(join_error)?;
                let display = ShortCode::parse(text).map(|s| s.text()).unwrap_or_default();
                (Link::Guest(guest), None, display, resolved.encode())
            }
        };
        let lobby = Self {
            link,
            gate: Mutex::default(),
            published: if cfg!(test) { None } else { published },
        };
        let welcome = Welcome {
            me: lobby.slot(),
            code: display,
            invite: full,
            members: checked_roster(lobby.members(), lobby.slot())?,
        };
        Ok((lobby, welcome))
    }

    pub(crate) fn members(&self) -> Vec<Member> {
        match &self.link {
            Link::Host(h) => h.members().into_iter().map(|m| m.member).collect(),
            Link::Guest(g) => g.roster(),
        }
    }

    pub(crate) fn connection(&self, slot: u8) -> Option<iroh::endpoint::Connection> {
        match &self.link {
            Link::Host(h) => h.guest_connection(slot),
            Link::Guest(g) => (slot == HOST_SLOT).then(|| g.host_connection()),
        }
    }

    pub(crate) fn slot(&self) -> u8 {
        match &self.link {
            Link::Host(_) => HOST_SLOT,
            Link::Guest(g) => g.slot(),
        }
    }

    fn announce(&self, host: &HostRoom, request: Option<&RequestToken>) -> Option<Event> {
        // A keyboard shortcut and a guest request may arrive at the same time.
        // Assign the sequence number and send the notice under the same lock.
        let mut gate = self.gate.lock().unwrap();
        let slot = match request {
            None => HOST_SLOT,
            Some(request) if host.request_current(request) => request.slot(),
            Some(_) => return None,
        };
        let signal = Signal {
            id: gate.id.checked_add(1)?,
            from: slot,
        };
        if !gate.accept(&signal, Instant::now()) {
            return None;
        }
        // A reliable host notice also goes back to the sender. A guest never
        // saves optimistically, so a near-simultaneous second key is harmless.
        let _ = host.notify(BROADCAST, &json!(signal));
        Some(Event::Save(slot))
    }

    pub fn action(&self, action: Action) -> Result<Option<Event>> {
        match (&self.link, action) {
            (Link::Host(h), Action::Clip) => {
                Ok(Some(self.announce(h, None).unwrap_or(Event::Busy)))
            }
            (Link::Guest(g), Action::Clip) => {
                let reply = g
                    .request(json!("save"), Duration::from_secs(2))
                    .map_err(|_| anyhow!("The host didn’t respond. Check your connection."))?;
                match reply {
                    Value::Bool(accepted) => Ok((!accepted).then_some(Event::Busy)),
                    _ => bail!("Unexpected reply from the host."),
                }
            }
            (Link::Host(h), Action::Lock(locked)) => {
                h.set_open(!locked);
                let _ = h.notify(BROADCAST, &json!({"locked":locked}));
                Ok(Some(Event::Locked(locked)))
            }
            (Link::Host(h), Action::Remove(id, peer)) if id != HOST_SLOT => {
                // Serialize removal with generation checks and broadcasts.
                let _gate = self.gate.lock().unwrap();
                ensure!(
                    h.kick_peer(id, &peer, "Removed by host"),
                    "The player has already left."
                );
                Ok(None)
            }
            _ => bail!("Only the host can manage other players."),
        }
    }

    pub fn next_event(&self, active: impl Fn() -> bool) -> Result<Option<Event>> {
        Ok(match &self.link {
            Link::Host(h) => match h.event(CLOSE_WAIT) {
                Some(HostEvent::Joined { .. } | HostEvent::Left { .. }) => {
                    Some(Event::Members(checked_roster(self.members(), HOST_SLOT)?))
                }
                Some(HostEvent::Request { request, body }) => {
                    let result = if active() && body == "save" {
                        self.announce(h, Some(&request))
                    } else {
                        None
                    };
                    let _ = h.reply(&request, Value::Bool(result.is_some()));
                    result
                }
                _ => None,
            },
            Link::Guest(g) => match g.event(CLOSE_WAIT) {
                Some(GuestEvent::Roster(members)) => {
                    Some(Event::Members(checked_roster(members, g.slot())?))
                }
                Some(GuestEvent::Notice(body)) => {
                    if let Some(locked) = body.get("locked").and_then(Value::as_bool) {
                        return Ok(Some(Event::Locked(locked)));
                    }
                    let Ok(signal) = serde_json::from_value::<Signal>(body) else {
                        return Ok(None);
                    };
                    if !active()
                        || g.ended().is_some()
                        || !g.roster().iter().any(|m| m.slot == signal.from)
                    {
                        return Ok(None);
                    }
                    self.gate
                        .lock()
                        .unwrap()
                        .accept(&signal, Instant::now())
                        .then_some(Event::Save(signal.from))
                }
                Some(GuestEvent::Ended(End::Kicked(_))) => {
                    bail!("The host removed you from this lobby.")
                }
                Some(GuestEvent::Ended(End::HostClosed)) => bail!("The host ended the lobby."),
                Some(GuestEvent::Ended(_)) => bail!("Connection lost. Use your invite to rejoin."),
                _ => None,
            },
        })
    }
}

impl Drop for Lobby {
    fn drop(&mut self) {
        if let Link::Host(host) = &self.link {
            host.set_open(false);
            let Some(short) = self.published.take() else {
                return;
            };
            // Close live connections immediately. Discovery cleanup can finish in the background.
            let node = host.node().clone();
            let _ = std::thread::Builder::new()
                .name("withdraw".into())
                .spawn(move || {
                    let _ = code::withdraw_short(&node, &short);
                });
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
