use super::*;
use shortroom::{MemoryStore, Relay};
use std::collections::BTreeMap;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::LazyLock;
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
        let client = offline(Link::Guest(guest));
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
            if matches!(client.next_event(|| true)?, Some(Event::Save(HOST_SLOT))) {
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
pub(super) fn local_discovery() -> &'static dyn code::ShortStore {
    static STORE: LazyLock<MemoryStore> = LazyLock::new(MemoryStore::default);
    &*STORE
}

static ADDRESSES: Mutex<BTreeMap<shortroom::PeerId, Vec<SocketAddr>>> = Mutex::new(BTreeMap::new());

fn loopback(node: &Node) -> Vec<SocketAddr> {
    until(|| !node.direct_addrs().is_empty());
    let mut addresses: Vec<_> = node
        .direct_addrs()
        .into_iter()
        .map(|addr| match addr {
            SocketAddr::V4(_) => SocketAddr::from((Ipv4Addr::LOCALHOST, addr.port())),
            SocketAddr::V6(_) => SocketAddr::from((Ipv6Addr::LOCALHOST, addr.port())),
        })
        .collect();
    addresses.sort_unstable();
    addresses.dedup();
    addresses
}

pub(super) fn register_host(node: &Node) {
    let addrs = loopback(node);
    ADDRESSES.lock().unwrap().insert(node.id(), addrs);
}

pub(super) fn unregister_host(room: &RoomCode) {
    ADDRESSES.lock().unwrap().remove(&room.host);
}

pub(super) fn addresses(room: &RoomCode) -> Result<Vec<SocketAddr>> {
    ADDRESSES
        .lock()
        .unwrap()
        .get(&room.host)
        .cloned()
        .context("Lobby offline")
}

pub(crate) fn local_node() -> Node {
    Node::start(NodeOptions {
        relay: Relay::Disabled,
        ..Default::default()
    })
    .unwrap()
}
fn offline(link: Link) -> Lobby {
    Lobby {
        link,
        gate: Mutex::default(),
        published: None,
    }
}

// Exercise eight distinct Windows processes, QUIC runtimes and peer identities.
// The parent supplies a private test invite via stdin, never the command line.
#[test]
#[ignore = "Starts seven additional local test processes"]
fn eight_processes_agree_on_lock_save_unlock_and_end() -> Result<()> {
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    const CHILD: &str = "CLIPSYNC_LOOPBACK_GUEST";
    let node = local_node();
    let limit = Duration::from_secs(25);
    if let Ok(index) = std::env::var(CHILD) {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        let (addr, invite) = line
            .trim()
            .split_once(' ')
            .context("test host unavailable")?;
        let addr: SocketAddr = addr.parse()?;
        ensure!(addr.ip().is_loopback());
        let guest = node.join(
            &RoomCode::decode(invite)?,
            &Hello::new(compat(), format!("Guest{index}")),
            &JoinOptions {
                addrs: vec![addr],
                timeout: limit,
            },
        )?;
        let client = offline(Link::Guest(guest));
        let mut eight = client.members().len() == 8;
        let mut events = Vec::new();
        let end = Instant::now() + limit;
        while Instant::now() < end {
            match client.next_event(|| true) {
                Ok(Some(Event::Members(m))) => eight |= m.len() == 8,
                Ok(Some(Event::Locked(true))) if eight => events.push("lock"),
                Ok(Some(Event::Save(HOST_SLOT))) => events.push("save"),
                Ok(Some(Event::Locked(false))) => {
                    events.push("unlock");
                    // Report completion using a normal request in the host's
                    // cooldown. It must not result in a second group save.
                    ensure!(matches!(client.action(Action::Clip)?, Some(Event::Busy)));
                }
                Ok(None) => {}
                Err(_) if !client.is_live() => {
                    ensure!(events == ["lock", "save", "unlock"]);
                    ensure!(client.action(Action::Clip).is_err());
                    return Ok(());
                }
                _ => bail!("Unexpected event sequence on guest {index}."),
            }
        }
        bail!("Test host did not end the lobby.");
    }

    let host = open_host(&node)?;
    let target = loopback(&node)
        .into_iter()
        .find(SocketAddr::is_ipv4)
        .context("No IPv4 endpoint")?;
    let mut children = Vec::new();
    for i in 1..8 {
        let mut child = Command::new(std::env::current_exe()?)
            .args([
                "--ignored",
                "--exact",
                "lobby::tests::eight_processes_agree_on_lock_save_unlock_and_end",
                "--nocapture",
            ])
            .env(CHILD, i.to_string())
            .creation_flags(0x0800_0000)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()?;
        writeln!(
            child.stdin.take().unwrap(),
            "{target} {}",
            host.code().encode()
        )?;
        children.push(child);
    }
    let end = Instant::now() + limit;
    while host.roster().len() < 8 {
        ensure!(Instant::now() < end, "Guests did not converge");
        thread::sleep(Duration::from_millis(10));
    }
    let room = offline(Link::Host(host));
    ensure!(matches!(
        room.action(Action::Lock(true))?,
        Some(Event::Locked(true))
    ));
    ensure!(matches!(
        room.action(Action::Clip)?,
        Some(Event::Save(HOST_SLOT))
    ));
    ensure!(matches!(
        room.action(Action::Lock(false))?,
        Some(Event::Locked(false))
    ));
    let Link::Host(host) = &room.link else {
        unreachable!()
    };
    let mut replies = BTreeSet::new();
    while replies.len() != 7 {
        ensure!(Instant::now() < end, "Guest acknowledgements missing");
        if let Some(HostEvent::Request { request, body }) = host.event(CLOSE_WAIT) {
            ensure!(body == "save" && replies.insert(request.slot()));
            ensure!(room.announce(host, Some(&request)).is_none());
            ensure!(host.reply(&request, Value::Bool(false)));
        }
    }
    // Let the guests process the replies before closing the control streams.
    thread::sleep(Duration::from_millis(300));
    drop(room);
    for mut child in children {
        ensure!(child.wait()?.success(), "One of the guests did not agree");
    }
    Ok(())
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
        addrs: loopback(&node),
        timeout: Duration::from_secs(5),
    };
    let connect = |name: &str| local_node().join(&room, &Hello::new(compat(), name), &options);
    let b = connect("Ben")?;
    let c = connect("Charlie")?;
    let sender = b.slot();
    assert_eq!(host.members().len(), 3);
    host.set_open(false);
    assert!(connect("Late").is_err());
    let a = offline(Link::Host(host));
    let b = offline(Link::Guest(b));
    let c = offline(Link::Guest(c));
    let deadline = Instant::now() + Duration::from_secs(4);
    let sender_thread = thread::spawn(move || {
        assert!(b.action(Action::Clip).unwrap().is_none());
        assert!(matches!(b.action(Action::Clip).unwrap(), Some(Event::Busy)));
        b
    });
    let mut saves = vec![];
    while !sender_thread.is_finished() && Instant::now() < deadline {
        if let Some(Event::Save(slot)) = a.next_event(|| true)? {
            saves.push(slot);
        }
    }
    let b = sender_thread.join().unwrap();
    assert_eq!(saves, [sender]);
    for guest in [&b, &c] {
        assert_eq!(wait_save(guest)?, sender);
        assert!(!matches!(guest.next_event(|| true)?, Some(Event::Save(_))));
    }
    a.action(Action::Remove(
        sender,
        a.members()
            .into_iter()
            .find(|p| p.slot == sender)
            .unwrap()
            .peer,
    ))?;
    assert_eq!(a.members().len(), 2);
    Ok(())
}

#[test]
fn nickname_and_roster_checks_keep_roles_unambiguous() -> Result<()> {
    for name in [
        "",
        "  ",
        "A\nHost",
        "\u{200d}",
        "\u{3164}",
        "\u{fe0f}",
        "\u{00ad}Host",
        "A\u{202e}tsoH",
        "1234567890123456789",
    ] {
        assert!(nickname(name).is_err());
    }
    assert_eq!(nickname("  Zoë🐾  ")?, "Zoë🐾");
    assert!(nickname("123456789012345678").is_ok());
    let member = |slot| Member {
        slot,
        name: "Player".into(),
        peer: slot.to_string(),
    };
    for slots in [vec![1, 0], vec![1, 9], vec![1, 1, 2], vec![2], vec![1]] {
        assert!(checked_roster(slots.into_iter().map(member).collect(), 2).is_err());
    }
    let mut guest = member(2);
    guest.name = "Fake\u{2028}Host".into();
    let result = checked_roster(vec![member(1), guest], 2)?;
    assert_eq!(result[1].name, "Player 2");
    let mut guest = member(2);
    guest.name = "PLAYER\u{200d}\u{fe0f}".into();
    assert!(
        checked_roster(vec![member(1), guest], 2)?[1]
            .name
            .ends_with("#2")
    );
    let mut duplicates: Vec<_> = (1..=MAX_SLOTS).rev().map(member).collect();
    duplicates[0].name = "PLAYER".into();
    duplicates[1].name = "Player #8".into();
    let displayed = checked_roster(duplicates, 2)?;
    let labels: BTreeSet<_> = displayed.iter().map(|m| m.name.to_lowercase()).collect();
    assert_eq!(labels.len(), MAX_SLOTS as usize);
    assert_eq!(displayed[0].name, "Player");
    assert_eq!(displayed[1].name, "Player #2");
    assert!(displayed.iter().all(|m| nickname(&m.name).is_ok()));
    Ok(())
}

#[test]
fn closed_invites_and_bad_input_fail_without_retrying() -> Result<()> {
    for _ in 0..40 {
        assert!(Lobby::open("Player", None, || false).is_err());
        assert!(Lobby::open("Player", Some("SR1-broken"), || true).is_err());
    }
    assert!(!valid_invite(&format!("{}K7M-2QX", " ".repeat(4096))));
    let node = local_node();
    let room = open_host(&node)?;
    let store = MemoryStore::default();
    let short = code::publish_short(&store, &room.code())?;
    code::withdraw_short(&store, &short)?;
    assert!(code::resolve_code(&store, &short.text()).is_err());
    // Direct invites still resolve if discovery is unavailable.
    assert_eq!(
        code::resolve_code(&store, &room.code().encode())?,
        room.code()
    );
    Ok(())
}

fn open_host(node: &Node) -> Result<HostRoom> {
    Ok(node.host(HostConfig {
        compat: compat(),
        name: "Host".into(),
        capacity: MAX_SLOTS,
    })?)
}

fn join_host(host: &HostRoom, name: &str) -> Result<GuestRoom> {
    let opts = JoinOptions {
        timeout: Duration::from_secs(5),
        addrs: loopback(host.node()),
    };
    Ok(local_node().join(&host.code(), &Hello::new(compat(), name), &opts)?)
}

fn wait_save(client: &Lobby) -> Result<u8> {
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if let Some(Event::Save(slot)) = client.next_event(|| true)? {
            return Ok(slot);
        }
    }
    bail!("Expected a save notice.");
}

#[test]
fn concurrent_guest_requests_produce_one_ordered_save() -> Result<()> {
    let host = open_host(&local_node())?;
    let b = offline(Link::Guest(join_host(&host, "Ben")?));
    let c = offline(Link::Guest(join_host(&host, "Casey")?));
    let a = offline(Link::Host(host));
    thread::scope(|scope| -> Result<()> {
        let first = scope.spawn(|| b.action(Action::Clip));
        let second = scope.spawn(|| c.action(Action::Clip));
        let sender = wait_save(&a)?;
        let deadline = Instant::now() + Duration::from_secs(3);
        while (!first.is_finished() || !second.is_finished()) && Instant::now() < deadline {
            assert!(!matches!(a.next_event(|| true)?, Some(Event::Save(_))));
        }
        let accepted = first.join().unwrap()?.is_none();
        assert_ne!(accepted, second.join().unwrap()?.is_none());
        assert_eq!(sender, if accepted { b.slot() } else { c.slot() });
        assert_eq!(wait_save(&b)?, sender);
        assert_eq!(wait_save(&c)?, sender);
        Ok(())
    })
}

#[test]
fn stalled_replies_do_not_hold_up_valid_save_notices() -> Result<()> {
    let h = open_host(&local_node())?;
    let guest = offline(Link::Guest(join_host(&h, "Guest")?));
    assert!(guest.action(Action::Lock(true)).is_err());
    assert!(
        guest
            .action(Action::Remove(HOST_SLOT, String::new()))
            .is_err()
    );
    thread::scope(|scope| -> Result<()> {
        let pending = scope.spawn(|| guest.action(Action::Clip));
        let token = next_request(&h)?;
        // A bad attribution and an unrecognized command must not advance the sequence.
        for value in [
            json!({"id":88,"from":8}),
            json!({"id":99,"from":1,"key":"F8"}),
            json!({"id":1,"from":1}),
        ] {
            assert!(h.notify(BROADCAST, &value));
        }
        assert_eq!(wait_save(&guest)?, HOST_SLOT);
        assert!(!pending.is_finished());
        assert!(h.reply(&token, json!({"unexpected":true})));
        assert!(pending.join().unwrap().is_err());
        Ok(())
    })
}

#[test]
fn kicked_guests_cannot_complete_pending_requests() -> Result<()> {
    let room = offline(Link::Host(open_host(&local_node())?));
    let Link::Host(host) = &room.link else {
        unreachable!()
    };
    let guest = join_host(host, "Leaving")?;
    thread::scope(|scope| -> Result<()> {
        let pending = scope.spawn(|| guest.request(json!("save"), Duration::from_secs(2)));
        let token = next_request(host)?;
        assert!(host.request_current(&token));
        room.action(Action::Remove(
            token.slot(),
            room.members()
                .into_iter()
                .find(|p| p.slot == token.slot())
                .unwrap()
                .peer,
        ))?;
        assert!(room.announce(host, Some(&token)).is_none());
        assert!(!host.request_current(&token));
        assert!(!host.reply(&token, json!(true)));
        assert!(pending.join().unwrap().is_err());
        assert!(guest.request(json!("save"), CLOSE_WAIT).is_err());
        Ok(())
    })
}

fn until(check: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !check() {
        assert!(Instant::now() < deadline, "Room state did not converge");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn recorder_reports_reach_the_other_players_without_requesting_a_save() -> Result<()> {
    use super::presence::{Activity, Exchange, Report, Reports};
    use crate::recorder::Recorder;
    let host = open_host(&local_node())?;
    let a = offline(Link::Guest(join_host(&host, "First")?));
    let b = offline(Link::Guest(join_host(&host, "Second")?));
    let h = offline(Link::Host(host));
    let members = h.members();
    until(|| a.members() == members && b.members() == members);
    let viewers = [&h, &a, &b];
    let data: [Reports; 3] = std::array::from_fn(|_| Reports::default());
    let mut senders: [Exchange; 3] = std::array::from_fn(|_| Exchange::default());
    let discord = Report {
        app: Recorder::Discord,
        activity: Activity::Running,
    };
    let obs = Report {
        app: Recorder::Obs,
        activity: Activity::Ready,
    };
    data[0].set(discord);
    data[1].set(obs);
    for (activity, expect) in [
        (Activity::Ready, obs),
        (
            Activity::Paused,
            Report {
                activity: Activity::Paused,
                ..obs
            },
        ),
    ] {
        data[1].set(Report { activity, ..obs });
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            for i in 0..3 {
                senders[i].poll(&data[i], viewers[i], &members, false);
            }
            if data[1].get(&members[0]) == Some(discord)
                && data[2].get(&members[0]) == Some(discord)
                && data[0].get(&members[1]) == Some(expect)
                && data[2].get(&members[1]) == Some(expect)
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "status missing on a connected peer"
            );
            thread::sleep(Duration::from_millis(10));
        }
    }
    for viewer in viewers {
        while let Some(event) = viewer.next_event(|| true)? {
            assert!(!matches!(event, Event::Save(_)));
        }
    }
    Ok(())
}

#[test]
fn eight_players_lock_kick_replace_reconnect_and_end() -> Result<()> {
    let room = offline(Link::Host(open_host(&local_node())?));
    let Link::Host(host) = &room.link else {
        unreachable!()
    };
    let mut guests = [
        "Alex",
        "Bo",
        "Cam",
        "Dee",
        "Eli",
        "Flo",
        "WWWWWWWWWWWWWWWWWW",
    ]
    .into_iter()
    .map(|name| Ok(offline(Link::Guest(join_host(host, name)?))))
    .collect::<Result<Vec<_>>>()?;
    let synced = |guests: &[Lobby]| {
        let list = room.members();
        list.len() == guests.len() + 1 && guests.iter().all(|g| g.members() == list)
    };
    until(|| synced(&guests));
    assert!(join_host(host, "Ninth").is_err());
    let kicked = guests.pop().unwrap();
    let id = kicked.slot();
    let old = room
        .members()
        .into_iter()
        .find(|m| m.slot == id)
        .unwrap()
        .peer;
    assert!(guests[0].action(Action::Remove(id, old.clone())).is_err());
    assert!(guests[1].action(Action::Lock(true)).is_err());
    assert!(room.action(Action::Remove(HOST_SLOT, old.clone())).is_err());
    assert!(room.action(Action::Remove(id, String::new())).is_err());
    assert!(matches!(
        room.action(Action::Lock(true))?,
        Some(Event::Locked(true))
    ));
    room.action(Action::Remove(id, old.clone()))?;
    until(|| synced(&guests));
    until(|| matches!(&kicked.link, Link::Guest(g) if g.ended().is_some()));
    assert!(kicked.action(Action::Clip).is_err());
    assert!(join_host(host, "Waiting").is_err());
    room.action(Action::Lock(false))?;
    let player = local_node();
    let reconnect = || -> Result<Lobby> {
        let opts = JoinOptions {
            timeout: Duration::from_secs(5),
            addrs: loopback(host.node()),
        };
        Ok(offline(Link::Guest(player.join(
            &host.code(),
            &Hello::new(compat(), "Return"),
            &opts,
        )?)))
    };
    guests.push(reconnect()?);
    until(|| synced(&guests));
    assert_eq!(guests.last().unwrap().slot(), id);
    assert!(room.action(Action::Remove(id, old)).is_err());
    drop(guests.pop());
    until(|| synced(&guests));
    guests.push(reconnect()?);
    until(|| synced(&guests));
    assert_eq!(guests.last().unwrap().slot(), id);
    drop(room);
    until(|| {
        guests
            .iter()
            .all(|g| matches!(&g.link,Link::Guest(inner) if inner.ended().is_some()))
    });
    Ok(())
}

fn next_request(host: &HostRoom) -> Result<RequestToken> {
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if let Some(HostEvent::Request { request, .. }) = host.event(CLOSE_WAIT) {
            return Ok(request);
        }
    }
    bail!("Missing guest request.");
}

#[test]
fn silent_host_times_out_once_and_a_late_reply_is_not_a_save() -> Result<()> {
    let h = open_host(&local_node())?;
    let guest = offline(Link::Guest(join_host(&h, "Guest")?));
    assert!(guest.action(Action::Clip).is_err());
    let token = next_request(&h)?;
    assert!(h.reply(&token, json!(true)));
    assert!(h.event(CLOSE_WAIT).is_none());
    assert!(!matches!(guest.next_event(|| true)?, Some(Event::Save(_))));
    let host = offline(Link::Host(h));
    assert!(matches!(
        host.action(Action::Clip)?,
        Some(Event::Save(HOST_SLOT))
    ));
    assert_eq!(wait_save(&guest)?, HOST_SLOT);
    Ok(())
}

#[test]
fn invalid_guest_commands_cannot_trigger_recording() -> Result<()> {
    let h = open_host(&local_node())?;
    let guest = join_host(&h, "Guest")?;
    let host = offline(Link::Host(h));
    for payload in [json!({"cmd":"save","key":"F8"}), json!("lock"), json!(null)] {
        thread::scope(|scope| -> Result<()> {
            let pending = scope.spawn(|| guest.request(payload, Duration::from_secs(2)));
            let deadline = Instant::now() + Duration::from_secs(3);
            while !pending.is_finished() && Instant::now() < deadline {
                assert!(!matches!(host.next_event(|| true)?, Some(Event::Save(_))));
            }
            assert_eq!(pending.join().unwrap()?, Value::Bool(false));
            Ok(())
        })?;
    }
    assert!(matches!(
        host.action(Action::Clip)?,
        Some(Event::Save(HOST_SLOT))
    ));
    Ok(())
}
pub(crate) fn clip_rooms(size: usize) -> Result<Vec<Lobby>> {
    let node = local_node();
    let host = open_host(&node)?;
    let opts = JoinOptions {
        addrs: loopback(&node),
        timeout: Duration::from_secs(5),
    };
    let code = host.code();
    let mut rooms = vec![offline(Link::Host(host))];
    for i in 1..size {
        let guest = local_node().join(&code, &Hello::new(compat(), format!("Guest{i}")), &opts)?;
        rooms.push(offline(Link::Guest(guest)));
    }
    Ok(rooms)
}

fn wait_lock(lobby: &Lobby, expected: bool) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        match lobby.next_event(|| true)? {
            Some(Event::Locked(value)) if value == expected => return Ok(()),
            Some(Event::Save(_)) => bail!("Unexpected save."),
            _ => {}
        }
    }
    bail!("Lock state did not converge.")
}

fn wait_end(lobby: &Lobby, message: &str) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        match lobby.next_event(|| true) {
            Err(error) => {
                ensure!(error.to_string().contains(message), "{error}");
                ensure!(!lobby.is_live());
                ensure!(lobby.connection(HOST_SLOT).is_none());
                return Ok(());
            }
            Ok(Some(Event::Save(_))) => bail!("Save after shutdown."),
            _ => {}
        }
    }
    bail!("No terminal state received.")
}

#[test]
fn kick_locks_short_and_full_invites_until_explicit_unlock() -> Result<()> {
    let (host, welcome) = Lobby::open("Alex", None, || true)?;
    let full = &welcome.invite;
    let short = &welcome.code;
    assert!(!short.is_empty());
    let (old, guest_welcome) = Lobby::open("Alex", Some(short), || true)?;
    assert_eq!(guest_welcome.invite, *full);
    assert_eq!(guest_welcome.members[1].name, "Alex #2");
    let (remaining, _) = Lobby::open("Bo", Some(full), || true)?;
    let Link::Guest(inner) = &old.link else {
        unreachable!()
    };
    let previous_node = inner.node().clone();
    let Link::Host(h) = &host.link else {
        unreachable!()
    };
    let slot = old.slot();
    let old_peer = shortroom::peer_text(&previous_node.id());
    let approved: Vec<_> = host
        .members()
        .into_iter()
        .map(|m| (m.slot, m.peer))
        .collect();
    until(|| {
        [&host, &old, &remaining]
            .iter()
            .all(|l| l.matches_audience(&approved))
    });
    assert!(
        host.action(Action::Remove(slot, "old menu".into()))
            .is_err()
    );
    assert!(h.is_open());
    assert!(matches!(
        host.action(Action::Remove(slot, old_peer.clone()))?,
        Some(Event::Locked(true))
    ));
    assert!(!h.is_open());
    assert!(!host.matches_audience(&approved));
    wait_end(&old, "removed")?;
    assert!(!old.matches_audience(&approved));
    wait_lock(&remaining, true)?;
    assert!(!remaining.matches_audience(&approved));
    assert!(matches!(
        host.action(Action::Clip)?,
        Some(Event::Save(HOST_SLOT))
    ));
    assert_eq!(wait_save(&remaining)?, HOST_SLOT);
    for invite in [short, full] {
        let refusal = Lobby::open("Renamed", Some(invite), || true)
            .err()
            .context("unexpected rejoin")?;
        assert!(refusal.to_string().contains("locked"), "{refusal}");
        assert_eq!(host.members().len(), 2);
    }
    host.action(Action::Lock(false))?;
    wait_lock(&remaining, false)?;
    let opts = JoinOptions {
        timeout: Duration::from_secs(5),
        addrs: loopback(h.node()),
    };
    assert!(matches!(
        previous_node.join(&h.code(), &Hello::new(compat(), "Renamed"), &opts),
        Err(JoinError::Refused(Refusal::Kicked, _))
    ));
    let (fresh, _) = Lobby::open("Alex", Some(short), || true)?;
    assert_eq!(fresh.slot(), slot);
    assert!(!host.matches_audience(&approved));
    assert!(host.action(Action::Remove(slot, old_peer)).is_err());
    assert!(h.is_open());
    let (extra, _) = Lobby::open("Extra", Some(full), || true)?;
    drop(host);
    for guest in [&remaining, &fresh, &extra] {
        wait_end(guest, "ended")?;
    }
    assert!(Lobby::open("Late", Some(short), || true).is_err());
    assert!(Lobby::open("Late", Some(full), || true).is_err());
    Ok(())
}

#[test]
fn seven_concurrent_guest_requests_deliver_one_save_to_all_eight() -> Result<()> {
    let h = open_host(&local_node())?;
    let guests: Vec<_> = (2..=MAX_SLOTS)
        .map(|n| join_host(&h, &format!("Player {n}")).map(|g| offline(Link::Guest(g))))
        .collect::<Result<_>>()?;
    let host = offline(Link::Host(h));
    until(|| guests.iter().all(|guest| guest.members() == host.members()));
    thread::scope(|scope| -> Result<()> {
        let senders: Vec<_> = guests
            .iter()
            .map(|g| scope.spawn(|| g.action(Action::Clip)))
            .collect();
        let first = wait_save(&host)?;
        let deadline = Instant::now() + Duration::from_secs(3);
        while senders.iter().any(|s| !s.is_finished()) && Instant::now() < deadline {
            assert!(!matches!(host.next_event(|| true)?, Some(Event::Save(_))));
        }
        for (command, guest) in senders.into_iter().zip(&guests) {
            let reply = command.join().unwrap()?;
            if guest.slot() == first {
                assert!(reply.is_none());
            } else {
                assert!(matches!(reply, Some(Event::Busy)));
            }
            assert_eq!(wait_save(guest)?, first);
        }
        assert!(matches!(host.action(Action::Clip)?, Some(Event::Busy)));
        for guest in &guests {
            let Link::Guest(g) = &guest.link else {
                unreachable!()
            };
            assert!(g.try_event().is_none());
        }
        Ok(())
    })
}

#[test]
fn expired_request_and_notice_do_not_replay_after_a_stall() -> Result<()> {
    let h = open_host(&local_node())?;
    let guest = offline(Link::Guest(join_host(&h, "Guest")?));
    assert!(h.notify(BROADCAST, &json!({"id":77,"from":1})));
    let host = offline(Link::Host(h));
    thread::scope(|scope| -> Result<()> {
        let request = scope.spawn(|| guest.action(Action::Clip));
        let Link::Host(h) = &host.link else {
            unreachable!()
        };
        let token = next_request(h)?;
        assert!(request.join().unwrap().is_err());
        thread::sleep(Duration::from_millis(200));
        assert!(host.announce(h, Some(&token)).is_none());
        assert!(guest.next_event(|| true)?.is_none());
        assert!(matches!(
            host.action(Action::Clip)?,
            Some(Event::Save(HOST_SLOT))
        ));
        assert_eq!(wait_save(&guest)?, HOST_SLOT);
        Ok(())
    })
}

#[test]
fn paused_host_orders_saves_and_guest_resume_discards_pending_jitter() -> Result<()> {
    let h = open_host(&local_node())?;
    let guest = offline(Link::Guest(join_host(&h, "Guest")?));
    let host = offline(Link::Host(h));
    thread::scope(|scope| -> Result<()> {
        let request = scope.spawn(|| guest.action(Action::Clip));
        let deadline = Instant::now() + Duration::from_secs(3);
        while !request.is_finished() && Instant::now() < deadline {
            assert!(!matches!(
                host.next_event_since(|| true, |_| false)?,
                Some(Event::Save(_))
            ));
        }
        assert!(request.join().unwrap()?.is_none());
        assert_eq!(wait_save(&guest)?, guest.slot());
        Ok(())
    })?;
    let Link::Host(h) = &host.link else {
        unreachable!()
    };
    let almost_ready = || {
        guest.gate.lock().unwrap().last =
            Some(Instant::now() - COOLDOWN + Duration::from_millis(350));
    };
    almost_ready();
    assert!(h.notify(BROADCAST, &json!({"id":2,"from":1})));
    assert!(guest.next_event(|| true)?.is_none());
    assert!(guest.gate.lock().unwrap().pending.is_some());
    let resumed = Instant::now();
    while guest.gate.lock().unwrap().pending.is_some() {
        assert!(
            guest
                .next_event_since(|| true, |received| received > resumed)?
                .is_none()
        );
    }
    almost_ready();
    assert!(h.notify(BROADCAST, &json!({"id":3,"from":1})));
    assert!(guest.next_event(|| true)?.is_none());
    assert!(guest.gate.lock().unwrap().pending.is_some());
    assert_eq!(wait_save(&guest)?, HOST_SLOT);
    assert!(h.notify(BROADCAST, &json!({"id":3,"from":1})));
    assert!(guest.next_event(|| true)?.is_none());
    assert!(guest.gate.lock().unwrap().pending.is_none());
    Ok(())
}

#[test]
fn stalled_clip_readers_do_not_exhaust_control_stream_credit() -> Result<()> {
    let h = open_host(&local_node())?;
    let guest = offline(Link::Guest(join_host(&h, "Guest")?));
    let host = offline(Link::Host(h));
    let conn = guest.connection(HOST_SLOT).unwrap();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let _stalled = rt.block_on(async {
        let mut streams = vec![];
        let data = vec![0; 128 * 1024];
        for _ in 0..8 {
            let (mut output, input) =
                tokio::time::timeout(REQUEST_TIMEOUT, conn.open_bi()).await??;
            output.set_priority(-10)?;
            tokio::time::timeout(REQUEST_TIMEOUT, output.write_all(&data)).await??;
            streams.push((output, input));
        }
        Ok::<_, anyhow::Error>(streams)
    })?;
    thread::scope(|scope| -> Result<()> {
        let request = scope.spawn(|| guest.action(Action::Clip));
        assert_eq!(wait_save(&host)?, guest.slot());
        assert!(request.join().unwrap()?.is_none());
        assert_eq!(wait_save(&guest)?, guest.slot());
        Ok(())
    })
}

#[test]
fn leaving_during_a_request_wakes_controls_before_timeout() -> Result<()> {
    let h = open_host(&local_node())?;
    let guest = offline(Link::Guest(join_host(&h, "Guest")?));
    thread::scope(|scope| -> Result<()> {
        let pending = scope.spawn(|| guest.action(Action::Clip));
        let token = next_request(&h)?;
        let started = Instant::now();
        guest.disconnect_guest();
        assert!(pending.join().unwrap().is_err());
        assert!(started.elapsed() < REQUEST_TIMEOUT / 2);
        assert!(!guest.is_live());
        until(|| !h.request_current(&token) && h.roster().len() == 1);
        Ok(())
    })
}

#[test]
fn queued_saves_do_not_follow_a_reused_slot() -> Result<()> {
    let h = open_host(&local_node())?;
    let old = join_host(&h, "Old")?;
    let observer = offline(Link::Guest(join_host(&h, "Observer")?));
    let slot = old.slot();
    assert!(h.notify(BROADCAST, &json!({"id":1, "from":slot})));
    assert!(h.kick(slot, "Removed"));
    let replacement = join_host(&h, "Replacement")?;
    assert_eq!(replacement.slot(), slot);
    until(|| observer.members() == h.roster());
    assert!(h.notify(BROADCAST, &json!({"id":2, "from":HOST_SLOT})));
    assert_eq!(wait_save(&observer)?, HOST_SLOT);
    Ok(())
}

#[test]
fn transport_loss_retires_membership_and_allows_clean_reconnect() -> Result<()> {
    let h = open_host(&local_node())?;
    let guest = offline(Link::Guest(join_host(&h, "Guest")?));
    let observer = offline(Link::Guest(join_host(&h, "Watching")?));
    let old = h.roster();
    until(|| observer.members() == old);
    let conn = h.guest_connection(guest.slot()).unwrap();
    conn.close(shortroom::close::BYE.into(), b"offline");
    wait_end(&guest, "lost")?;
    until(|| h.roster().len() == 2 && observer.members() == h.roster());
    let fresh = offline(Link::Guest(join_host(&h, "Guest")?));
    until(|| h.roster().len() == 3 && observer.members() == h.roster());
    let host = offline(Link::Host(h));
    assert!(matches!(
        host.action(Action::Clip)?,
        Some(Event::Save(HOST_SLOT))
    ));
    assert_eq!(wait_save(&fresh)?, HOST_SLOT);
    assert_eq!(wait_save(&observer)?, HOST_SLOT);
    Ok(())
}
