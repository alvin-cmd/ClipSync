//! The approval queue belongs to one lobby. Nothing here persists in settings.
mod files;
#[cfg(test)]
mod tests;
mod transport;

use crate::lobby::Lobby;
use anyhow::{Result, ensure};
use eframe::egui;
use files::Clip;
use shortroom::Member;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicU64, Ordering},
};
use std::time::SystemTime;
use tokio::sync::Notify;

pub(crate) use files::check_folder;
pub use files::{choose, inbox, open};

#[derive(Default, Clone)]
pub struct View {
    pub folder: Option<PathBuf>,
    pub automatic: bool,
    pub next: Option<(PathBuf, u64)>,
    pub queued: usize,
    pub received: usize,
    pub sending: bool,
    pub message: String,
}

#[derive(Default)]
struct Queue {
    view: View,
    pending: VecDeque<Clip>,
    outgoing: Option<Clip>,
    members: Vec<Member>,
    watching: bool,
    paused: bool,
    closed: bool,
    generation: u64,
}

#[derive(Default, Clone)]
pub struct Clips {
    inner: Arc<Mutex<Queue>>,
    epoch: Arc<AtomicU64>,
    wake: Arc<Notify>,
    ctx: egui::Context,
}

pub struct Capture {
    generation: u64,
    folder: PathBuf,
    since: SystemTime,
    automatic: bool,
}

impl Clips {
    pub fn new(ctx: &egui::Context) -> Self {
        Self {
            ctx: ctx.clone(),
            ..Default::default()
        }
    }

    pub fn start(&self, lobby: Weak<Lobby>) -> Result<()> {
        let me = self.clone();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        std::thread::Builder::new()
            .name("lobby-clips".into())
            .spawn(move || {
                rt.block_on(transport::run(me, lobby));
            })?;
        Ok(())
    }

    pub fn view(&self) -> View {
        let q = self.inner.lock().unwrap();
        View {
            next: q.pending.front().map(|c| (c.path.clone(), c.size)),
            queued: q.pending.len(),
            ..q.view.clone()
        }
    }

    fn update(&self, f: impl FnOnce(&mut Queue)) {
        f(&mut self.inner.lock().unwrap());
        self.ctx.request_repaint();
    }

    fn note(&self, text: impl Into<String>) {
        self.update(|q| q.view.message = text.into());
    }

    fn invalidate(&self, q: &mut Queue) {
        self.epoch.fetch_add(1, Ordering::AcqRel);
        q.generation += 1;
        q.view.automatic = false;
        q.watching = false;
        q.outgoing = None;
        q.view.sending = false;
        self.wake.notify_one();
    }

    pub fn roster(&self, members: &[Member]) {
        self.update(|q| {
            if q.members != members {
                if q.view.automatic || q.view.sending {
                    q.view.message =
                        "Players changed. Review the recipients before sending again.".into();
                }
                self.invalidate(q);
                q.members = members.to_vec();
            }
        });
    }

    pub fn pause(&self, paused: bool) {
        self.update(|q| {
            if q.paused != paused {
                self.invalidate(q);
                q.paused = paused;
                q.view.message = if paused {
                    "Sharing paused."
                } else {
                    "Review each clip before sending."
                }
                .into();
            }
        });
    }

    pub fn close(&self) {
        self.update(|q| {
            q.closed = true;
            q.pending.clear();
            self.invalidate(q);
        });
    }

    pub fn set_folder(&self, folder: Option<PathBuf>) -> Result<()> {
        if let Some(path) = &folder {
            files::check_folder(path)?;
        }
        self.replace_folder(folder);
        Ok(())
    }

    pub(crate) fn replace_folder(&self, folder: Option<PathBuf>) {
        self.update(|q| {
            q.generation += 1;
            q.watching = false;
            q.view.folder = folder;
            q.view.automatic = false;
            q.view.message.clear();
        });
    }

    pub fn automatic(&self, enabled: bool, recipients: &[Member]) -> Result<()> {
        let mut q = self.inner.lock().unwrap();
        if enabled {
            ensure!(
                !q.paused && !q.closed && q.view.folder.is_some(),
                "Choose a recorder folder first."
            );
            ensure!(
                q.members == recipients && recipients.len() > 1,
                "Check the player list first."
            );
        }
        q.view.automatic = enabled;
        q.view.message.clear();
        Ok(())
    }

    pub fn capture(&self) -> Option<Capture> {
        let mut q = self.inner.lock().unwrap();
        let folder = q.view.folder.clone()?;
        if q.paused || q.closed || q.members.len() < 2 {
            return None;
        }
        if q.watching {
            q.generation += 1;
            q.watching = false;
            q.view.message = "Two requests overlapped. Choose the correct file manually.".into();
            self.ctx.request_repaint();
            return None;
        }
        q.watching = true;
        Some(Capture {
            generation: q.generation,
            folder,
            since: SystemTime::now(),
            automatic: q.view.automatic,
        })
    }

    pub fn after_save(&self, capture: Capture, sent: bool) {
        let this = self.clone();
        if !sent {
            self.update(|q| {
                if q.generation == capture.generation {
                    q.watching = false;
                }
            });
            return;
        }
        let generation = capture.generation;
        let result = std::thread::Builder::new()
            .name("new-replay".into())
            .spawn(move || {
                let found = files::wait_for_replay(&capture, || {
                    this.inner.lock().unwrap().generation == generation
                });
                this.update(|q| {
                    if q.generation != generation {
                        return;
                    }
                    q.watching = false;
                    match found {
                        Ok(clip) if capture.automatic && q.view.automatic && !q.view.sending => {
                            q.outgoing = Some(clip);
                            q.view.sending = true;
                            this.wake.notify_one();
                        }
                        Ok(clip) => q.enqueue(clip),
                        Err(e) => q.view.message = e.to_string(),
                    }
                });
            });
        if result.is_err() {
            self.update(|q| {
                q.watching = false;
                q.view.message = "Couldn’t monitor this folder. Choose a clip manually.".into();
            });
        }
    }

    pub fn add(&self, path: PathBuf) -> Result<()> {
        let clip = Clip::open(path)?;
        self.update(|q| q.enqueue(clip));
        Ok(())
    }

    pub fn skip(&self) {
        self.update(|q| {
            q.pending.pop_front();
            q.view.message = "Kept on this PC.".into();
        });
    }

    pub fn send(&self, recipients: &[Member]) -> Result<()> {
        let mut q = self.inner.lock().unwrap();
        ensure!(
            !q.paused && !q.closed && !q.view.sending,
            "Sharing isn’t available right now."
        );
        ensure!(
            q.members == recipients && recipients.len() > 1,
            "The player list changed. Review it again."
        );
        ensure!(!q.pending.is_empty(), "Choose a clip first.");
        q.outgoing = q.pending.pop_front();
        q.view.sending = true;
        q.view.message.clear();
        self.wake.notify_one();
        Ok(())
    }
}

impl Queue {
    fn enqueue(&mut self, clip: Clip) {
        if self.pending.len() >= 8 {
            self.view.message = "Review your queued clips, then choose the file manually.".into();
        } else {
            self.pending.push_back(clip);
            self.view.message.clear();
        }
    }
}
