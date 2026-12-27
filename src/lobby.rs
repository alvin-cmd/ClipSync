//! Host-ordered control messages. File transfers use separate streams.
pub(crate) mod presence;
use anyhow::{Context, Result, anyhow, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use shortroom::{
    BROADCAST, Compat, End, GuestEvent, GuestRoom, HOST_SLOT, Hello, HostConfig, HostEvent,
    HostRoom, JoinError, JoinOptions, MAX_SLOTS, Member, Node, NodeOptions, Refusal, RequestToken,
    RoomCode, ShortCode, ShortKeys, code,
};
use std::collections::BTreeSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub(crate) const COOLDOWN: Duration = Duration::from_secs(3);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(2);
// Two saves accepted three seconds apart can arrive closer together if
// the second takes a faster route. Hold it briefly to respect local cooldown.
const JITTER: Duration = Duration::from_millis(500);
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
                '\u{00ad}' | '\u{034f}' | '\u{061c}' | '\u{115f}'..='\u{1160}' |
                '\u{17b4}'..='\u{17b5}' | '\u{180e}' | '\u{200b}' | '\u{200e}'..='\u{200f}' |
                '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' |
                '\u{feff}' | '\u{ffa0}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}'))
            && name.chars().any(|c| !c.is_whitespace()
                && !matches!(c, '\u{200c}' | '\u{200d}' |
                    '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}')),
        "Use a nickname of 1–18 visible characters."
    );
    Ok(name)
}

fn checked_roster(mut members: Vec<Member>, me: u8) -> Result<Vec<Member>> {
    // Keep emoji and joined text readable but don't let invisible joiners
    // or presentation variants hide a collision in the recipient list.
    fn label_key(name: &str) -> String {
        name.chars()
            .filter(|c| {
                !matches!(c, '\u{200c}' | '\u{200d}' |
                '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}')
            })
            .collect::<String>()
            .trim()
            .to_lowercase()
    }
    let mut seen = [false; MAX_SLOTS as usize + 1];
    let mut names = BTreeSet::new();
    members.sort_unstable_by_key(|m| m.slot);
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
        // Keep default nicknames usable for multiple friends. Give each
        // collision a distinct label, even if a literal suffix was taken.
        if !names.insert(label_key(&member.name)) {
            for n in 1..=usize::from(MAX_SLOTS) {
                let prefix: String = member.name.chars().take(16 - n).collect();
                let name = format!("{} {}{}", prefix.trim_end(), "#".repeat(n), member.slot);
                if names.insert(label_key(&name)) {
                    member.name = name;
                    break;
                }
            }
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
    pending: Option<Pending>,
}

struct Pending {
    due: Instant,
    received: Instant,
    slot: u8,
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

    fn receive(&mut self, signal: &Signal, received: Instant, now: Instant) -> bool {
        let previous = self.id;
        if self.accept(signal, now) {
            self.pending = None;
            return true;
        }
        if self.id > previous
            && self.pending.is_none()
            && let Some(due) = self.last.map(|last| last + COOLDOWN)
            && due.saturating_duration_since(now) <= JITTER
        {
            self.pending = Some(Pending {
                due,
                received,
                slot: signal.from,
            });
        }
        false
    }
}

enum Link {
    Host(HostRoom),
    Guest(GuestRoom),
}

pub struct Lobby {
    link: Link,
    gate: Mutex<Gate>,
    published: Option<ShortKeys>,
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
        let discovery = &node.discovery_while(&active) as &dyn code::ShortStore;
        #[cfg(test)]
        let node = tests::local_node();
        #[cfg(test)]
        let discovery = tests::local_discovery();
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
                #[cfg(test)]
                tests::register_host(&node);
                let mut display = String::new();
                let mut published = None;
                if let Ok(short) = ShortCode::random() {
                    let keys = short.keys();
                    if active()
                        && let Ok(sealed) = keys.seal(&host.code())
                        && discovery.publish(keys.signing, sealed).is_ok()
                    {
                        display = short.text();
                        // Retain the derived keys for a cheap background withdrawal.
                        published = Some(keys);
                    }
                }
                (Link::Host(host), published, display, full)
            }
            Some(text) => {
                let text = text.trim();
                let resolved = code::resolve_code(discovery, text).map_err(|_| {
                    anyhow!("Couldn’t find that lobby. Ask the host for a full invite.")
                })?;
                ensure!(active(), "Connection canceled.");
                #[cfg(not(test))]
                let addrs = vec![];
                #[cfg(test)]
                let addrs = tests::addresses(&resolved)?;
                let guest = node
                    .join_while(
                        &resolved,
                        &Hello::new(compat(), name),
                        &JoinOptions {
                            timeout: Duration::from_secs(16),
                            addrs,
                        },
                        &active,
                    )
                    .map_err(join_error)?;
                let display = ShortCode::parse(text).map(|s| s.text()).unwrap_or_default();
                (Link::Guest(guest), None, display, resolved.encode())
            }
        };
        let lobby = Self {
            link,
            gate: Mutex::default(),
            published,
        };
        ensure!(active(), "Connection canceled.");
        ensure!(
            lobby.is_live(),
            "The lobby connection closed while joining."
        );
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
            Link::Host(h) => h.roster(),
            Link::Guest(g) => g.roster(),
        }
    }

    pub(crate) fn matches_audience(&self, audience: &[(u8, String)]) -> bool {
        match &self.link {
            Link::Host(h) => h.matches_audience(audience),
            Link::Guest(g) => g.matches_audience(audience),
        }
    }

    pub(crate) fn is_live(&self) -> bool {
        match &self.link {
            Link::Host(_) => true,
            Link::Guest(g) => g.is_live(),
        }
    }

    pub(crate) fn disconnect_guest(&self) {
        if let Link::Guest(g) = &self.link {
            g.disconnect();
        }
    }

    pub(crate) fn connection(&self, slot: u8) -> Option<iroh::endpoint::Connection> {
        match &self.link {
            Link::Host(h) => h.guest_connection(slot),
            Link::Guest(g) => (slot == HOST_SLOT && g.is_live()).then(|| g.host_connection()),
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
        let slot = request.map_or(HOST_SLOT, RequestToken::slot);
        let signal = Signal {
            id: gate.id.checked_add(1)?,
            from: slot,
        };
        let now = Instant::now();
        if gate
            .last
            .is_some_and(|then| now.duration_since(then) < COOLDOWN)
        {
            return None;
        }
        // A reliable host notice also goes back to the sender. A guest never
        // saves optimistically, so a near-simultaneous second key is harmless.
        let deadline = request.map_or(now, RequestToken::received_at) + REQUEST_TIMEOUT;
        if !host.broadcast_checked(request, Some(deadline), &json!(signal)) {
            return None;
        }
        gate.id = signal.id;
        gate.last = Some(now);
        Some(Event::Save(slot))
    }

    pub fn action(&self, action: Action) -> Result<Option<Event>> {
        match (&self.link, action) {
            (Link::Host(h), Action::Clip) => {
                Ok(Some(self.announce(h, None).unwrap_or(Event::Busy)))
            }
            (Link::Guest(g), Action::Clip) => {
                ensure!(g.is_live(), "The lobby connection closed.");
                let reply = g
                    .request(json!("save"), REQUEST_TIMEOUT)
                    .map_err(|_| anyhow!("The host didn’t respond. Check your connection."))?;
                match reply {
                    Value::Bool(accepted) => Ok((!accepted).then_some(Event::Busy)),
                    _ => bail!("Unexpected reply from the host."),
                }
            }
            (Link::Host(h), Action::Lock(locked)) => {
                let _gate = self.gate.lock().unwrap();
                h.set_open(!locked);
                let _ = h.broadcast_checked(None, None, &json!({"locked":locked}));
                Ok(Some(Event::Locked(locked)))
            }
            (Link::Host(h), Action::Remove(id, peer)) if id != HOST_SLOT => {
                // Serialize removal with generation checks and broadcasts.
                let _gate = self.gate.lock().unwrap();
                ensure!(
                    h.kick_peer_and_lock(id, &peer, "Removed by host"),
                    "The player has already left."
                );
                let _ = h.broadcast_checked(None, None, &json!({"locked":true}));
                Ok(Some(Event::Locked(true)))
            }
            _ => bail!("Only the host can manage other players."),
        }
    }

    #[cfg(test)]
    pub fn next_event(&self, active: impl Fn() -> bool) -> Result<Option<Event>> {
        self.next_event_since(active, |_| true)
    }

    pub fn next_event_since(
        &self,
        active: impl Fn() -> bool,
        eligible: impl Fn(Instant) -> bool,
    ) -> Result<Option<Event>> {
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
                    // A host can pause its recorder and still serve other players.
                    result.filter(|_| eligible(request.received_at()))
                }
                _ => None,
            },
            Link::Guest(g) => self.guest_event(g, active, eligible)?,
        })
    }

    fn guest_event(
        &self,
        g: &GuestRoom,
        active: impl Fn() -> bool,
        eligible: impl Fn(Instant) -> bool,
    ) -> Result<Option<Event>> {
        if let Some(end) = g.ended() {
            return Err(end_error(end));
        }
        ensure!(
            g.counts().events_dropped == 0,
            "Too many lobby updates. Rejoin to refresh."
        );
        let wait = {
            let mut gate = self.gate.lock().unwrap();
            let now = Instant::now();
            if let Some(pending) = gate.pending.take() {
                if pending.due <= now {
                    if active()
                        && g.is_live()
                        && eligible(pending.received)
                        && pending.received.elapsed() < REQUEST_TIMEOUT
                        && g.member_since(pending.slot, pending.received)
                    {
                        gate.last = Some(now);
                        return Ok(Some(Event::Save(pending.slot)));
                    }
                    return Ok(None);
                }
                let left = pending.due - now;
                gate.pending = Some(pending);
                CLOSE_WAIT.min(left)
            } else {
                CLOSE_WAIT
            }
        };
        let Some((event, received)) = g.timed_event(wait) else {
            return Ok(None);
        };
        if let Some(end) = g.ended() {
            return Err(end_error(end));
        }
        Ok(match event {
            GuestEvent::Roster(members) => Some(Event::Members(checked_roster(members, g.slot())?)),
            GuestEvent::Notice(body) => {
                if body.as_object().is_some_and(|v| v.len() == 1)
                    && let Some(locked) = body.get("locked").and_then(Value::as_bool)
                {
                    return Ok(Some(Event::Locked(locked)));
                }
                let Ok(signal) = serde_json::from_value::<Signal>(body) else {
                    return Ok(None);
                };
                if !active()
                    || !g.is_live()
                    || !eligible(received)
                    || received.elapsed() >= REQUEST_TIMEOUT
                {
                    return Ok(None);
                }
                if !g.member_since(signal.from, received) {
                    return Ok(None);
                }
                self.gate
                    .lock()
                    .unwrap()
                    .receive(&signal, received, Instant::now())
                    .then_some(Event::Save(signal.from))
            }
            GuestEvent::Ended(end) => return Err(end_error(end)),
            _ => None,
        })
    }
}

fn end_error(end: End) -> anyhow::Error {
    anyhow!(match end {
        End::Kicked(_) => "The host removed you from this lobby.",
        End::HostClosed => "The host ended the lobby.",
        _ => "Connection lost. Use your invite to rejoin.",
    })
}

impl Drop for Lobby {
    fn drop(&mut self) {
        if let Link::Host(host) = &self.link {
            host.set_open(false);
            #[cfg(test)]
            {
                tests::unregister_host(&host.code());
                if let Some(keys) = self.published.take() {
                    let _ = keys.withdraw(tests::local_discovery());
                }
            }
            // Close live connections immediately. Discovery cleanup can finish in the background.
            #[cfg(not(test))]
            if let Some(keys) = self.published.take() {
                let node = host.node().clone();
                let _ = std::thread::Builder::new()
                    .name("withdraw".into())
                    .spawn(move || {
                        let _ = keys.withdraw(&node);
                    });
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
