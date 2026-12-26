use crate::lobby::{Action, Event, Lobby, Welcome};
use crate::recorder::{Settings, Target};
use crate::shortcut::Binding;
use anyhow::{Result, bail};
use eframe::egui;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::thread;

pub enum Update {
    Joined(Welcome),
    Room(Event),
    Message(String),
    Failed(String),
    Closed(String),
}

#[derive(Clone)]
struct Feed {
    tx: mpsc::Sender<Update>,
    ctx: egui::Context,
}
impl Feed {
    fn post(&self, event: Update) {
        if self.tx.send(event).is_ok() {
            self.ctx.request_repaint();
        }
    }
}

pub struct Session {
    tx: mpsc::SyncSender<Action>,
    pub rx: mpsc::Receiver<Update>,
    /// Cancellation is independent of the control queue, including while joining.
    alive: Arc<AtomicBool>,
    armed: Arc<AtomicBool>,
}

impl Session {
    pub fn start(ctx: &egui::Context, settings: Settings, invite: Option<String>) -> Result<Self> {
        let (group, target) = settings.route()?;
        let (tx, commands) = mpsc::sync_channel(8);
        let (events, rx) = mpsc::channel();
        let feed = Feed {
            tx: events,
            ctx: ctx.clone(),
        };
        let this = Self {
            tx: tx.clone(),
            rx,
            alive: Arc::new(AtomicBool::new(true)),
            armed: Arc::new(AtomicBool::new(true)),
        };
        let alive = this.alive.clone();
        let armed = this.armed.clone();
        thread::Builder::new().name("lobby".into()).spawn(move || {
            let run = || -> Result<()> {
                let (mut lobby, welcome) = Lobby::open(&settings.player, invite.as_deref())?;
                if !alive.load(Ordering::Acquire) {
                    return Ok(());
                }
                let enabled = armed.clone();
                let _binding = if cfg!(test) {
                    None
                } else {
                    Some(Binding::start(group, move || {
                        if enabled.load(Ordering::Acquire) {
                            let _ = tx.try_send(Action::Clip);
                        }
                    })?)
                };
                let output = start_output(target, alive.clone(), armed.clone(), feed.clone())?;
                feed.post(Update::Joined(welcome));
                let dispatch = |event: Event| {
                    if !alive.load(Ordering::Acquire) {
                        return;
                    }
                    if let Event::Save(_) = event {
                        if !armed.load(Ordering::Acquire) {
                            return;
                        }
                        if output.try_send(()).is_err() {
                            feed.post(Update::Failed("Recorder is busy. Request skipped.".into()));
                            return;
                        }
                    }
                    feed.post(Update::Room(event));
                };
                while alive.load(Ordering::Acquire) {
                    if let Ok(command) = commands.try_recv()
                        && (!matches!(command, Action::Clip) || armed.load(Ordering::Acquire))
                    {
                        match lobby.action(command) {
                            Ok(Some(event)) => dispatch(event),
                            Ok(None) => {}
                            Err(e) => feed.post(Update::Failed(format!("{e:#}"))),
                        }
                    }
                    if let Some(event) = lobby.next_event()? {
                        dispatch(event);
                    }
                }
                Ok(())
            };
            let result = run();
            alive.store(false, Ordering::Release);
            if let Err(e) = result {
                feed.post(Update::Closed(format!("{e:#}")));
            }
        })?;
        Ok(this)
    }

    pub fn command(&self, action: Action) -> Result<()> {
        if self.tx.try_send(action).is_err() {
            bail!("The lobby is busy. Try again.");
        }
        Ok(())
    }

    pub fn armed(&self) -> bool {
        self.armed.load(Ordering::Acquire)
    }
    pub fn set_armed(&self, enabled: bool) {
        self.armed.store(enabled, Ordering::Release);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.set_armed(false);
        self.alive.store(false, Ordering::Release);
    }
}

// Recorder I/O (notably a slow OBS connection) must never block room traffic.
// A zero-capacity channel deliberately drops saves instead of replaying them later.
fn start_output(
    target: Target,
    alive: Arc<AtomicBool>,
    armed: Arc<AtomicBool>,
    feed: Feed,
) -> Result<mpsc::SyncSender<()>> {
    let (tx, jobs) = mpsc::sync_channel(0);
    let (init, started) = mpsc::sync_channel(0);
    thread::Builder::new()
        .name("local-recorder".into())
        .spawn(move || {
            let _ = init.send(());
            while jobs.recv().is_ok() {
                if !alive.load(Ordering::Acquire) {
                    break;
                }
                if armed.load(Ordering::Acquire) {
                    feed.post(match target.trigger() {
                        Ok(text) => Update::Message(text),
                        Err(e) => Update::Failed(format!("{e:#}")),
                    });
                }
            }
        })?;
    started.recv()?;
    Ok(tx)
}
