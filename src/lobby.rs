//! Small, host-ordered control messages. Recordings never enter the room.
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use shortroom::{
    BROADCAST, Compat, GuestEvent, GuestRoom, HOST_SLOT, Hello, HostConfig, HostEvent, HostRoom,
    JoinOptions, MAX_SLOTS, Member, Node, NodeOptions, RoomCode, ShortCode, code,
};
use std::time::{Duration, Instant};

const COOLDOWN: Duration = Duration::from_secs(3);
const FRAME_WAIT: Duration = Duration::from_millis(25);

fn compat() -> Compat {
    Compat::new("clipsync/1").with_field("signal", "1")
}

pub fn valid_invite(text: &str) -> bool {
    ShortCode::parse(text).is_some() || RoomCode::decode(text.trim()).is_ok()
}

pub enum Action {
    Clip,
    Lock(bool),
    Remove(u8),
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
    gate: Gate,
    published: Option<ShortCode>,
}

pub struct Welcome {
    pub me: u8,
    pub code: String,
    pub invite: String,
    pub members: Vec<Member>,
}

impl Lobby {
    pub fn open(name: &str, invite: Option<&str>) -> Result<(Self, Welcome)> {
        let name = name.trim();
        ensure!(
            !name.is_empty() && name.chars().count() <= 18,
            "Use a nickname of 1–18 characters."
        );
        if let Some(text) = invite {
            ensure!(valid_invite(text), "Check the six-character lobby code.");
        }
        #[cfg(not(test))]
        let node =
            Node::start(NodeOptions::default()).context("Could not start the lobby network.")?;
        #[cfg(not(test))]
        let (discovery, addrs) = (&node as &dyn code::ShortStore, vec![]);
        #[cfg(test)]
        let node = tests::local_node();
        #[cfg(test)]
        let (discovery, addrs) = tests::local_discovery(&node, invite.is_none());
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
                let resolved = code::resolve_code(discovery, text)
                    .context("Couldn't find that lobby. Ask the host for a full invite.")?;
                let guest = node
                    .join(
                        &resolved,
                        &Hello::new(compat(), name),
                        &JoinOptions {
                            timeout: Duration::from_secs(16),
                            addrs,
                        },
                    )
                    .context("Couldn't join the lobby")?;
                let display = ShortCode::parse(text).map(|s| s.text()).unwrap_or_default();
                (Link::Guest(guest), None, display, resolved.encode())
            }
        };
        let lobby = Self {
            link,
            gate: Gate::default(),
            published: if cfg!(test) { None } else { published },
        };
        let welcome = Welcome {
            me: lobby.slot(),
            code: display,
            invite: full,
            members: lobby.members(),
        };
        Ok((lobby, welcome))
    }

    fn members(&self) -> Vec<Member> {
        match &self.link {
            Link::Host(h) => h.members().into_iter().map(|m| m.member).collect(),
            Link::Guest(g) => g.roster(),
        }
    }

    fn slot(&self) -> u8 {
        match &self.link {
            Link::Host(_) => HOST_SLOT,
            Link::Guest(g) => g.slot(),
        }
    }

    fn announce(host: &HostRoom, gate: &mut Gate, slot: u8) -> Option<Event> {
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

    pub fn action(&mut self, action: Action) -> Result<Option<Event>> {
        match (&self.link, action) {
            (Link::Host(h), Action::Clip) => Ok(Some(
                Self::announce(h, &mut self.gate, HOST_SLOT).unwrap_or(Event::Busy),
            )),
            (Link::Guest(g), Action::Clip) => {
                let reply = g
                    .request(json!("save"), Duration::from_secs(2))
                    .context("Host didn't answer")?;
                Ok((reply != Value::Bool(true)).then_some(Event::Busy))
            }
            (Link::Host(h), Action::Lock(locked)) => {
                h.set_open(!locked);
                Ok(Some(Event::Locked(locked)))
            }
            (Link::Host(h), Action::Remove(id)) if id != HOST_SLOT => {
                ensure!(h.kick(id, "Removed by host"), "Player already left.");
                Ok(None)
            }
            _ => Ok(None),
        }
    }

    pub fn next_event(&mut self) -> Result<Option<Event>> {
        Ok(match &self.link {
            Link::Host(h) => match h.event(FRAME_WAIT) {
                Some(HostEvent::Joined { .. } | HostEvent::Left { .. }) => {
                    Some(Event::Members(self.members()))
                }
                Some(HostEvent::Request { request, body }) => {
                    let result = if body == "save" && h.request_current(&request) {
                        Self::announce(h, &mut self.gate, request.slot())
                    } else {
                        None
                    };
                    let _ = h.reply(&request, Value::Bool(result.is_some()));
                    result
                }
                _ => None,
            },
            Link::Guest(g) => match g.event(FRAME_WAIT) {
                Some(GuestEvent::Roster(members)) => Some(Event::Members(members)),
                Some(GuestEvent::Notice(body)) => {
                    let Ok(signal) = serde_json::from_value::<Signal>(body) else {
                        return Ok(None);
                    };
                    self.gate
                        .accept(&signal, Instant::now())
                        .then_some(Event::Save(signal.from))
                }
                Some(GuestEvent::Ended(_)) => {
                    bail!("The host closed the lobby or your connection ended.")
                }
                _ => None,
            },
        })
    }
}

impl Drop for Lobby {
    fn drop(&mut self) {
        if let Link::Host(host) = &self.link
            && let Some(short) = self.published.take()
        {
            host.set_open(false);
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
mod tests {
    use super::*;
    use shortroom::{MemoryStore, Relay};
    use std::thread;

    #[test]
    fn code_entry_accepts_pasted_or_typed_codes() {
        for value in ["K7M-2QX", " k7m2qx ", "k7m 2qx"] {
            assert!(valid_invite(value), "{value}");
        }
        for value in ["", "1234", "1234567", "§£#^!!"] {
            assert!(!valid_invite(value));
        }
    }

    #[test]
    fn duplicate_stale_and_extra_commands_are_ignored() {
        let mut gate = Gate::default();
        let now = Instant::now();
        assert!(gate.accept(&Signal { id: 1, from: 1 }, now));
        assert!(!gate.accept(&Signal { id: 2, from: 2 }, now));
        assert!(!gate.accept(&Signal { id: 2, from: 2 }, now + COOLDOWN));
        assert!(!gate.accept(&Signal { id: 3, from: 0 }, now + COOLDOWN));
        assert!(gate.accept(&Signal { id: 3, from: 1 }, now + COOLDOWN));
        assert!(serde_json::from_value::<Signal>(json!({"id":4,"from":1,"key":"F8"})).is_err());
    }

    #[test]
    #[ignore = "Publishes a temporary invite using public iroh discovery"]
    fn public_invite_round_trip() -> Result<()> {
        let host = Node::start(NodeOptions::default())?;
        let room = host.host(HostConfig {
            compat: compat(),
            name: "Test host".into(),
            capacity: 2,
        })?;
        let short = code::publish_short(&host, &room.code()).context("publish invite")?;
        let connect = || -> Result<()> {
            let node = Node::start(NodeOptions::default())?;
            let remote = code::resolve_code(&node, &short.text()).context("resolve invite")?;
            ensure!(remote == room.code(), "wrong lobby");
            let guest = node.join(
                &remote,
                &Hello::new(compat(), "Test guest"),
                &JoinOptions::default(),
            )?;
            let mut client = offline(Link::Guest(guest));
            ensure!(
                room.notify(
                    BROADCAST,
                    &json!(Signal {
                        id: 1,
                        from: HOST_SLOT
                    })
                ),
                "notify failed"
            );
            let end = Instant::now() + Duration::from_secs(5);
            while Instant::now() < end {
                if matches!(client.next_event()?, Some(Event::Save(HOST_SLOT))) {
                    return Ok(());
                }
            }
            bail!("No event received.")
        };
        let result = connect();
        let cleared = code::withdraw_short(&host, &short);
        result?;
        cleared?;
        Ok(())
    }

    // Keep UI tests on this computer. The explicitly ignored network smoke
    // test above is the only test that can publish an invite.
    pub(super) fn local_discovery(
        node: &Node,
        host: bool,
    ) -> (&'static dyn code::ShortStore, Vec<std::net::SocketAddr>) {
        use std::sync::{LazyLock, Mutex};
        static STORE: LazyLock<MemoryStore> = LazyLock::new(MemoryStore::default);
        static ADDRS: Mutex<Vec<std::net::SocketAddr>> = Mutex::new(Vec::new());
        let mut addrs = ADDRS.lock().unwrap();
        if host {
            *addrs = node.direct_addrs();
        }
        (&*STORE, addrs.clone())
    }

    pub(super) fn local_node() -> Node {
        Node::start(NodeOptions {
            relay: Relay::Disabled,
            ..Default::default()
        })
        .unwrap()
    }
    fn offline(link: Link) -> Lobby {
        Lobby {
            link,
            gate: Gate::default(),
            published: None,
        }
    }

    // A real host and two guests use loopback QUIC with no public discovery.
    // Test only the typed save event, never the system keyboard or a real recorder.
    #[test]
    fn one_guest_triggers_three_clients_exactly_once() -> Result<()> {
        let node = local_node();
        let host = node.host(HostConfig {
            compat: compat(),
            name: "Alice".into(),
            capacity: MAX_SLOTS,
        })?;
        let store = MemoryStore::default();
        let short = code::publish_short(&store, &host.code())?;
        let room = code::resolve_code(&store, &short.text())?;
        let options = JoinOptions {
            addrs: node.direct_addrs(),
            timeout: Duration::from_secs(5),
        };
        let connect = |name: &str| local_node().join(&room, &Hello::new(compat(), name), &options);
        let b = connect("Ben")?;
        let c = connect("Charlie")?;
        let sender = b.slot();
        assert_eq!(host.members().len(), 3);
        host.set_open(false);
        assert!(connect("Late").is_err());
        let mut a = offline(Link::Host(host));
        let mut b = offline(Link::Guest(b));
        let mut c = offline(Link::Guest(c));
        let deadline = Instant::now() + Duration::from_secs(4);
        let sender_thread = thread::spawn(move || {
            assert!(b.action(Action::Clip).unwrap().is_none());
            assert!(matches!(b.action(Action::Clip).unwrap(), Some(Event::Busy)));
            b
        });
        let mut events = [vec![], vec![], vec![]];
        let mut read = |index: usize, client: &mut Lobby| -> Result<()> {
            if let Some(Event::Save(from)) = client.next_event()? {
                events[index].push(from);
            }
            Ok(())
        };
        while !sender_thread.is_finished() && Instant::now() < deadline {
            read(0, &mut a)?;
        }
        let mut b = sender_thread.join().unwrap();
        for _ in 0..6 {
            read(0, &mut a)?;
            read(1, &mut b)?;
            read(2, &mut c)?;
        }
        assert_eq!(events, [vec![sender], vec![sender], vec![sender]]);
        a.action(Action::Remove(sender))?;
        assert_eq!(a.members().len(), 2);
        Ok(())
    }
}
