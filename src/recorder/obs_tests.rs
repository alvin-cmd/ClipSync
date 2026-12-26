//! Exercise the real OBS client without connecting to a running recorder.
use super::obs_save;
use anyhow::{Context, Result};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio_websockets::{Message, ServerBuilder};

async fn fake_obs(listener: TcpListener, active: bool) -> Result<()> {
    let (stream, _) = listener.accept().await?;
    let (_, mut ws) = ServerBuilder::new().accept(stream).await?;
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
        ("GetReplayBufferStatus", json!({"outputActive":active})),
    ];
    if active {
        requests.push(("SaveReplayBuffer", Value::Null));
    }
    for (name, data) in requests {
        let message = ws.next().await.context("missing request")??;
        let req: Value = serde_json::from_str(message.as_text().context("expected text")?)?;
        assert_eq!(req["op"], 6);
        assert_eq!(req["d"]["requestType"], name);
        ws.send(Message::text(
            json!({
                "op":7,"d":{
                    "requestType":name,"requestId":req["d"]["requestId"],
                    "requestStatus":{"result":true,"code":100},"responseData":data
                }
            })
            .to_string(),
        ))
        .await?;
    }
    Ok(())
}

#[test]
fn saves_only_if_obs_replay_buffer_is_running() -> Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            for active in [true, false] {
                let listener = TcpListener::bind("127.0.0.1:0").await?;
                let port = listener.local_addr()?.port();
                let server = tokio::spawn(fake_obs(listener, active));
                let result =
                    tokio::time::timeout(Duration::from_secs(3), obs_save(port, "")).await?;
                server.await??;
                if active {
                    result?;
                } else {
                    assert!(
                        result
                            .unwrap_err()
                            .to_string()
                            .contains("Start Replay Buffer")
                    );
                }
            }
            Ok(())
        })
}
