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
        addrs: host.node().direct_addrs(),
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
            addrs: host.node().direct_addrs(),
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
pub(crate) fn clip_rooms() -> Result<[Lobby; 3]> {
    let node = local_node();
    let host = open_host(&node)?;
    let opts = JoinOptions {
        addrs: node.direct_addrs(),
        timeout: Duration::from_secs(5),
    };
    let join = |name| local_node().join(&host.code(), &Hello::new(compat(), name), &opts);
    let b = join("Ben")?;
    let c = join("Chi")?;
    Ok([
        offline(Link::Host(host)),
        offline(Link::Guest(b)),
        offline(Link::Guest(c)),
    ])
}
