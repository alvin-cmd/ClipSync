use super::*;
use std::thread;

type Scan = Result<[Status; 6]>;

pub struct Startup {
    config: thread::JoinHandle<(Settings, art::Timeline)>,
    scan: mpsc::Receiver<Scan>,
}

impl Startup {
    pub fn begin() -> Self {
        let config = thread::spawn(|| {
            let settings = Settings::load();
            let film = if settings.recorder.is_none() {
                art::Timeline::preload()
            } else {
                art::Timeline::default()
            };
            (settings, film)
        });
        let (send, scan) = mpsc::channel();
        thread::spawn(move || {
            let _ = send.send(recorder::try_detect());
        });
        Self { config, scan }
    }

    pub(super) fn finish(self, ctx: &Context) -> (Settings, [Status; 6], Discovery, art::Timeline) {
        let (config, film) = self.config.join().unwrap_or_default();
        let mut discovery = Discovery::default();
        let found = match self.scan.try_recv() {
            Ok(Ok(value)) => value,
            Ok(Err(_)) | Err(mpsc::TryRecvError::Disconnected) => {
                discovery.failed = true;
                [Status::Missing; 6]
            }
            Err(mpsc::TryRecvError::Empty) => {
                discovery.pending = Some(background(ctx, move || {
                    self.scan
                        .recv()
                        .map_err(|_| anyhow::anyhow!("Scan stopped."))?
                }));
                [Status::Missing; 6]
            }
        };
        (config, found, discovery, film)
    }
}

pub(super) fn background<T: Send + 'static>(
    ctx: &Context,
    task: impl FnOnce() -> T + Send + 'static,
) -> mpsc::Receiver<T> {
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    let _ = thread::Builder::new()
        .name("ui-task".into())
        .spawn(move || {
            let result = task();
            if tx.send(result).is_ok() {
                ctx.request_repaint();
            }
        });
    rx
}

#[derive(Default)]
pub(super) struct Discovery {
    pending: Option<mpsc::Receiver<Scan>>,
    next: Option<Instant>,
    manual: bool,
    completed: Option<Instant>,
    pub(super) failed: bool,
}

impl Discovery {
    pub(super) fn refresh(&mut self, ctx: &Context, manual: bool) {
        self.manual |= manual;
        if self.pending.is_none() && !cfg!(test) {
            self.pending = Some(background(ctx, recorder::try_detect));
        }
    }

    pub(super) fn recent(&self, ctx: &Context) -> bool {
        if let Some(wait) = self
            .completed
            .and_then(|t| t.checked_duration_since(Instant::now()))
        {
            ctx.request_repaint_after(wait);
            true
        } else {
            false
        }
    }

    fn poll(&mut self, ctx: &Context, active: bool) -> Option<[Status; 6]> {
        // Only refresh while a visible, focused screen actually shows detection.
        // Never stack scans, even when Scan again is pressed repeatedly.
        if let Some(rx) = &self.pending {
            let scan = match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(mpsc::TryRecvError::Disconnected) | Ok(Err(_)) => None,
                Ok(Ok(data)) => Some(data),
            };
            self.pending = None;
            self.failed = scan.is_none();
            self.completed =
                (self.manual && !self.failed).then(|| Instant::now() + Duration::from_secs(2));
            self.manual = false;
            self.next = None;
            self.schedule(ctx, active);
            return scan;
        }
        self.schedule(ctx, active);
        None
    }

    fn schedule(&mut self, ctx: &Context, active: bool) {
        if !active || cfg!(test) {
            return;
        }
        let now = Instant::now();
        let next = *self
            .next
            .get_or_insert(now + Duration::from_secs(if self.failed { 15 } else { 6 }));
        if next <= now {
            self.refresh(ctx, false);
        } else {
            ctx.request_repaint_after(next - now);
        }
    }
}

impl ClipSync {
    // A custom hotkey has no associated process or readiness probe. Keep
    // discovery available in the picker and for a live non-custom route.
    fn needs_detection(&self) -> bool {
        self.page == Page::Choose
            || self.settings.recorder != Some(Recorder::Other)
            || (self.session.is_some() && self.active_profile().recorder != Some(Recorder::Other))
    }

    pub(super) fn save_settings(&mut self, ctx: &Context) {
        let profile = self.settings.clone();
        self.saving = Some(
            if let (Some(s), Some(edit)) = (&self.session, &self.previous) {
                background(
                    ctx,
                    s.save_changes(&edit.original, profile, self.preferences.stop_auto),
                )
            } else {
                let changed = self
                    .previous
                    .as_ref()
                    .is_none_or(|edit| edit.original.clip_folder != profile.clip_folder);
                background(ctx, move || {
                    if changed && let Some(path) = &profile.clip_folder {
                        crate::clips::check_folder(path)?;
                    }
                    profile.save()
                })
            },
        );
    }

    pub(super) fn background(&mut self, ctx: &Context) {
        let active = matches!(
            self.page,
            Page::Choose | Page::Setup | Page::Preferences | Page::Home | Page::Room
        ) && ctx.input(|i| i.focused && i.viewport().minimized != Some(true));
        // Keep reporting status while the game has focus or ClipSync is in the tray.
        let active = active || self.session.is_some();
        let scan = active && self.needs_detection();
        if let Some(found) = self.discovery.poll(ctx, scan) {
            self.detected = found;
            if self.page == Page::Choose
                && self.previous.is_none()
                && self.settings.recorder.is_none()
                && let Some(one) = recorder::single(&found)
            {
                self.settings.select(one);
            }
        }
        let live = self.session.is_some();
        let cfg = if live {
            self.active_profile()
        } else {
            &self.settings
        };
        let obs = self.detected[Recorder::Obs as usize] == Status::Running
            && (cfg.recorder == Some(Recorder::Obs) || (!live && self.page == Page::Choose));
        if !obs || self.discovery.failed || (!live && self.editing_obs) || cfg.obs_port == 0 {
            self.replay = None;
        } else if active && !cfg!(test) && self.replay.is_none() {
            self.replay = Some(recorder::ReplayMonitor::start(
                ctx,
                cfg.obs_port,
                cfg.password.clone(),
            ));
        }
        if let (Some(session), Some(app)) = (&self.session, self.active_profile().recorder) {
            session.reports.set(self.report(app, session.armed()));
        }
        if let Some(rx) = &self.saving {
            let result = match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    Err(anyhow::anyhow!("Saving stopped. Try again."))
                }
                Ok(result) => result,
            };
            self.saving = None;
            match result {
                Ok(()) if self.previous.is_some() => self.finish_settings(true),
                Ok(()) => {
                    self.first_run = false;
                    self.go(Page::Home);
                }
                Err(e) => self.error(e),
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_custom_key_needs_no_periodic_process_enumeration() {
        let ctx = Context::default();
        let mut settings = Settings::default();
        settings.select(Recorder::Other);
        settings.key = "F8".into();
        let mut app = ClipSync::init(&ctx, settings, [Status::Missing; 6]);
        for page in [Page::Room, Page::Clips, Page::Home] {
            app.page = page;
            assert!(!app.needs_detection());
        }
        app.page = Page::Choose;
        assert!(app.needs_detection());
        app.page = Page::Room;
        app.settings.select(Recorder::Obs);
        assert!(app.needs_detection());
    }
    #[test]
    fn failed_refresh_keeps_the_last_snapshot_and_user_choice() {
        let ctx = Context::default();
        let mut settings = Settings::default();
        settings.select(Recorder::Medal);
        let mut found = [Status::Missing; 6];
        found[0] = Status::Running;
        let mut app = ClipSync::init(&ctx, settings, found);
        for success in [false, true] {
            let (send, recv) = mpsc::channel();
            app.discovery.pending = Some(recv);
            for _ in 0..150 {
                app.discovery.refresh(&ctx, true);
            }
            let mut next = found;
            next.swap(0, 1);
            let result = if success {
                Ok(next)
            } else {
                Err(anyhow::anyhow!("Snapshot unavailable"))
            };
            send.send(result).unwrap();
            app.background(&ctx);
            assert_eq!(app.detected, if success { next } else { found });
            assert_eq!(app.discovery.failed, !success);
            assert_eq!(app.settings.recorder, Some(Recorder::Medal));
        }
    }
}
