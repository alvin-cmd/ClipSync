use crate::clips::Clips;
use crate::lobby::presence::{Exchange, Reports};
use crate::lobby::{Action, Event, Lobby, Welcome, nickname};
use crate::recorder::{Settings, Target, TriggerOutcome};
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
    power: crate::window::PowerEpoch,
    closed: AtomicBool,
    capturing: AtomicBool,
    binding_generation: AtomicUsize,
    epoch: AtomicUsize,
    since: Mutex<Option<Instant>>,
}
impl State {
    fn live(&self) -> bool {
        !self.closed.load(Ordering::Acquire) && self.power.current()
    }

    fn ticket(&self) -> Option<usize> {
        let epoch = self.epoch.load(Ordering::Acquire);
        (epoch.is_multiple_of(2) && self.live()).then_some(epoch)
    }

    fn set_armed(&self, enabled: bool) {
        // Route changes increment by two, preserving the pause bit.
        if self.epoch.load(Ordering::Acquire).is_multiple_of(2) != enabled {
            let mut since = self.since.lock().unwrap();
            *since = Some(Instant::now());
            self.epoch.fetch_add(1, Ordering::AcqRel);
        }
    }

    fn eligible_ticket(&self, received: Instant) -> Option<usize> {
        let since = self.since.lock().unwrap();
        if since.is_some_and(|t| received <= t) {
            return None;
        }
        self.ticket()
    }

    fn changed_route(&self) {
        let mut since = self.since.lock().unwrap();
        *since = Some(Instant::now());
        self.epoch.fetch_add(2, Ordering::AcqRel);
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

#[cfg(test)]
pub(crate) static TEST_LOBBIES: Mutex<()> = Mutex::new(());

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

type Trigger = fn(&Target, &dyn Fn() -> bool) -> Result<TriggerOutcome>;

impl Session {
    pub fn start(ctx: &egui::Context, settings: Settings, invite: Option<String>) -> Result<Self> {
        Self::start_with(ctx, settings, invite, |target, active| {
            target.trigger_while(active)
        })
    }

    fn start_with(
        ctx: &egui::Context,
        settings: Settings,
        invite: Option<String>,
        trigger: Trigger,
    ) -> Result<Self> {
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
        clips.set_banner(settings.banner);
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
                // A failed binding must not publish a lobby or briefly appear in one.
                let binding = bind(group, 1, state.clone(), tx)?;
                {
                    let mut active = route.lock().unwrap();
                    if !state.live() {
                        return Ok(());
                    }
                    active.binding = binding;
                }
                let settings_error = settings.save_while(|| state.live()).err();
                if !state.live() {
                    return Ok(());
                }
                let (lobby, welcome) =
                    Lobby::open(&settings.player, invite.as_deref(), || state.live())?;
                drop(opening);
                if !state.live() {
                    return Ok(());
                }
                let lobby = Arc::new(lobby);
                let missing_folder = settings.clip_folder.is_some()
                    && clips.set_folder(settings.clip_folder.clone()).is_err();
                clips.start(Arc::downgrade(&lobby))?;
                clips.roster(&welcome.members);
                let dispatch = Dispatch {
                    state: state.clone(),
                    recorder: start_output(
                        Arc::downgrade(&route),
                        Arc::downgrade(&lobby),
                        state.clone(),
                        feed.clone(),
                        clips.clone(),
                        trigger,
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
                        for cmd in commands {
                            let Some(room) = weak.upgrade() else { break };
                            if !cmd.valid(&out.state) || !room.is_live() {
                                continue;
                            }
                            // Only the host knows when a request was accepted. A
                            // refusal or timeout must not restart the cooldown.
                            match room.action(cmd.action) {
                                Ok(Some(event)) => out.event(event, cmd.epoch),
                                Ok(None) => {}
                                Err(e) => out.feed.post(Update::Failed(e.to_string())),
                            }
                        }
                    })?;
                let mut exchange = Exchange::default();
                let mut roster = welcome.members.clone();
                let mut changed = true;
                state.binding_generation.store(1, Ordering::Release);
                feed.post(Update::Joined(welcome));
                if missing_folder {
                    feed.post(Update::Failed(
                        "Recorder folder unavailable. Choose a folder in Clips.".into(),
                    ));
                } else if let Some(e) = settings_error {
                    feed.post(Update::Failed(e.to_string()));
                }
                while state.live() {
                    if exchange.poll(&reports, &lobby, &roster, changed) {
                        feed.ctx.request_repaint();
                    }
                    changed = false;
                    // Keep the exact ticket authorized for this notification.
                    // Pause or a settings commit can race the network call.
                    let ticket = std::cell::Cell::new(None);
                    if let Some(event) = lobby
                        .next_event_since(
                            || state.live(),
                            |at| {
                                ticket.set(state.eligible_ticket(at));
                                ticket.get().is_some()
                            },
                        )
                        .inspect_err(|_| lobby.disconnect_guest())?
                    {
                        if let Event::Members(members) = &event {
                            roster.clone_from(members);
                            changed = true;
                            clips.roster(members);
                        }
                        dispatch.event(event, ticket.get());
                    }
                }
                // A controls worker may still be waiting on a reply.
                lobby.disconnect_guest();
                Ok(())
            };
            let result = run();
            state.closed.store(true, Ordering::Release);
            clips.close();
            release_binding(&route);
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
        stop_auto: bool,
    ) -> impl FnOnce() -> Result<()> + use<> {
        let route = self.route.clone();
        let state = self.state.clone();
        let tx = self.tx.clone();
        let clips = self.clips.clone();
        let folder_changed =
            previous.clip_folder != profile.clip_folder || previous.recorder != profile.recorder;
        let turn_off = (stop_auto || previous.prefer_auto) && !profile.prefer_auto;
        move || {
            ensure!(state.live(), "The lobby has closed.");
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
            ensure!(state.live(), "The lobby has closed.");
            profile.save_while(|| state.live())?;
            let mut active = route.lock().unwrap();
            // The profile is already durable. Never reactivate an old hotkey
            // or restart sharing if the room closed during the write.
            if !state.live() {
                return Ok(());
            }
            if changed {
                state
                    .binding_generation
                    .store(generation, Ordering::Release);
            }
            if active.target != target || changed {
                state.changed_route();
            }
            clips.set_banner(profile.banner);
            if folder_changed {
                clips.replace_folder(profile.clip_folder);
            } else if active.target != target || turn_off {
                clips.automatic(false, &[])?;
            }
            active.target = target;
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

fn release_binding(route: &Mutex<Route>) {
    let binding = route.lock().unwrap().binding.take();
    drop(binding);
}

impl Drop for Session {
    fn drop(&mut self) {
        self.state.closed.store(true, Ordering::Release);
        self.clips.close();
        release_binding(&self.route);
    }
}

#[derive(Clone)]
struct Dispatch {
    state: Arc<State>,
    recorder: Output,
    feed: Feed,
}
impl Dispatch {
    fn event(&self, event: Event, ticket: Option<usize>) {
        if !self.state.live() {
            return;
        }
        if let Event::Save(_) = event {
            let Some(epoch) = ticket.filter(|&t| self.state.ticket() == Some(t)) else {
                return;
            };
            self.feed.post(Update::Room(event));
            if self.recorder.busy.swap(true, Ordering::AcqRel) {
                self.feed
                    .post(Update::Failed("Recorder is busy. Request skipped.".into()));
            } else if self.recorder.tx.try_send((epoch, Instant::now())).is_err() {
                self.recorder.busy.store(false, Ordering::Release);
                self.feed
                    .post(Update::Failed("Recorder stopped. Rejoin the lobby.".into()));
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
    tx: mpsc::SyncSender<(usize, Instant)>,
    busy: Arc<AtomicBool>,
}

fn start_output(
    route: std::sync::Weak<Mutex<Route>>,
    lobby: std::sync::Weak<Lobby>,
    state: Arc<State>,
    feed: Feed,
    clips: Clips,
    trigger: Trigger,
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
            for (epoch, queued) in jobs {
                let active = || {
                    state.ticket() == Some(epoch)
                        && lobby.upgrade().is_some_and(|room| room.is_live())
                };
                let Some(route) = route.upgrade() else {
                    break;
                };
                let target = route.lock().unwrap().target.clone();
                if active() && queued.elapsed() < Duration::from_secs(2) {
                    let capture = clips.capture();
                    let result = trigger(&target, &active);
                    if let Some(capture) = capture {
                        let confirmed = result.as_ref().ok().and_then(|r| r.confirmed.clone());
                        clips.after_save(capture, active() && result.is_ok(), confirmed);
                    } else if active()
                        && let Ok(outcome) = &result
                    {
                        clips.notice(if outcome.confirmed.is_some() {
                            crate::banner::Notice::Saved
                        } else {
                            crate::banner::Notice::Requested
                        });
                    }
                    if active() {
                        if result.is_err() {
                            clips.notice(crate::banner::Notice::Failed);
                        }
                        feed.post(match result {
                            Ok(outcome) => Update::Message(outcome.message),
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

    #[track_caller]
    fn wait_until(mut ok: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !ok() {
            assert!(Instant::now() < deadline, "session update timed out");
            thread::sleep(Duration::from_millis(5));
        }
    }

    // Independent nodes and output workers use real QUIC and WebSocket
    // clients. Only the discovery store, OBS servers and files are fixtures.
    #[test]
    fn eight_sessions_save_once_with_pause_manual_review_and_guest_forwarding() -> Result<()> {
        use crate::recorder::{Recorder, simulated_obs, simulated_trigger};

        static CALLS: Mutex<Vec<(u16, Instant)>> = Mutex::new(Vec::new());
        fn record(target: &Target, active: &dyn Fn() -> bool) -> Result<TriggerOutcome> {
            let Target::Obs(port, _) = target else {
                unreachable!()
            };
            CALLS.lock().unwrap().push((*port, Instant::now()));
            simulated_trigger(target, active)
        }

        let _guard = TEST_LOBBIES.lock().unwrap();
        let mut clients = Vec::new();
        let mut servers = Vec::new();
        let mut profiles = Vec::new();
        let mut directories = Vec::new();
        let mut invite = None;
        let mut rosters = Vec::new();
        for i in 0..8 {
            let dir = tempfile::tempdir()?;
            let mut profile = Settings {
                player: format!("Player{i}"),
                ..Settings::default()
            };
            profile.select(Recorder::Obs);
            profile.clip_folder = Some(dir.path().to_owned());
            if i < 7 {
                let (port, server) = simulated_obs(dir.path().join("round.mp4"));
                profile.obs_port = port;
                servers.push(server);
            }
            let session = Session::start_with(
                &egui::Context::default(),
                profile.clone(),
                invite.clone(),
                record,
            )?;
            let mut members = vec![];
            wait_until(|| match session.next_update() {
                Some(Update::Joined(room)) => {
                    if invite.is_none() {
                        invite = Some(room.invite);
                    }
                    members = room.members;
                    true
                }
                Some(Update::Closed(reason)) => panic!("{reason}"),
                _ => false,
            });
            rosters.push(members);
            directories.push(dir);
            profiles.push(profile);
            clients.push(session);
        }
        wait_until(|| {
            for (client, roster) in clients.iter().zip(&mut rosters) {
                while let Some(event) = client.next_update() {
                    match event {
                        Update::Room(Event::Members(members)) => *roster = members,
                        Update::Closed(reason) => panic!("{reason}"),
                        _ => {}
                    }
                }
            }
            rosters.iter().all(|r| r.len() == 8 && *r == rosters[0])
        });
        clients[7].set_armed(false);
        assert!(clients[7].command(Action::Clip).is_err());
        clients[1].clips.automatic(true, &rosters[1])?;
        let started = Instant::now();
        thread::scope(|scope| {
            for client in &clients[..5] {
                scope.spawn(move || client.command(Action::Clip).unwrap());
            }
        });
        wait_until(|| CALLS.lock().unwrap().len() >= 7);
        for worker in servers {
            worker.join().unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(8);
        wait_until(|| {
            if Instant::now() > deadline {
                for (i, s) in clients.iter().enumerate() {
                    let v = s.clips.view();
                    eprintln!(
                        "client {i}: auto={}, queued={}, received={}, sending={}, message={}",
                        v.automatic, v.queued, v.received, v.sending, v.message
                    );
                }
                panic!("clip review or delivery timed out");
            }
            clients.iter().enumerate().all(|(i, s)| {
                let view = s.clips.view();
                view.queued == usize::from(i != 1 && i != 7)
                    && view.received == usize::from(i != 1 && i != 7)
                    && !view.sending
            })
        });
        let calls = CALLS.lock().unwrap();
        assert_eq!(calls.len(), 7);
        for profile in &profiles[..7] {
            assert_eq!(
                calls.iter().filter(|(p, _)| *p == profile.obs_port).count(),
                1
            );
        }
        let timing: Vec<_> = calls
            .iter()
            .map(|(_, t)| t.duration_since(started))
            .collect();
        eprintln!("loopback request to simulated recorder dispatch: {timing:?}");
        assert!(!directories[7].path().join("round.mp4").exists());
        assert_eq!(clients[1].clips.view().queued, 0);
        assert!(clients[1].clips.view().last_delivery.contains("6 of 7"));
        drop(clients.pop());
        wait_until(|| !clients[1].clips.view().automatic);
        drop(clients.remove(0));
        for remaining in clients {
            wait_until(|| matches!(remaining.next_update(), Some(Update::Closed(_))));
            assert!(!remaining.armed());
            assert!(remaining.command(Action::Clip).is_err());
        }
        Ok(())
    }

    #[test]
    fn closing_or_pausing_invalidates_queued_work() {
        let state = State::default();
        let pending = Command::new(Action::Clip, &state);
        assert!(pending.valid(&state));
        state.set_armed(false);
        let paused = Instant::now();
        assert!(!pending.valid(&state));
        assert!(Command::new(Action::Lock(true), &state).valid(&state));
        state.set_armed(true);
        assert!(state.eligible_ticket(paused).is_none());
        let resumed = state.since.lock().unwrap().unwrap();
        assert!(state.eligible_ticket(resumed).is_none());
        assert!(
            state
                .eligible_ticket(resumed + Duration::from_micros(1))
                .is_some()
        );
        state.changed_route();
        assert!(state.eligible_ticket(pending.sent).is_none());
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
    fn dispatch_cannot_reauthorize_a_save_from_a_previous_route() {
        let (tx, rx) = mpsc::sync_channel(1);
        let dispatch = Dispatch {
            state: Arc::default(),
            feed: Feed {
                updates: Arc::default(),
                ctx: egui::Context::default(),
            },
            recorder: Output {
                tx,
                busy: Arc::default(),
            },
        };
        let state = &dispatch.state;
        let before = state.eligible_ticket(Instant::now());
        state.changed_route();
        dispatch.event(Event::Save(1), before);
        let queued = Command::new(Action::Clip, state);
        state.set_armed(false);
        state.set_armed(true);
        dispatch.event(Event::Save(1), queued.epoch);
        dispatch.event(Event::Save(1), None);
        assert!(dispatch.feed.updates.lock().unwrap().is_empty());
        assert!(rx.try_recv().is_err());
        dispatch.event(Event::Save(1), state.ticket());
        assert_eq!(Some(rx.try_recv().unwrap().0), state.ticket());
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
