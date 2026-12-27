//! Real QUIC on loopback. No public discovery, relay or recorder access.
use anyhow::{Context, Result, ensure};
use serde_json::json;
use shortroom::{
    Compat, GuestEvent, Hello, HostConfig, JoinOptions, Node, NodeOptions, Relay, RoomCode,
};
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(8);

fn node() -> Result<Node> {
    Ok(Node::start(NodeOptions {
        relay: Relay::Disabled,
        ..Default::default()
    })?)
}

fn config() -> HostConfig {
    HostConfig {
        compat: Compat::new("loopback-test"),
        name: "Host".into(),
        capacity: 8,
    }
}

fn hello() -> Hello {
    Hello::new(config().compat, "Guest")
}

fn address(node: &Node) -> Result<SocketAddr> {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(a) = node.direct_addrs().iter().find(|a| a.is_ipv4()) {
            return Ok((Ipv4Addr::LOCALHOST, a.port()).into());
        }
        ensure!(Instant::now() < deadline, "IPv4 endpoint unavailable");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn loss_delayed_handshake_and_an_unresponsive_endpoint() -> Result<()> {
    let host = node()?;
    let room = host.host(config())?;
    let destination = address(&host)?;
    let guest = node()?;
    let proxy = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
    let via = proxy.local_addr()?;
    // Drop all packets during one attempt. Reuse the guest after expiry.
    let start = Instant::now();
    assert!(
        guest
            .join(
                &room.code(),
                &hello(),
                &JoinOptions {
                    addrs: vec![via],
                    timeout: Duration::from_millis(250)
                }
            )
            .is_err()
    );
    assert!(start.elapsed() < Duration::from_secs(3));
    assert_eq!(room.roster().len(), 1);
    drop(proxy);

    // A fresh host avoids reusing an existing QUIC dial. The proxy drops
    // the first datagram and holds subsequent packets in both directions.
    let host = node()?;
    let room = host.host(config())?;
    let target = address(&host)?;
    assert_ne!(target, destination);
    let proxy = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
    let via = proxy.local_addr()?;
    proxy.set_read_timeout(Some(Duration::from_millis(50)))?;
    let (stop, closed) = mpsc::channel::<()>();
    let relay = thread::spawn(move || -> Result<(usize, usize)> {
        let mut buf = [0; 65535];
        let mut client = None;
        let mut received = 0;
        let mut bytes = 0;
        while let Err(mpsc::TryRecvError::Empty) = closed.try_recv() {
            let (len, from) = match proxy.recv_from(&mut buf) {
                Ok(packet) => packet,
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    continue;
                }
                Err(e) => return Err(e.into()),
            };
            let to = if from == target {
                client.context("no client")?
            } else {
                if *client.get_or_insert(from) != from {
                    continue;
                }
                target
            };
            received += 1;
            if received == 1 {
                continue;
            }
            thread::sleep(Duration::from_millis(35));
            bytes += proxy.send_to(&buf[..len], to)?;
        }
        Ok((received, bytes))
    });
    let start = Instant::now();
    let joined = guest.join(
        &room.code(),
        &hello(),
        &JoinOptions {
            addrs: vec![via],
            timeout: WAIT,
        },
    )?;
    let elapsed = start.elapsed();
    assert!(room.notify(joined.slot(), &json!("one")));
    assert!(matches!(joined.event(WAIT), Some(GuestEvent::Notice(v)) if v=="one"));
    assert!(joined.event(Duration::from_millis(150)).is_none());
    drop(stop);
    let (received, bytes) = relay.join().unwrap()?;
    eprintln!(
        "Delayed join {elapsed:?}, {received} datagrams observed, one dropped, {bytes} bytes forwarded"
    );
    assert!(received >= 3 && bytes > 0);
    Ok(())
}

// Use a child process so no destructors, disconnect frames or Tokio cleanup
// run on the host. The pipe carries only an ephemeral loopback test invite.
#[test]
#[ignore = "Waits for the real QUIC idle timeout after a host process crash"]
fn force_closed_host_times_out() -> Result<()> {
    const CHILD: &str = "CLIPSYNC_TEST_HOST_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let host = node()?;
        let room = host.host(config())?;
        println!("READY {} {}", address(&host)?, room.code().encode());
        std::io::stdout().flush()?;
        thread::sleep(WAIT * 3);
        return Ok(());
    }
    let mut child = Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "force_closed_host_times_out",
            "--ignored",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .creation_flags(0x0800_0000)
        .stdout(Stdio::piped())
        .spawn()?;
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(text) = line.strip_prefix("READY ") {
                let _ = tx.send(text.to_string());
                break;
            }
        }
    });
    let guest = node()?;
    let connect = || -> Result<_> {
        let ready = rx.recv_timeout(WAIT)?;
        let (addr, code) = ready.split_once(' ').context("test host not ready")?;
        let options = JoinOptions {
            addrs: vec![addr.parse()?],
            timeout: WAIT,
        };
        Ok(guest.join(&RoomCode::decode(code)?, &hello(), &options)?)
    };
    let joined = connect();
    child.kill()?;
    child.wait()?;
    let joined = joined?;
    let start = Instant::now();
    assert!(
        joined
            .request(json!("save"), Duration::from_millis(250))
            .is_err()
    );
    assert!(matches!(
        joined.event(Duration::from_secs(45)),
        Some(GuestEvent::Ended(_))
    ));
    assert!(!joined.is_live());
    assert!(
        joined
            .request(json!("save"), Duration::from_secs(1))
            .is_err()
    );
    eprintln!("Loss detected after {:?}", start.elapsed());
    Ok(())
}
