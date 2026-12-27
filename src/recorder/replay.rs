//! The replay buffer is the only integration with a live activity signal.
use super::TriggerOutcome;
use anyhow::{Context as _, Result, anyhow, ensure};
use eframe::egui::Context;
use futures_util::StreamExt;
use obws::{
    Client,
    client::ConnectConfig,
    error::Error,
    events::{Event, EventStream, OutputState},
    requests::EventSubscription,
    responses::StatusCode,
};
use std::path::PathBuf;
use std::time::Duration;
use tokio::{
    sync::watch,
    time::{Instant, sleep, timeout, timeout_at},
};

const LIMIT: Duration = Duration::from_secs(3);

async fn connect(port: u16, password: &str) -> Result<Client> {
    Client::connect_with_config(ConnectConfig {
        host: "127.0.0.1",
        port,
        password: (!password.is_empty()).then_some(password),
        dangerous: None,
        event_subscriptions: Some(EventSubscription::OUTPUTS),
        broadcast_capacity: 32,
        connect_timeout: LIMIT,
    })
    .await
    // Neither server-supplied error strings nor credentials belong in the UI.
    .map_err(|error| match error {
        Error::ObsStudioVersion(..) | Error::ObsWebsocketVersion(..) | Error::RpcVersion { .. } => {
            anyhow!("Use OBS 30.2 or newer and obs-websocket 5.5 or a later 5.x release.")
        }
        Error::Timeout => anyhow!("OBS timed out. Check its local WebSocket server."),
        _ => anyhow!("Cannot connect to OBS. Check the WebSocket server, port and password."),
    })
}

fn disabled(error: &Error) -> bool {
    matches!(
        error,
        Error::Api {
            code: StatusCode::InvalidResourceState | StatusCode::OutputNotRunning,
            ..
        }
    )
}

async fn status(client: &Client) -> Result<bool> {
    match client.replay_buffer().status().await {
        Ok(active) => Ok(active),
        // OBS can report a disabled output as unavailable (604).
        Err(e) if disabled(&e) => Ok(false),
        Err(_) => Err(anyhow!("Cannot check the OBS replay buffer.")),
    }
}

pub(super) async fn save(
    port: u16,
    password: &str,
    active: impl Fn() -> bool,
    limit: Duration,
) -> Result<TriggerOutcome> {
    ensure!(active(), "Clip request cancelled.");
    let deadline = Instant::now() + limit;
    let request = async {
        let client = connect(port, password).await?;
        ensure!(
            status(&client).await?,
            "Enable and start Replay Buffer in OBS first."
        );
        // Subscribe after the status check so earlier saves cannot be reused.
        // Listen before sending in case the event races the acknowledgement.
        let events = client
            .events()
            .map_err(|_| anyhow!("OBS disconnected before saving."))?;
        ensure!(Instant::now() < deadline, "OBS timed out before saving.");
        ensure!(active(), "Clip request cancelled.");
        client.replay_buffer().save().await.map_err(|e| {
            if disabled(&e) {
                anyhow!("OBS Replay Buffer stopped. Start it again before saving.")
            } else {
                anyhow!("OBS did not confirm the save request. Check your recording folder.")
            }
        })?;
        Ok::<_, anyhow::Error>((client, events))
    };

    let save_once = async {
        let (_client, mut events) = timeout_at(deadline, request)
            .await
            .context("OBS timed out. Check the server and recording folder before retrying.")??;
        // An acknowledgement alone does not mean a file was written. Never
        // retry a save or use a cached path when a notification is missing.
        let until = deadline.min(Instant::now() + Duration::from_secs(2));
        let confirmed = timeout_at(until, saved_path(&mut events))
            .await
            .ok()
            .flatten();
        ensure!(active(), "Clip request cancelled.");
        Ok(TriggerOutcome {
            message: if confirmed.is_some() {
                "OBS reported a saved replay."
            } else {
                "OBS accepted the request. Check your recording folder for the clip."
            }
            .into(),
            confirmed,
        })
    };
    // A slow socket should not keep the recorder busy after a pause or exit.
    tokio::select! {
        result = save_once => result,
        _ = async { while active() { sleep(Duration::from_millis(50)).await; } } =>
            Err(anyhow!("Clip request cancelled.")),
    }
}

async fn saved_path(events: &mut EventStream) -> Option<PathBuf> {
    // OBS sends no request ID on ReplayBufferSaved. Reject competing saves
    // in the same burst and transitions while saving. The sharing worker also
    // requires an unambiguous new file in the user's chosen folder.
    let mut candidate = None;
    let mut settle = None;
    loop {
        let event = match settle {
            None => events.next().await?,
            Some(until) => match timeout_at(until, events.next()).await {
                Ok(Some(event)) => event,
                // A lagged broadcast receiver can also yield None, so do not
                // treat an interrupted stream as an unambiguous save.
                Ok(None) => return None,
                Err(_) => return candidate,
            },
        };
        match event {
            Event::ReplayBufferSaved { path } => {
                if candidate.is_some()
                    || !crate::clips::local_path(&path)
                    || path.file_name().is_none()
                    || path.as_os_str().to_string_lossy().ends_with(['/', '\\'])
                {
                    return None;
                }
                candidate = Some(path);
                settle = Some(Instant::now() + Duration::from_millis(100));
            }
            Event::ReplayBufferStateChanged { .. } => return None,
            _ => {}
        }
    }
}

pub struct ReplayMonitor(watch::Receiver<Option<bool>>);

impl ReplayMonitor {
    pub fn start(ctx: &Context, port: u16, password: String) -> Self {
        let (send, receive) = watch::channel(None);
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("obs-status".into())
            .spawn(move || {
                if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    rt.block_on(async {
                        tokio::select! {
                            _ = send.closed() => (),
                            _ = monitor(port, &password, &send, &ctx) => (),
                        }
                    });
                }
                drop(send);
                ctx.request_repaint();
            });
        Self(receive)
    }

    pub fn active(&self) -> Option<bool> {
        // A disconnected socket invalidates the last observation immediately.
        self.0.has_changed().ok()?;
        *self.0.borrow()
    }
}

fn publish(state: &watch::Sender<Option<bool>>, ctx: &Context, value: Option<bool>) {
    if state.send_replace(value) != value {
        ctx.request_repaint();
    }
}

async fn monitor(port: u16, password: &str, state: &watch::Sender<Option<bool>>, ctx: &Context) {
    // Reconnect even if the UI is hidden and OBS restarted between scans.
    // Dropping the receiver cancels both the attempts and the retry sleep.
    let mut delay = Duration::from_secs(1);
    loop {
        let _ = listen(port, password, state, ctx).await;
        if state.borrow().is_some() {
            delay = Duration::from_secs(1);
        }
        publish(state, ctx, None);
        sleep(delay).await;
        delay = (delay * 2).min(Duration::from_secs(30));
    }
}

async fn listen(
    port: u16,
    password: &str,
    state: &watch::Sender<Option<bool>>,
    ctx: &Context,
) -> Result<()> {
    let client = timeout(LIMIT, connect(port, password)).await??;
    let mut events = client.events()?;
    let mut current = Some(timeout(LIMIT, status(&client)).await??);
    let mut check = tokio::time::interval(Duration::from_secs(15));
    check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    check.tick().await;
    loop {
        publish(state, ctx, current);
        tokio::select! {
            event = events.next() => match event {
                Some(Event::ReplayBufferStateChanged { active, state }) => {
                    current = match (active, state) {
                        (true, OutputState::Started) => Some(true),
                        (false, OutputState::Stopped) => Some(false),
                        _ => None,
                    };
                }
                Some(_) => continue,
                None => break,
            },
            _ = check.tick() => {
                current = Some(timeout(LIMIT, status(&client)).await??);
            }
        }
    }
    Ok(())
}
