//! Exercise the real OBS client without connecting to a running recorder.
use super::obs_save;
use anyhow::{Context, Result};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio_websockets::{Message, ServerBuilder};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Scenario {
    Active,
    Monitor,
    Disabled,
    Declined,
    Cancelled,
    AuthDenied,
    InvalidHello,
    Stalled,
}

async fn fake_obs(listener: TcpListener, case: Scenario) -> Result<()> {
    let (stream, _) = listener.accept().await?;
    let (_, mut ws) = ServerBuilder::new().accept(stream).await?;
    if case == Scenario::InvalidHello {
        ws.send(Message::text("invalid server hello")).await?;
        return Ok(());
    }
    if case == Scenario::Stalled {
        // The client must time out instead of retrying.
        let _ = ws.next().await;
        return Ok(());
    }
    ws.send(Message::text(
        json!({
            "op":0, "d":{"obsWebSocketVersion":"5.6.3","rpcVersion":1}
        })
        .to_string(),
    ))
    .await?;
    let hello = ws.next().await.context("missing identify")??;
    let identify: Value = serde_json::from_str(hello.as_text().context("expected text")?)?;
    assert_eq!(identify["op"], 1);
    if case == Scenario::AuthDenied {
        ws.send(Message::close(
            Some(tokio_websockets::proto::CloseCode::POLICY_VIOLATION),
            "private OBS error text",
        ))
        .await?;
        return Ok(());
    }
    ws.send(Message::text(
        json!({
            "op":2, "d":{"negotiatedRpcVersion":1}
        })
        .to_string(),
    ))
    .await?;

    let mut requests = vec![
        (
            "GetVersion",
            json!({
                "obsVersion":"31.0.0","obsWebSocketVersion":"5.6.3","rpcVersion":1,
                "availableRequests":["GetReplayBufferStatus","SaveReplayBuffer"],
                "supportedImageFormats":[], "platform":"windows","platformDescription":"test"
            }),
        ),
        (
            "GetReplayBufferStatus",
            json!({"outputActive":case != Scenario::Disabled}),
        ),
    ];
    if matches!(case, Scenario::Active | Scenario::Declined) {
        requests.push(("SaveReplayBuffer", Value::Null));
    }
    for (name, data) in requests {
        let message = ws.next().await.context("missing request")??;
        let req: Value = serde_json::from_str(message.as_text().context("expected text")?)?;
        assert_eq!(req["op"], 6);
        assert_eq!(req["d"]["requestType"], name);
        let status = if case == Scenario::Declined && name == "SaveReplayBuffer" {
            json!({"result":false,"code":500,"comment":"private OBS error text"})
        } else {
            json!({"result":true,"code":100})
        };
        ws.send(Message::text(
            json!({
                "op":7,"d":{
                    "requestType":name,"requestId":req["d"]["requestId"],
                    "requestStatus":status,"responseData":data
                }
            })
            .to_string(),
        ))
        .await?;
    }
    if case == Scenario::Monitor {
        assert_eq!(identify["d"]["eventSubscriptions"], 64);
        tokio::time::sleep(Duration::from_millis(100)).await;
        ws.send(Message::text(
            json!({
                "op": 5, "d": {"eventType":"ReplayBufferStateChanged","eventIntent":64,
                  "eventData":{"outputActive":false,"outputState":"OBS_WEBSOCKET_OUTPUT_STOPPED"}}
            })
            .to_string(),
        ))
        .await?;
        tokio::time::sleep(Duration::from_millis(120)).await;
        ws.send(Message::close(None, "")).await?;
    }
    if matches!(
        case,
        Scenario::Disabled | Scenario::Cancelled | Scenario::Monitor
    ) {
        while let Some(Ok(message)) = ws.next().await {
            assert!(message.as_text().is_none(), "unexpected OBS request");
        }
    }
    Ok(())
}

#[test]
fn obs_requires_a_running_buffer_and_checks_the_save_response() -> Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            for case in [
                Scenario::Active,
                Scenario::Disabled,
                Scenario::Declined,
                Scenario::Cancelled,
                Scenario::AuthDenied,
                Scenario::InvalidHello,
                Scenario::Stalled,
                Scenario::Active,
            ] {
                let listener = TcpListener::bind("127.0.0.1:0").await?;
                let port = listener.local_addr()?.port();
                let server = tokio::spawn(fake_obs(listener, case));
                let timeout = if case == Scenario::Stalled {
                    Duration::from_millis(500)
                } else {
                    Duration::from_secs(3)
                };
                let result = obs_save(port, "", || case != Scenario::Cancelled, timeout).await;
                let joined = tokio::time::timeout(Duration::from_secs(3), server).await?;
                joined??;
                let reason = match case {
                    Scenario::Active => {
                        assert_eq!(result?, "OBS accepted the save request.");
                        continue;
                    }
                    Scenario::Disabled => "Start Replay Buffer",
                    Scenario::Declined => "did not confirm",
                    Scenario::Cancelled => "cancelled",
                    Scenario::AuthDenied | Scenario::InvalidHello => "Cannot connect",
                    Scenario::Stalled => "timed out",
                    Scenario::Monitor => unreachable!("read-only test uses a separate connection"),
                };
                let message = format!("{:#}", result.unwrap_err());
                assert!(message.contains(reason), "{case:?} produced {message}");
                assert!(!message.contains("private OBS error text"));
            }
            Ok(())
        })
}

#[test]
fn live_monitor_observes_changes_without_requesting_a_save() -> Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await?;
            let port = listener.local_addr()?.port();
            let server = tokio::spawn(fake_obs(listener, Scenario::Monitor));
            let monitor = super::ReplayMonitor::start(&Default::default(), port, String::new());
            for expected in [Some(true), Some(false), None] {
                tokio::time::timeout(Duration::from_secs(3), async {
                    while monitor.active() != expected {
                        tokio::time::sleep(Duration::from_millis(5)).await;
                    }
                })
                .await
                .with_context(|| format!("missing status {expected:?}"))?;
            }
            server.await??;
            Ok(())
        })
}
