//! The replay buffer is the only integration with a live activity signal.
use anyhow::Result;
use eframe::egui::Context;
use futures_util::StreamExt;
use obws::{
    Client,
    client::ConnectConfig,
    events::{Event, OutputState},
    requests::EventSubscription,
};
use std::time::Duration;
use tokio::{sync::watch, time::timeout};

const LIMIT: Duration = Duration::from_secs(3);

pub(super) async fn connect(port: u16, password: &str, monitor: bool) -> Result<Client> {
    Ok(Client::connect_with_config(ConnectConfig {
        host: "127.0.0.1",
        port,
        password: (!password.is_empty()).then_some(password),
        dangerous: None,
        event_subscriptions: Some(if monitor {
            EventSubscription::OUTPUTS
        } else {
            EventSubscription::NONE
        }),
        broadcast_capacity: 32,
        connect_timeout: LIMIT,
    })
    .await?)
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
                            _ = listen(port, &password, &send, &ctx) => (),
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

async fn listen(
    port: u16,
    password: &str,
    state: &watch::Sender<Option<bool>>,
    ctx: &Context,
) -> Result<()> {
    let client = timeout(LIMIT, connect(port, password, true)).await??;
    let mut events = client.events()?;
    let mut current = Some(timeout(LIMIT, client.replay_buffer().status()).await??);
    let mut check = tokio::time::interval(Duration::from_secs(15));
    check.tick().await;
    loop {
        if state.send_replace(current) != current {
            ctx.request_repaint();
        }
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
                current = Some(timeout(LIMIT, client.replay_buffer().status()).await??);
            }
        }
    }
    Ok(())
}
