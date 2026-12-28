//! The approval queue belongs to one lobby. Nothing here persists in settings.
mod files;
mod incoming;
pub(crate) mod library;
pub(crate) mod media;
#[cfg(test)]
mod tests;
mod transport;

use crate::lobby::Lobby;
use anyhow::{Result, ensure};
use eframe::egui;
pub(crate) use files::{Clip, MAX_BYTES};
use shortroom::Member;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicU64, Ordering},
};
use std::time::{Duration, Instant, SystemTime};
use tokio::{sync::Notify, task::AbortHandle};

pub(crate) use files::{check_folder, local_path, pin_folder};
pub use files::{choose, inbox, open};

const QUEUE_LIMIT: usize = 8;

#[derive(Default, Clone)]
pub struct View {
    pub folder: Option<PathBuf>,
    pub automatic: bool,
    pub next: Option<(PathBuf, u64, u64)>,
    pub queued: usize,
    pub received: usize,
    pub sending: bool,
    /// Bytes queued locally and the total for this PC's direct connections.
    pub progress: Option<(u64, u64)>,
    /// Upload results stay visible through inbox traffic and review actions.
    pub last_delivery: String,
    pub message: String,
}

#[derive(Clone, Copy)]
struct Approval {
    id: u64,
    identity: files::FileId,
    automatic: bool,
}

#[derive(Default)]
struct Queue {
    banner: crate::banner::Settings,
    view: View,
    pending: VecDeque<Clip>,
    outgoing: Option<Clip>,
    active: Option<Approval>,
    upload: Option<AbortHandle>,
    last_progress: Option<Instant>,
    members: Vec<Member>,
    watching: bool,
    paused: bool,
    drain_on_resume: bool,
    closed: bool,
    generation: u64,
}

#[derive(Default, Clone)]
pub struct Clips {
    power: crate::window::PowerEpoch,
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
            next: q.pending.front().map(|c| (c.path.clone(), c.size, c.id)),
            queued: q.pending.len(),
            sending: q.active.is_some(),
            ..q.view.clone()
        }
    }

    pub fn set_banner(&self, settings: crate::banner::Settings) {
        self.inner.lock().unwrap().banner = settings;
    }

    pub fn notice(&self, notice: crate::banner::Notice) {
        let q = self.inner.lock().unwrap();
        if !q.closed && !q.paused {
            q.banner.notify(notice);
        }
    }

    fn update(&self, f: impl FnOnce(&mut Queue)) {
        f(&mut self.inner.lock().unwrap());
        self.ctx.request_repaint();
    }

    fn progress(&self, id: u64, sent: u64, total: u64) {
        let mut q = self.inner.lock().unwrap();
        if !q.sending(id) {
            return;
        }
        let done = {
            let (done, _) = q.view.progress.get_or_insert((0, total));
            *done += sent;
            *done == total
        };
        if done
            || q.last_progress
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(100))
        {
            q.last_progress = Some(Instant::now());
            drop(q);
            self.ctx.request_repaint();
        }
    }

    fn invalidate(&self, q: &mut Queue) {
        self.epoch.fetch_add(1, Ordering::AcqRel);
        q.stop_sharing();
        self.wake.notify_one();
    }

    pub fn roster(&self, members: &[Member]) {
        self.update(|q| {
            // A leave and rejoin may already have restored the old snapshot.
            // Each membership event ends the previous approval.
            if q.view.automatic || q.active.is_some() || !q.pending.is_empty() {
                q.view.message =
                    "Players changed. Review the recipients before sending again.".into();
            }
            self.invalidate(q);
            q.members = members.to_vec();
        });
    }

    pub fn pause(&self, paused: bool) {
        self.update(|q| {
            if q.paused != paused {
                self.invalidate(q);
                q.paused = paused;
                // Remember a resume even if both notifications coalesce
                // before the transfer worker gets its next timeslice.
                q.drain_on_resume = !paused && q.members.len() > 1;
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
            q.stop_sharing();
            q.view.folder = folder;
            q.view.message.clear();
        });
    }

    pub fn automatic(&self, enabled: bool, recipients: &[Member]) -> Result<()> {
        let mut q = self.inner.lock().unwrap();
        if enabled {
            ensure!(
                self.power.current() && !q.paused && !q.closed && q.view.folder.is_some(),
                "Choose a recorder folder first."
            );
            ensure!(
                q.members == recipients && recipients.len() > 1,
                "Check the player list first."
            );
        } else if q.active.is_some_and(|approval| approval.automatic) {
            q.stop_sharing();
        } else if q.view.automatic {
            // Invalidate prior matches without canceling a manual send.
            q.generation += 1;
            q.watching = false;
        } else {
            return Ok(());
        }
        q.view.automatic = enabled;
        q.view.message.clear();
        Ok(())
    }

    pub fn capture(&self) -> Option<Capture> {
        let mut q = self.inner.lock().unwrap();
        let folder = q.view.folder.clone()?;
        if !self.power.current() || q.paused || q.closed || q.members.is_empty() {
            return None;
        }
        if q.watching {
            q.generation += 1;
            q.watching = false;
            q.view.message = "Two requests overlapped. Choose the correct file manually.".into();
            drop(q);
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

    pub fn after_save(&self, capture: Capture, sent: bool, confirmed: Option<PathBuf>) {
        let this = self.clone();
        let generation = capture.generation;
        if !sent || !self.power.current() || self.inner.lock().unwrap().generation != generation {
            self.update(|q| {
                if q.generation == generation {
                    q.watching = false;
                }
            });
            return;
        }
        let result = std::thread::Builder::new()
            .name("new-replay".into())
            .spawn(move || {
                let found = files::wait_for_replay(&capture, confirmed.as_deref(), || {
                    this.power.current() && this.inner.lock().unwrap().generation == generation
                });
                let mut path = None;
                this.update(|q| {
                    if !this.power.current() || q.generation != generation {
                        return;
                    }
                    q.watching = false;
                    path = found.as_ref().ok().map(|c| c.path.clone());
                    q.banner.notify(if found.is_ok() || confirmed.is_some() {
                        crate::banner::Notice::Saved
                    } else {
                        crate::banner::Notice::Requested
                    });
                    // A shortcut confirms only that input was sent. Even a single
                    // fresh file could have been written by an unrelated app.
                    match found {
                        // The player may have selected this recording while
                        // the folder watcher was still checking it.
                        Ok(clip) if q.contains(&clip) => {}
                        Ok(clip)
                            if confirmed.is_some()
                                && q.members.len() > 1
                                && capture.automatic
                                && q.view.automatic
                                && q.active.is_none() =>
                        {
                            q.start_send(clip, true);
                            this.wake.notify_one();
                        }
                        Ok(clip) => {
                            if let Err(e) = q.enqueue(clip) {
                                q.view.message = e.to_string();
                            }
                        }
                        Err(e) => q.view.message = e.to_string(),
                    }
                });
                if let Some(path) = path {
                    let _ = library::link(&path, true);
                }
            });
        if result.is_err() {
            self.update(|q| {
                if q.generation == generation {
                    q.watching = false;
                    q.view.message = "Couldn’t monitor this folder. Choose a clip manually.".into();
                }
            });
        }
    }

    pub fn add(&self, path: PathBuf) -> Result<()> {
        let clip = Clip::open(path)?;
        let path = clip.path.clone();
        self.add_clip(clip)?;
        let _ = library::link(&path, true);
        Ok(())
    }

    pub fn add_clip(&self, clip: Clip) -> Result<()> {
        ensure!(
            clip.size <= MAX_BYTES,
            "Trim this clip to 512 MiB or less first."
        );
        let mut q = self.inner.lock().unwrap();
        q.enqueue(clip)?;
        // A manual selection takes precedence over a still-unresolved match.
        // Otherwise Keep local (or a completed send) could empty the queue
        // just before the same recording was automatically sent.
        if q.watching {
            q.watching = false;
            q.generation += 1;
        }
        Ok(())
    }

    pub fn preview(&self, id: u64) -> Result<Clip> {
        Ok(self.inner.lock().unwrap().review(id)?.clone())
    }

    pub fn review_id(&self, clip: &Clip) -> Option<u64> {
        self.inner
            .lock()
            .unwrap()
            .pending
            .front()
            .filter(|c| c.identity == clip.identity)
            .map(|c| c.id)
    }

    // Saving is never approval. Match the pinned source even if a roster
    // change refreshed its button ID mid-edit. Oversize cuts stay local.
    pub fn use_edit(&self, source: &Clip, edited: &Clip) {
        self.update(|q| {
            if let Some(i) = q.pending.iter().position(|c| c.identity == source.identity) {
                q.pending.remove(i);
                if edited.size <= MAX_BYTES && !q.contains(edited) {
                    let mut replacement = edited.clone();
                    replacement.refresh_id();
                    q.pending.insert(i, replacement);
                }
            }
        });
    }

    pub fn skip(&self, id: u64) -> Result<()> {
        let mut q = self.inner.lock().unwrap();
        q.review(id)?;
        q.pending.pop_front();
        q.view.message = "Kept on this PC.".into();
        Ok(())
    }

    pub fn send(&self, recipients: &[Member], id: u64) -> Result<()> {
        let mut q = self.inner.lock().unwrap();
        ensure!(
            self.power.current() && !q.paused && !q.closed && q.active.is_none(),
            "Sharing isn’t available right now."
        );
        ensure!(
            q.members == recipients && recipients.len() > 1,
            "The player list changed. Review it again."
        );
        q.review(id)?;
        let clip = q.pending.pop_front().unwrap();
        q.start_send(clip, false);
        self.wake.notify_one();
        Ok(())
    }
}

impl Queue {
    fn sending(&self, id: u64) -> bool {
        self.active.is_some_and(|approval| approval.id == id)
    }

    fn stop_sharing(&mut self) {
        self.generation += 1;
        self.watching = false;
        self.view.automatic = false;
        self.view.progress = None;
        if self.active.take().is_some() {
            self.view.last_delivery =
                "Transfer canceled. Copies already delivered can’t be recalled.".into();
        }
        self.outgoing = None;
        // A click that began before a pause, settings change or rapid
        // leave/rejoin must not complete against the newly active roster.
        for clip in &mut self.pending {
            clip.refresh_id();
        }
        if let Some(upload) = self.upload.take() {
            upload.abort();
        }
    }

    fn start_send(&mut self, clip: Clip, automatic: bool) {
        self.active = Some(Approval {
            id: clip.id,
            identity: clip.identity,
            automatic,
        });
        self.view.last_delivery.clear();
        self.view.progress = None;
        self.last_progress = None;
        self.outgoing = Some(clip);
        self.view.message.clear();
    }

    fn review(&self, id: u64) -> Result<&Clip> {
        self.pending
            .front()
            .filter(|clip| clip.id == id)
            .ok_or_else(|| anyhow::anyhow!("The queue changed. Review the current clip first."))
    }

    fn contains(&self, clip: &Clip) -> bool {
        self.active.is_some_and(|a| a.identity == clip.identity)
            || self.pending.iter().any(|c| c.identity == clip.identity)
    }

    fn enqueue(&mut self, clip: Clip) -> Result<()> {
        ensure!(!self.closed, "This lobby has closed.");
        ensure!(
            !self.contains(&clip),
            "This clip is already queued or being sent."
        );
        ensure!(
            self.pending.len() + usize::from(self.active.is_some()) < QUEUE_LIMIT,
            "Review your queued clips, then choose the file manually."
        );
        self.pending.push_back(clip);
        self.view.message.clear();
        Ok(())
    }
}
