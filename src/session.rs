use crate::clips::Clips;
use crate::lobby::presence::{Exchange, Reports};
use crate::lobby::{Action, COOLDOWN, Event, Lobby, Welcome, nickname};
use crate::recorder::{Settings, Target};
use crate::shortcut::{Binding, Shortcut};
use anyhow::{Result, bail, ensure};
use eframe::egui;
use std::collections::VecDeque;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
    mpsc,
};
use std::thread;
use std::time::{Duration, Instant};

pub enum Update {
    Joined(Welcome),
    Room(Event),
    Message(String),
    Failed(String),
    Closed(String),
}

// A hidden tray window may go a whole game without drawing. Retain the latest
// snapshot of each type, in arrival order, without blocking the network or
// recorder threads on a repaint.
impl Update {
    fn replaces(&self, other: &Self) -> bool {
        use Update::*;
        matches!(
            (self, other),
            (Joined(_), Joined(_))
                | (Closed(_), Closed(_))
                | (Room(Event::Members(_)), Room(Event::Members(_)))
                | (Room(Event::Locked(_)), Room(Event::Locked(_)))
                | (
                    Room(Event::Save(_) | Event::Busy),
                    Room(Event::Save(_) | Event::Busy)
                )
                | (Message(_) | Failed(_), Message(_) | Failed(_))
        )
    }
}

#[derive(Clone)]
struct Feed {
    updates: Arc<Mutex<VecDeque<Update>>>,
    ctx: egui::Context,
}
impl Feed {
    fn post(&self, event: Update) {
        let mut updates = self.updates.lock().unwrap();
        let wake = updates.is_empty();
        updates.retain(|prev| !event.replaces(prev));
        updates.push_back(event);
        drop(updates);
        if wake {
            self.ctx.request_repaint();
        }
    }
}

// Pause invalidates work already queued or waiting on the recorder. Resuming
// cannot make an earlier request valid again, even if both clicks are fast.
#[derive(Default)]
struct State {
    closed: AtomicBool,
    capturing: AtomicBool,
    binding_generation: AtomicUsize,
    epoch: AtomicUsize,
}
impl State {
    fn live(&self) -> bool {
        !self.closed.load(Ordering::Acquire)
    }

    fn ticket(&self) -> Option<usize> {
        let epoch = self.epoch.load(Ordering::Acquire);
        (epoch.is_multiple_of(2) && self.live()).then_some(epoch)
    }

    fn set_armed(&self, enabled: bool) {
        // The UI owns pause/resume. The other threads only read the epoch.
        if self.epoch.load(Ordering::Acquire).is_multiple_of(2) != enabled {
            self.epoch.fetch_add(1, Ordering::AcqRel);
        }
    }
}

struct Command {
    action: Action,
    epoch: Option<usize>,
    sent: Instant,
}

impl Command {
    fn new(action: Action, state: &State) -> Self {
        Self {
            action,
            epoch: state.ticket(),
            sent: Instant::now(),
        }
    }

    fn valid(&self, state: &State) -> bool {
        state.live()
            && (!matches!(self.action, Action::Clip)
                || self.epoch.is_some()
                    && self.epoch == state.ticket()
                    && self.sent.elapsed() < Duration::from_millis(500))
    }
}

// A canceled lookup may still be unwinding inside the network library. Bound
// that work even when someone clicks Join and Cancel repeatedly while offline.
static OPENING: AtomicUsize = AtomicUsize::new(0);

struct Opening;
impl Opening {
    fn acquire() -> Result<Self> {
        let pending = OPENING.fetch_add(1, Ordering::AcqRel);
        // Release the slot on the error path as well as after a normal join.
        let opening = Self;
        ensure!(
            pending < 2,
            "Previous connection attempts are finishing. Try again shortly."
        );
        Ok(opening)
    }
}
impl Drop for Opening {
    fn drop(&mut self) {
        OPENING.fetch_sub(1, Ordering::AcqRel);
    }
}

// A settings change only replaces the local hotkey and output route. The
// lobby, peer identities, cooldown, pause state and incoming transfers stay live.
struct Route {
    group: Shortcut,
    target: Target,
    binding: Option<Binding>,
}

fn bind(
    group: Shortcut,
    generation: usize,
    state: Arc<State>,
    tx: mpsc::SyncSender<Command>,
) -> Result<Option<Binding>> {
    if cfg!(test) {
        return Ok(None);
    }
    Binding::start(group, move || {
        let command = Command::new(Action::Clip, &state);
        if command.epoch.is_some()
            && !state.capturing.load(Ordering::Acquire)
            && state.binding_generation.load(Ordering::Acquire) == generation
        {
            let _ = tx.try_send(command);
        }
    })
    .map(Some)
}

pub struct Session {
    pub clips: Clips,
    pub reports: Reports,
    route: Arc<Mutex<Route>>,
    tx: mpsc::SyncSender<Command>,
    updates: Arc<Mutex<VecDeque<Update>>>,
    state: Arc<State>,
}

impl Session {
    pub fn start(ctx: &egui::Context, settings: Settings, invite: Option<String>) -> Result<Self> {
        nickname(&settings.player)?;
        let (group, target) = settings.route()?;
        let opening = Opening::acquire()?;
        let (tx, commands) = mpsc::sync_channel(8);
        let feed = Feed {
            updates: Arc::default(),
            ctx: ctx.clone(),
        };
        let state = Arc::new(State::default());
        let clips = Clips::new(ctx);
        let reports = Reports::default();
        let route = Arc::new(Mutex::new(Route {
            group,
            target,
            binding: None,
        }));
        let this = Self {
            route: route.clone(),
            clips: clips.clone(),
            reports: reports.clone(),
            tx: tx.clone(),
            updates: feed.updates.clone(),
            state: state.clone(),
        };
        thread::Builder::new().name("lobby".into()).spawn(move || {
            let run = || -> Result<()> {
                if !state.live() {
                    return Ok(());
                }
                #[cfg(not(test))]
                settings.save()?;
                let (lobby, welcome) =
                    Lobby::open(&settings.player, invite.as_deref(), || state.live())?;
                drop(opening);
                if !state.live() {
                    return Ok(());
                }
                let lobby = Arc::new(lobby);
                if let Some(folder) = settings.clip_folder.clone()
                    && clips.set_folder(Some(folder)).is_err()
                {
                    feed.post(Update::Failed(
                        "Recorder folder unavailable. Choose a folder in Clips.".into(),
                    ));
                }
                clips.start(Arc::downgrade(&lobby))?;
                clips.roster(&welcome.members);
                let binding = bind(group, 0, state.clone(), tx)?;
                route.lock().unwrap().binding = binding;
                let dispatch = Dispatch {
                    state: state.clone(),
                    recorder: start_output(
                        Arc::downgrade(&route),
                        state.clone(),
                        feed.clone(),
                        clips.clone(),
                    )?,
                    feed: feed.clone(),
                };

                // A slow guest request can wait up to two seconds for a reply.
                // Keep receiving the host's ordered save notices in the meantime.
                let weak = Arc::downgrade(&lobby);
                let out = dispatch.clone();
                thread::Builder::new()
                    .name("lobby-controls".into())
                    .spawn(move || {
                        let mut last: Option<Instant> = None;
                        for cmd in commands {
                            let Some(room) = weak.upgrade() else { break };
                            if !cmd.valid(&out.state) {
                                continue;
                            }
                            if matches!(cmd.action, Action::Clip) {
                                if last.is_some_and(|then| {
                                    cmd.sent.saturating_duration_since(then) < COOLDOWN
                                }) {
                                    out.event(Event::Busy);
                                    continue;
                                }
                                last = Some(cmd.sent);
                            }
                            match room.action(cmd.action) {
                                Ok(Some(event)) => out.event(event),
                                Ok(None) => {}
                                Err(e) => out.feed.post(Update::Failed(e.to_string())),
                            }
                        }
                    })?;
                let mut exchange = Exchange::default();
                let mut roster = welcome.members.clone();
                let mut changed = true;
                feed.post(Update::Joined(welcome));
                while state.live() {
                    if exchange.poll(&reports, &lobby, &roster, changed) {
                        feed.ctx.request_repaint();
                    }
                    changed = false;
                    if let Some(event) = lobby.next_event(|| state.live())? {
                        if let Event::Members(members) = &event {
                            roster.clone_from(members);
                            changed = true;
                            clips.roster(members);
                        }
                        dispatch.event(event);
                    }
                }
                Ok(())
            };
            let result = run();
            clips.close();
            state.closed.store(true, Ordering::Release);
            if let Err(e) = result {
                feed.post(Update::Closed(e.to_string()));
            }
        })?;
        Ok(this)
    }

    pub fn next_update(&self) -> Option<Update> {
        self.updates.lock().unwrap().pop_front()
    }

    pub fn command(&self, action: Action) -> Result<()> {
        let cmd = Command::new(action, &self.state);
        ensure!(
            cmd.valid(&self.state),
            "Clipping is paused or the lobby has closed."
        );
        if self.tx.try_send(cmd).is_err() {
            bail!("The lobby is busy. Try again.");
        }
        Ok(())
    }

    pub fn armed(&self) -> bool {
        self.state.ticket().is_some()
    }
    #[cfg(test)]
    pub(crate) fn uses_profile(&self, settings: &Settings) -> bool {
        let route = self.route.lock().unwrap();
        settings
            .route()
            .is_ok_and(|(group, target)| route.group == group && route.target == target)
    }

    pub fn capture_shortcut(&self, editing: bool) {
        self.state.capturing.store(editing, Ordering::Release);
    }

    pub fn save_changes(
        &self,
        previous: &Settings,
        profile: Settings,
    ) -> impl FnOnce() -> Result<()> + use<> {
        let route = self.route.clone();
        let state = self.state.clone();
        let tx = self.tx.clone();
        let clips = self.clips.clone();
        let folder_changed =
            previous.clip_folder != profile.clip_folder || previous.recorder != profile.recorder;
        let turn_off = previous.prefer_auto && !profile.prefer_auto;
        move || {
            let (group, target) = profile.route()?;
            if folder_changed && let Some(path) = &profile.clip_folder {
                crate::clips::check_folder(path)?;
            }
            // Reserve the new combination before committing anything. A failed
            // registration or disk write leaves the previous binding intact.
            let changed = route.lock().unwrap().group != group;
            let generation = state
                .binding_generation
                .load(Ordering::Acquire)
                .wrapping_add(1);
            let next = if changed {
                bind(group, generation, state.clone(), tx)?
            } else {
                None
            };
            profile.save()?;
            let mut active = route.lock().unwrap();
            if changed {
                state
                    .binding_generation
                    .store(generation, Ordering::Release);
            }
            if active.target != target || changed {
                state.epoch.fetch_add(2, Ordering::AcqRel);
            }
            active.target = target;
            if folder_changed {
                clips.replace_folder(profile.clip_folder);
            } else if turn_off {
                clips.automatic(false, &[])?;
            }
            if changed {
                active.group = group;
                let old = std::mem::replace(&mut active.binding, next);
                drop(active);
                drop(old);
            }
            Ok(())
        }
    }
    pub fn set_armed(&self, enabled: bool) {
        self.state.set_armed(enabled);
        self.clips.pause(!enabled);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.state.closed.store(true, Ordering::Release);
        self.clips.close();
    }
}

#[derive(Clone)]
struct Dispatch {
    state: Arc<State>,
    recorder: Output,
    feed: Feed,
}
impl Dispatch {
    fn event(&self, event: Event) {
        if !self.state.live() {
            return;
        }
        if let Event::Save(_) = event {
            let Some(epoch) = self.state.ticket() else {
                return;
            };
            self.feed.post(Update::Room(event));
            if self.recorder.busy.swap(true, Ordering::AcqRel)
                || self.recorder.tx.try_send(epoch).is_err()
            {
                self.feed
                    .post(Update::Failed("Recorder is busy. Request skipped.".into()));
            }
            return;
        }
        self.feed.post(Update::Room(event));
    }
}

// The first job may arrive before the worker gets its first timeslice.
// Reserve exactly one in-flight save, including time spent waiting on OBS.
#[derive(Clone)]
struct Output {
    tx: mpsc::SyncSender<usize>,
    busy: Arc<AtomicBool>,
}

fn start_output(
    route: std::sync::Weak<Mutex<Route>>,
    state: Arc<State>,
    feed: Feed,
    clips: Clips,
) -> Result<Output> {
    let (tx, jobs) = mpsc::sync_channel(1);
    let output = Output {
        tx,
        busy: Arc::default(),
    };
    let busy = output.busy.clone();
    thread::Builder::new()
        .name("local-recorder".into())
        .spawn(move || {
            for epoch in jobs {
                let active = || state.ticket() == Some(epoch);
                let Some(route) = route.upgrade() else {
                    break;
                };
                let target = route.lock().unwrap().target.clone();
                if active() {
                    let capture = clips.capture();
                    let result = target.trigger_while(active);
                    if let Some(capture) = capture {
                        clips.after_save(capture, active() && result.is_ok());
                    }
                    if active() {
                        feed.post(match result {
                            Ok(text) => Update::Message(text),
                            Err(e) => Update::Failed(format!("{e:#}")),
                        });
                    }
                }
                busy.store(false, Ordering::Release);
            }
        })?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_or_pausing_invalidates_queued_work() {
        let state = State::default();
        let pending = Command::new(Action::Clip, &state);
        assert!(pending.valid(&state));
        state.set_armed(false);
        assert!(!pending.valid(&state));
        assert!(Command::new(Action::Lock(true), &state).valid(&state));
        state.set_armed(true);
        assert!(!pending.valid(&state));
        let mut stale = Command::new(Action::Clip, &state);
        stale.sent -= Duration::from_secs(2);
        assert!(!stale.valid(&state));
        let fresh = Command::new(Action::Clip, &state);
        assert!(fresh.valid(&state));
        state.closed.store(true, Ordering::Release);
        assert!(!fresh.valid(&state));
        assert!(!Command::new(Action::Lock(false), &state).valid(&state));
    }
    #[test]
    fn hidden_window_keeps_only_the_latest_state() {
        let feed = Feed {
            updates: Arc::default(),
            ctx: egui::Context::default(),
        };
        for i in 0..10_000 {
            feed.post(Update::Room(Event::Members(vec![])));
            feed.post(Update::Room(Event::Locked(i % 2 == 0)));
            feed.post(Update::Room(Event::Save(1)));
            feed.post(Update::Message(i.to_string()));
        }
        let mut pending = feed.updates.lock().unwrap();
        assert_eq!(pending.len(), 4);
        assert!(matches!(
            pending.pop_front(),
            Some(Update::Room(Event::Members(_)))
        ));
        assert!(matches!(
            pending.pop_front(),
            Some(Update::Room(Event::Locked(false)))
        ));
        assert!(matches!(
            pending.pop_front(),
            Some(Update::Room(Event::Save(1)))
        ));
        assert!(matches!(pending.pop_front(), Some(Update::Message(s)) if s == "9999"));
    }
}
