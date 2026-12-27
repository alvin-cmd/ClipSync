//! Exercise the real OBS client against a loopback server without a recorder.
use super::{ReplayMonitor, Target, TriggerOutcome, replay};
use anyhow::{Context, Result, bail, ensure};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::{
    net::{TcpListener, TcpStream},
    time::{sleep, timeout},
};
use tokio_websockets::{CloseCode, Message, ServerBuilder, WebSocketStream};

const SAVED: &str = r"C:\Clips\replay-2026-12-27-雪.mkv";
const PRIVATE: &str = "private OBS error text";
const WAIT: Duration = Duration::from_secs(3);
type Socket = WebSocketStream<TcpStream>;

// Only the integration test opting into this fixture can run a trigger.
// Consume the port once and never open arbitrary configured OBS endpoints.
static FIXTURES: Mutex<Vec<u16>> = Mutex::new(Vec::new());

pub(crate) fn simulated_trigger(
    target: &Target,
    active: &dyn Fn() -> bool,
) -> Result<TriggerOutcome> {
    let Target::Obs(port, _) = target else {
        bail!("Test recorder accepts only simulated OBS targets.");
    };
    ensure!(active(), "Clip request cancelled.");
    {
        let mut allowed = FIXTURES.lock().unwrap();
        let index = allowed
            .iter()
            .position(|p| p == port)
            .context("No simulated OBS server.")?;
        allowed.swap_remove(index);
    }
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(replay::save(*port, "", active, Duration::from_secs(5)))
}

pub(crate) fn simulated_obs(path: PathBuf) -> (u16, std::thread::JoinHandle<()>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    FIXTURES.lock().unwrap().push(port);
    let server = std::thread::spawn(move || {
        let result = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let listener = TcpListener::from_std(listener)?;
                timeout(Duration::from_secs(12), async {
                    let mut ws = handshake(&listener, Scenario::Active).await?;
                    let status = expect(&mut ws, "GetReplayBufferStatus").await?;
                    reply(&mut ws, status, 100, json!({"outputActive":true})).await?;
                    let save = expect(&mut ws, "SaveReplayBuffer").await?;
                    reply(&mut ws, save, 100, Value::Null).await?;
                    // Model a non-instantaneous recording. On Windows the
                    // filesystem timestamp can trail the request clock by a
                    // tick. Keep the real freshness check strict.
                    tokio::time::sleep(Duration::from_millis(30)).await;
                    {
                        use std::io::Write;
                        let mut file = std::fs::File::create_new(&path)?;
                        file.write_all(b"\0\0\0\x14ftypisom\0\0\0\0isom")?;
                    }
                    saved(&mut ws, path.to_str().context("Invalid test path.")?).await?;
                    no_more_requests(&mut ws).await;
                    Ok::<_, anyhow::Error>(())
                })
                .await?
            });
        FIXTURES.lock().unwrap().retain(|p| *p != port);
        result.unwrap();
    });
    (port, server)
}

#[test]
fn integration_fixture_only_writes_a_single_synthetic_replay() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("mock.mp4");
    let (port, server) = simulated_obs(path.clone());
    let target = Target::Obs(port, String::new());
    let outcome = simulated_trigger(&target, &|| true)?;
    assert_eq!(outcome.confirmed.as_ref(), Some(&path));
    assert_eq!(&std::fs::read(path)?[4..8], b"ftyp");
    server.join().unwrap();
    assert!(simulated_trigger(&target, &|| true).is_err());
    Ok(())
}

async fn read(ws: &mut Socket) -> Result<Value> {
    let msg = ws.next().await.context("missing OBS message")??;
    Ok(serde_json::from_str(
        msg.as_text().context("expected text")?,
    )?)
}

async fn send(ws: &mut Socket, msg: Value) -> Result<()> {
    ws.send(Message::text(msg.to_string())).await?;
    Ok(())
}

async fn handshake(listener: &TcpListener, case: Scenario) -> Result<Socket> {
    let (stream, _) = listener.accept().await?;
    let (_, mut ws) = ServerBuilder::new().accept(stream).await?;
    if case == Scenario::InvalidHello {
        ws.send(Message::text("invalid server hello")).await?;
        return Ok(ws);
    }
    if case == Scenario::Stalled {
        return Ok(ws);
    }
    let mut hello = json!({"op":0, "d":{"obsWebSocketVersion":"5.6.3","rpcVersion":1}});
    if case == Scenario::AuthDenied {
        hello["d"]["authentication"] = json!({"salt":"mock","challenge":"dummy"});
    }
    send(&mut ws, hello).await?;
    let identify = read(&mut ws).await?;
    assert_eq!(identify["op"], 1);
    assert_eq!(identify["d"]["eventSubscriptions"], 64);
    if case == Scenario::AuthDenied {
        assert!(identify["d"]["authentication"].is_string());
        assert!(!identify.to_string().contains("test-password"));
        ws.send(Message::close(Some(CloseCode::POLICY_VIOLATION), PRIVATE))
            .await?;
        return Ok(ws);
    }
    send(&mut ws, json!({"op":2, "d":{"negotiatedRpcVersion":1}})).await?;
    let request = expect(&mut ws, "GetVersion").await?;
    let version = if case == Scenario::OldVersion {
        "28.1.1"
    } else {
        "31.0.0"
    };
    reply(
        &mut ws,
        request,
        100,
        json!({
            "obsVersion":version,"obsWebSocketVersion":"5.6.3","rpcVersion":1,
            "availableRequests":["GetReplayBufferStatus","SaveReplayBuffer"],
            "supportedImageFormats":[], "platform":"windows","platformDescription":"test"
        }),
    )
    .await?;
    Ok(ws)
}

async fn expect(ws: &mut Socket, name: &str) -> Result<Value> {
    let req = read(ws).await?;
    assert_eq!(req["op"], 6);
    assert_eq!(req["d"]["requestType"], name);
    Ok(req)
}

async fn reply(ws: &mut Socket, req: Value, code: u16, data: Value) -> Result<()> {
    let status = if code == 100 {
        json!({"result":true,"code":100})
    } else {
        json!({"result":false,"code":code,"comment":PRIVATE})
    };
    send(
        ws,
        json!({
            "op":7,"d":{
                "requestType":req["d"]["requestType"],"requestId":req["d"]["requestId"],
                "requestStatus":status,"responseData":data
            }
        }),
    )
    .await
}

async fn event(ws: &mut Socket, name: &str, data: Value) -> Result<()> {
    send(
        ws,
        json!({
            "op":5,"d":{"eventType":name,"eventIntent":64,"eventData":data}
        }),
    )
    .await
}

async fn saved(ws: &mut Socket, path: &str) -> Result<()> {
    event(ws, "ReplayBufferSaved", json!({"savedReplayPath":path})).await
}

async fn state(ws: &mut Socket, active: bool, state: &str) -> Result<()> {
    event(
        ws,
        "ReplayBufferStateChanged",
        json!({
            "outputActive":active, "outputState":format!("OBS_WEBSOCKET_OUTPUT_{state}")
        }),
    )
    .await
}

async fn no_more_requests(ws: &mut Socket) {
    while let Some(Ok(message)) = ws.next().await {
        assert!(message.as_text().is_none(), "unexpected OBS request");
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Scenario {
    Active,
    EventBeforeReply,
    Disabled,
    Unavailable,
    UnknownStatus,
    MalformedStatus,
    Declined,
    StoppedDuringSave,
    Cancelled,
    CancelledAfterSave,
    AuthDenied,
    InvalidHello,
    OldVersion,
    Stalled,
    NoAck,
    WrongAck,
    NoEvent,
    Disconnect,
    CompetingEvents,
    Transition,
    UnsafePath,
    StaleEvent,
}

async fn fake_obs(listener: &TcpListener, case: Scenario, active: &AtomicBool) -> Result<()> {
    use Scenario::*;
    let mut ws = handshake(listener, case).await?;
    if matches!(case, InvalidHello | AuthDenied | OldVersion | Stalled) {
        no_more_requests(&mut ws).await;
        return Ok(());
    }

    let status = expect(&mut ws, "GetReplayBufferStatus").await?;
    if case == MalformedStatus {
        reply(&mut ws, status, 100, json!({"outputActive":"true"})).await?;
        no_more_requests(&mut ws).await;
        return Ok(());
    }
    let code = match case {
        Unavailable => 604,
        UnknownStatus => 500,
        _ => 100,
    };
    if case == StaleEvent {
        saved(&mut ws, SAVED).await?;
    }
    if case == Cancelled {
        active.store(false, Ordering::Release);
    }
    reply(
        &mut ws,
        status,
        code,
        json!({"outputActive":case != Disabled}),
    )
    .await?;
    if matches!(case, Disabled | Unavailable | UnknownStatus | Cancelled) {
        no_more_requests(&mut ws).await;
        return Ok(());
    }

    let mut save = expect(&mut ws, "SaveReplayBuffer").await?;
    if matches!(case, NoAck | WrongAck) {
        saved(&mut ws, SAVED).await?;
        if case == WrongAck {
            save["d"]["requestId"] = json!("9999");
            reply(&mut ws, save, 100, Value::Null).await?;
        }
        no_more_requests(&mut ws).await;
        return Ok(());
    }
    if matches!(case, EventBeforeReply | Declined) {
        saved(&mut ws, SAVED).await?;
    }
    let code = match case {
        Declined => 500,
        StoppedDuringSave => 501,
        _ => 100,
    };
    reply(&mut ws, save, code, Value::Null).await?;
    match case {
        Active => saved(&mut ws, SAVED).await?,
        CancelledAfterSave => active.store(false, Ordering::Release),
        Disconnect | StaleEvent => return Ok(()),
        UnsafePath => saved(&mut ws, r"\\server\share\replay.mkv").await?,
        Transition => {
            state(&mut ws, false, "STOPPING").await?;
            saved(&mut ws, SAVED).await?;
        }
        CompetingEvents => {
            saved(&mut ws, SAVED).await?;
            saved(&mut ws, r"C:\Clips\other.mkv").await?;
        }
        _ => {}
    }
    no_more_requests(&mut ws).await;
    Ok(())
}

async fn simulate(case: Scenario) -> Result<Result<TriggerOutcome>> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let limit = if matches!(
        case,
        Scenario::Stalled | Scenario::NoAck | Scenario::WrongAck | Scenario::NoEvent
    ) {
        Duration::from_millis(500)
    } else {
        WAIT
    };
    let active = AtomicBool::new(true);
    let server = fake_obs(&listener, case, &active);
    let client = replay::save(
        port,
        "test-password",
        || active.load(Ordering::Acquire),
        limit,
    );
    let (result, server) = timeout(WAIT + Duration::from_secs(1), async {
        tokio::join!(client, server)
    })
    .await
    .with_context(|| format!("{case:?} stalled"))?;
    server.with_context(|| format!("{case:?} simulator failed"))?;
    Ok(result)
}

#[tokio::test(flavor = "current_thread")]
async fn obs_requires_a_running_buffer_and_checks_the_save_response() -> Result<()> {
    use Scenario::*;
    for (case, reason) in [
        (Disabled, "start Replay Buffer"),
        (Unavailable, "start Replay Buffer"),
        (UnknownStatus, "Cannot check"),
        (MalformedStatus, "Cannot check"),
        (Declined, "did not confirm"),
        (StoppedDuringSave, "stopped"),
        (Cancelled, "cancelled"),
        (CancelledAfterSave, "cancelled"),
        (AuthDenied, "Cannot connect"),
        (InvalidHello, "Cannot connect"),
        (OldVersion, "30.2"),
        (Stalled, "timed out"),
        (NoAck, "timed out"),
        (WrongAck, "timed out"),
    ] {
        let message = format!("{:#}", simulate(case).await?.unwrap_err());
        assert!(message.contains(reason), "{case:?} produced {message}");
        assert!(!message.contains(PRIVATE) && !message.contains("test-password"));
    }
    Ok(())
}

#[tokio::test(flavor = "current_thread")]
async fn obs_only_confirms_a_unique_local_save_event_and_positive_reply() -> Result<()> {
    use Scenario::*;
    for case in [
        Active,
        EventBeforeReply,
        NoEvent,
        Disconnect,
        CompetingEvents,
        Transition,
        UnsafePath,
        StaleEvent,
        Active,
    ] {
        let result = simulate(case).await??;
        if matches!(case, Active | EventBeforeReply) {
            assert_eq!(
                result.confirmed.as_deref(),
                Some(Path::new(SAVED)),
                "{case:?}"
            );
            assert!(result.message.contains("saved replay"));
        } else {
            assert!(result.confirmed.is_none(), "{case:?}");
            assert!(result.message.contains("accepted"));
        }
        assert!(!result.message.contains(SAVED));
    }
    Ok(())
}

async fn observe(monitor: &ReplayMonitor, expected: Option<bool>) -> Result<()> {
    timeout(WAIT, async {
        while monitor.active() != expected {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .with_context(|| format!("missing status {expected:?}"))?;
    Ok(())
}

#[tokio::test(flavor = "current_thread")]
async fn live_monitor_recovers_without_requesting_or_retrying_a_save() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let monitor = ReplayMonitor::start(&Default::default(), port, String::new());
    timeout(Duration::from_secs(8), async {
        let mut ws = handshake(&listener, Scenario::Active).await?;
        let req = expect(&mut ws, "GetReplayBufferStatus").await?;
        reply(&mut ws, req, 100, json!({"outputActive":true})).await?;
        observe(&monitor, Some(true)).await?;
        state(&mut ws, true, "STOPPING").await?;
        observe(&monitor, None).await?;
        state(&mut ws, false, "STOPPED").await?;
        observe(&monitor, Some(false)).await?;
        state(&mut ws, true, "STARTED").await?;
        observe(&monitor, Some(true)).await?;
        ws.send(Message::close(None, "")).await?;
        observe(&monitor, None).await?;
        no_more_requests(&mut ws).await;
        let mut ws = handshake(&listener, Scenario::Unavailable).await?;
        let req = expect(&mut ws, "GetReplayBufferStatus").await?;
        reply(&mut ws, req, 604, Value::Null).await?;
        observe(&monitor, Some(false)).await?;
        state(&mut ws, true, "STARTED").await?;
        observe(&monitor, Some(true)).await?;
        drop(monitor);
        no_more_requests(&mut ws).await;
        Ok(())
    })
    .await?
}
