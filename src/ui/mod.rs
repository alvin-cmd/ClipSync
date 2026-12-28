mod art;
mod background;
mod code;
mod fonts;
mod library;
mod picker;
mod preferences;
mod privacy;
mod room;
mod setup;
mod sharing;
mod status;
mod style;
#[cfg(test)]
mod tests;
mod viewer;

use crate::lobby::presence::{Activity, Report};
use crate::lobby::{Action, Event, Welcome};
use crate::recorder::{self, APPS, Recorder, Settings, Status};
use crate::session::{Session, Update};
use crate::tray::Tray;
use crate::window;
use anyhow::{Result, ensure};
use art::{Glyph, icon, logo};
use background::Discovery;
pub use background::Startup;
use eframe::egui::{self, Color32, Context, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use shortroom::HOST_SLOT;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use style::*;

pub const WINDOW: [f32; 2] = [1024., 636.];

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Page {
    Choose,
    Setup,
    Preferences,
    Home,
    Connecting,
    Room,
    Clips,
    Library,
    Viewer,
}

pub struct ClipSync {
    power: window::PowerEpoch,
    film: art::Timeline,
    transition: Option<Instant>,
    tray: Option<Tray>,
    settings: Settings,
    previous: Option<preferences::Edit>,
    first_run: bool,
    preferences: preferences::Form,
    ask_auto: bool,
    copied: Option<Instant>,
    pending: Option<Instant>,
    saved: Option<Instant>,
    detected: [Status; 6],
    page: Page,
    invite: code::Invite,
    port: String,
    session: Option<Session>,
    room: Option<Welcome>,
    sharing: sharing::Panel,
    library: library::Browser,
    viewer: Option<viewer::Viewer>,
    alerts_open: bool,
    locked: bool,
    message: Option<(String, bool)>,
    countdown: Option<Instant>,
    testing: Option<(Arc<()>, mpsc::Receiver<Result<String>>)>,
    discovery: Discovery,
    replay: Option<recorder::ReplayMonitor>,
    editing_obs: bool,
    saving: Option<mpsc::Receiver<Result<()>>>,
    removing: Option<u8>,
    roster: room::Roster,
    feedback: Option<Instant>,
    consent: Option<Option<String>>,
    policy_open: bool,
    policy_conduct: bool,
    policy_paused: bool,
    policy_error: bool,
    #[cfg(test)]
    consent_button: Option<Rect>,
}
impl ClipSync {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        icon: egui::IconData,
        startup: Startup,
    ) -> Result<Self> {
        window::install(cc)?;
        let (settings, found, discovery, film) = startup.finish(&cc.egui_ctx);
        let mut app = Self::init(&cc.egui_ctx, settings, found);
        app.discovery = discovery;
        app.film = film;
        app.tray = Some(Tray::new(cc, icon)?);
        Ok(app)
    }
    fn init(ctx: &Context, mut settings: Settings, detected: [Status; 6]) -> Self {
        style::setup(ctx);
        let first_run = settings.recorder.is_none();
        let page = match settings.recorder {
            None => {
                if let Some(one) = recorder::single(&detected) {
                    settings.select(one);
                }
                Page::Choose
            }
            Some(Recorder::Obs) => Page::Setup,
            Some(_) => Page::Home,
        };
        Self {
            power: window::PowerEpoch::default(),
            film: Default::default(),
            transition: None,
            tray: None,
            port: settings.obs_port.to_string(),
            settings,
            previous: None,
            first_run,
            preferences: Default::default(),
            ask_auto: false,
            copied: None,
            pending: None,
            saved: None,
            detected,
            page,
            invite: Default::default(),
            session: None,
            room: None,
            sharing: Default::default(),
            library: Default::default(),
            viewer: None,
            alerts_open: false,
            locked: false,
            message: None,
            countdown: None,
            testing: None,
            discovery: Default::default(),
            replay: None,
            editing_obs: false,
            saving: None,
            removing: None,
            roster: Default::default(),
            feedback: None,
            consent: None,
            policy_open: false,
            policy_conduct: false,
            policy_paused: false,
            policy_error: false,
            #[cfg(test)]
            consent_button: None,
        }
    }

    fn settings_button(&mut self, ui: &mut Ui, area: Rect) {
        let right = area.right() - 3. * window::BUTTON;
        let y = area.center().y;
        let point = pos2(right - window::SETTINGS_WIDTH / 2., y);
        let zone = Rect::from_center_size(point, vec2(38., 36.));
        let active = self.previous.is_some();
        let hit = ui
            .interact(zone, Id::new("settings-gear"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Settings  ·  Ctrl+,");
        hit.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, active, "Settings")
        });
        let t = tween(ui, hit.id.with("hover"), hit.hovered() || hit.has_focus());
        let on = tween(ui, hit.id.with("active"), active);
        let push = press_feedback(ui, &hit);
        let fill = mix(mix(BASE, SURFACE, on), HOVER, t);
        ui.painter()
            .rect_filled(rect(ui, zone), 7, mix(fill, OUTLINE, push));
        icon(
            ui,
            Glyph::Settings,
            point + vec2(0., push * hair(ui)),
            21.,
            mix(mix(SECONDARY, FG, t), ACCENT, on),
        );
        focus(ui, zone, hit.has_focus());
        ui.painter().vline(
            right - 2.,
            y - 10. ..=y + 10.,
            Stroke::new(hair(ui), OUTLINE),
        );
        if hit.clicked() || ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Comma))
        {
            self.toggle_settings(ui.ctx());
        }
    }

    fn header(&mut self, ui: &mut Ui, area: Rect) {
        use egui::ViewportCommand as Cmd;
        let y = area.center().y;
        let end = area.right();
        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        ui.painter().rect_filled(area, 0, BASE);
        icon(ui, Glyph::Mark, pos2(31., y), 27., Color32::WHITE);
        label(ui, 52., y, "ClipSync", strong(18.), FG);
        self.privacy_button(ui, y);
        let side = window::BUTTON;
        self.settings_button(ui, area);
        let nc = window::caption(ui.ctx());
        for (index, title, glyph) in [
            (3., "Minimize", Glyph::Minus),
            (
                2.,
                if maximized { "Restore" } else { "Maximize" },
                if maximized {
                    Glyph::Restore
                } else {
                    Glyph::Max
                },
            ),
            (1., "Minimize to system tray", Glyph::Close),
        ] {
            let area = r(end - side * index, 0., side, window::BAR);
            let hit = ui
                .interact(area, Id::new(("caption", index as i32)), Sense::click())
                .on_hover_text(title);
            hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
            let max = index == 2.;
            let hot = hit.hovered() || hit.has_focus() || (max && nc.over);
            let down = hit.is_pointer_button_down_on() || (max && nc.down);
            let t = tween(ui, hit.id, hot);
            let hover = if index == 1. {
                Color32::from_rgb(198, 45, 52)
            } else {
                HOVER
            };
            let fill = mix(BASE, hover, t);
            ui.painter().rect_filled(
                rect(ui, area),
                0,
                if down {
                    mix(fill, Color32::BLACK, 0.2)
                } else {
                    fill
                },
            );
            icon(
                ui,
                glyph,
                area.center(),
                if max { 15. } else { 18. },
                mix(SECONDARY, FG, t),
            );
            if hit.clicked() {
                if max {
                    ui.ctx().send_viewport_cmd(Cmd::Maximized(!maximized));
                } else if index == 3. {
                    ui.ctx().send_viewport_cmd(Cmd::Minimized(true));
                } else if let Some(tray) = &self.tray {
                    if let Some(viewer) = &self.viewer {
                        viewer.pause();
                    }
                    tray.hide();
                } else {
                    ui.ctx().send_viewport_cmd(Cmd::Close);
                }
            }
        }
        line(ui, 0., end, area.bottom() - hair(ui));
    }

    fn go(&mut self, page: Page) {
        if self.page == Page::Viewer
            && let Some(viewer) = &self.viewer
        {
            viewer.pause();
            if page != Page::Preferences {
                self.viewer = None;
            }
        }
        if page == Page::Library {
            self.library.refresh = true;
        }
        self.editing_obs = false;
        if self.session.is_none() && !matches!(page, Page::Clips | Page::Room) {
            self.replay = None;
        }
        if page == Page::Choose {
            self.film.restart();
        }
        self.feedback = None;
        self.roster = room::Roster::default();
        self.page = page;
        self.transition = Some(Instant::now());
        self.message = None;
        self.countdown = None;
        self.testing = None;
    }

    fn test_clip(&mut self, ctx: &Context) {
        if let Some(end) = self.countdown {
            if Instant::now() >= end {
                self.countdown = None;
                if end.elapsed() > Duration::from_secs(2) {
                    self.message = Some(("Test expired. Try again when ready.".into(), true));
                    return;
                }
                match self.settings.route() {
                    Err(e) => self.error(e),
                    Ok((_, recorder::Target::Keys(_, key)))
                        if self.session.is_some()
                            && self
                                .active_profile()
                                .route()
                                .is_ok_and(|(active, _)| active == key) =>
                    {
                        self.message = Some((
                            "Save the new group shortcut before testing this key.".into(),
                            true,
                        ));
                    }
                    Ok((_, target)) => {
                        let guard = Arc::new(());
                        let token = Arc::downgrade(&guard);
                        let power = self.power;
                        let banner = self.settings.banner;
                        let rx = background::background(ctx, move || {
                            let active = || power.current() && token.strong_count() > 0;
                            let result = target.trigger_while(active);
                            if active() {
                                use crate::banner::Notice;
                                banner.notify(match &result {
                                    Ok(outcome) if outcome.confirmed.is_some() => Notice::Saved,
                                    Ok(_) => Notice::Requested,
                                    Err(_) => Notice::Failed,
                                });
                            }
                            result.map(|outcome| outcome.message)
                        });
                        self.testing = Some((guard, rx));
                    }
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        if let Some((_, rx)) = &self.testing {
            match rx.try_recv() {
                Ok(result) => {
                    self.testing = None;
                    match result {
                        Ok(msg) => self.message = Some((msg, false)),
                        Err(e) => self.error(e),
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.testing = None;
                    self.message = Some(("Test stopped.".into(), true));
                }
                _ => {}
            }
        }
    }

    fn connect(&mut self, ctx: &Context, invite: Option<String>) {
        // Opening a lobby discloses information to discovery services and peers.
        // Keep the entire request local until the user expressly agrees.
        if let Err(error) = crate::lobby::nickname(&self.settings.player) {
            self.error(error);
            return;
        }
        self.consent = Some(invite);
        ctx.request_repaint();
    }

    fn begin_connect(&mut self, ctx: &Context, invite: Option<String>) {
        let begin = || -> Result<Session> {
            ensure!(
                !self.settings.player.trim().is_empty(),
                "Enter a nickname first."
            );
            if invite.is_none() {
                self.invite.clear();
            }
            Session::start(ctx, self.settings.clone(), invite)
        };
        match begin() {
            Ok(s) => {
                self.session = Some(s);
                self.go(Page::Connecting);
            }
            Err(e) => self.error(e),
        }
    }
    fn error(&mut self, e: anyhow::Error) {
        let text = format!("{e:#}");
        self.message = Some((text.chars().take(128).collect(), true));
    }
    fn leave(&mut self) {
        self.session = None;
        self.room = None;
        self.ask_auto = false;
        self.copied = None;
        self.saved = None;
        self.pending = None;
        self.sharing = Default::default();
        self.removing = None;
        self.locked = false;
        self.invite.clear();
        if let Some(tray) = &self.tray {
            tray.update("ClipSync");
        }
        if matches!(self.page, Page::Viewer | Page::Library)
            || self
                .previous
                .as_ref()
                .is_some_and(|e| matches!(e.from, Page::Viewer | Page::Library))
        {
            self.library.start = Some(Page::Home);
            if let Some(viewer) = &mut self.viewer {
                viewer.from = Page::Library;
            }
        } else if let Some(editor) = &mut self.previous {
            editor.from = Page::Home;
        } else {
            self.go(Page::Home);
        }
    }
    fn events(&mut self) {
        if !self.power.current() {
            self.power = window::PowerEpoch::default();
            self.countdown = None;
            self.testing = None;
            self.replay = None;
            if self.session.is_some() {
                self.leave();
                let message = Some((
                    "Sleep interrupted the lobby. Create or join a new session.".into(),
                    true,
                ));
                if let Some(editor) = &mut self.previous {
                    editor.message = message;
                } else {
                    self.message = message;
                }
            }
        }
        if let Some(tray) = &self.tray {
            tray.poll();
        }
        while let Some(update) = self.session.as_ref().and_then(Session::next_update) {
            // Keep recorder feedback out of the preferences form while editing.
            if let Some(edit) = &mut self.previous {
                std::mem::swap(&mut edit.message, &mut self.message);
            }
            match update {
                Update::Joined(hello) => {
                    self.ask_auto = self.active_profile().prefer_auto
                        && self.active_profile().recorder == Some(Recorder::Obs);
                    self.room = Some(hello);
                    if let Some(editor) = &mut self.previous {
                        editor.from = Page::Room;
                    } else {
                        self.go(Page::Room);
                    }
                    self.update_tray();
                }
                Update::Room(event) => {
                    if let Some(room) = &mut self.room {
                        match event {
                            Event::Members(members) => {
                                self.sharing.confirm = false;
                                self.removing = None;
                                self.roster.changed(&room.members, &members);
                                room.members = members;
                            }
                            Event::Locked(locked) => self.locked = locked,
                            Event::Busy => {
                                self.pending = None;
                                self.feedback = Some(Instant::now());
                                self.message = Some((
                                    "Already requested a clip. Wait three seconds.".into(),
                                    false,
                                ))
                            }
                            Event::Save(slot) => {
                                self.pending = None;
                                self.saved = Some(Instant::now());
                                let player = room
                                    .members
                                    .iter()
                                    .find(|m| m.slot == slot)
                                    .map_or("A player", |m| m.name.as_str());
                                self.feedback = Some(Instant::now());
                                self.message = Some((format!("{player} requested a clip."), false));
                            }
                        }
                    }
                }
                Update::Message(msg) => {
                    self.pending = None;
                    self.feedback = Some(Instant::now());
                    self.message = Some((msg, false));
                }
                Update::Failed(msg) => {
                    self.pending = None;
                    self.message = Some((msg, true));
                }
                Update::Closed(reason) => {
                    self.leave();
                    self.message = Some((reason.chars().take(148).collect(), true));
                }
            }
            if let Some(edit) = &mut self.previous {
                std::mem::swap(&mut edit.message, &mut self.message);
            }
        }
    }

    fn connecting(&mut self, ui: &mut Ui, b: Rect) {
        let mid = b.center();
        let moving = motion(ui);
        let time = if moving {
            ui.input(|i| i.time) as f32
        } else {
            0.
        };
        let points = (0..=48)
            .map(|i| {
                let angle = time * 4.5 + i as f32 * 0.095;
                mid + vec2(angle.cos() * 18., angle.sin() * 18. - 70.)
            })
            .collect::<Vec<_>>();
        ui.painter()
            .circle_stroke(mid - vec2(0., 70.), 18., Stroke::new(2.0_f32, OUTLINE));
        ui.painter()
            .add(egui::Shape::line(points, Stroke::new(2.4_f32, ACCENT)));
        if moving {
            ui.ctx().request_repaint();
        }
        let joining = self.invite.value().is_some();
        center(
            ui,
            mid - vec2(0., 14.),
            if joining {
                "Joining lobby"
            } else {
                "Creating lobby"
            },
            strong(25.),
            FG,
        );
        center(
            ui,
            mid + vec2(0., 22.),
            if joining {
                "Connecting to the host…"
            } else {
                "Getting your invite code…"
            },
            font(14.),
            SECONDARY,
        );
        if button(ui, r(mid.x - 56., mid.y + 58., 112., 40.), "Cancel", Normal)
            || ui.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.leave();
        }
    }

    fn draw(&mut self, ctx: &Context) {
        self.events();
        self.background(ctx);
        self.test_clip(ctx);
        fonts::support(ctx, &self.settings.player);
        if let Some(room) = &self.room {
            for member in &room.members {
                fonts::support(ctx, &member.name);
            }
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BASE))
            .show(ctx, |ui| {
                // Custom controls also read raw keyboard events. Keep those
                // events for the modal so shortcuts cannot activate the page
                // underneath it.
                let blocked = self.policy_open
                    || self.consent.is_some()
                    || self.preferences.discard
                    || self.alerts_open;
                let events = blocked.then(|| ctx.input_mut(|i| std::mem::take(&mut i.events)));
                if blocked {
                    ui.disable();
                }
                let area = ui.max_rect();
                let top = r(0., 0., area.width(), window::BAR);
                self.header(ui, top);
                let rail = self.sidebar(ui, area);
                let modal = self.preferences.discard;
                self.preferences.capturing = false;
                let mut viewport = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt("pages")
                        // Keep the entire scrollbar inside the native resize border.
                        .max_rect(Rect::from_min_max(
                            top.left_bottom() + vec2(rail, 0.),
                            area.max - vec2(8., 0.),
                        )),
                );
                let page = self.page;
                egui::ScrollArea::vertical()
                    .id_salt(page)
                    .auto_shrink([false, false])
                    .show(&mut viewport, |ui| {
                        let available = area.width() - rail;
                        let pad = if available >= 920. {
                            48.
                        } else if available >= 740. {
                            32.
                        } else {
                            22.
                        };
                        let pad = if rail > 0. {
                            (pad * 0.65_f32).max(12.)
                        } else {
                            pad
                        };
                        let w = (available - 2. * pad).min(1112.);
                        let min = match page {
                            Page::Choose if w < 742. => 590.,
                            Page::Choose => 512.,
                            Page::Home if w < 740. => 758.,
                            Page::Home if w < 870. => 624.,
                            Page::Home => 562.,
                            Page::Setup if w < 740. => 686.,
                            Page::Setup => 538.,
                            Page::Preferences if self.first_run && self.previous.is_none() => 560.,
                            Page::Preferences if w < 780. => 760.,
                            Page::Preferences => 560.,
                            Page::Room if w < 645. => 818.,
                            Page::Room if w < 740. => 764.,
                            Page::Room => 556.,
                            Page::Clips if w < 720. => 734.,
                            Page::Clips => 564.,
                            Page::Library => 460.,
                            Page::Viewer => 510.,
                            Page::Connecting => 350.,
                        };
                        let cap = if matches!(page, Page::Library | Page::Viewer) {
                            968.
                        } else {
                            686.
                        };
                        let h = (area.height() - window::BAR).min(cap).max(min);
                        let y =
                            ui.min_rect().top() + ((area.height() - window::BAR - h) / 2.).max(0.);
                        let b = rect(ui, r(rail + (available - w) / 2., y, w, h));
                        ui.set_min_height(h);
                        // Fade the new page in without moving controls under the cursor.
                        if let Some(start) = self.transition {
                            let t = if motion(ui) {
                                (start.elapsed().as_secs_f32() / 0.175).min(1.)
                            } else {
                                1.
                            };
                            if t >= 1. {
                                self.transition = None;
                            } else {
                                ui.set_opacity(1. - 0.45 * (1. - t).powi(3));
                                ctx.request_repaint();
                            }
                        }
                        ui.push_id(page, |ui| match page {
                            Page::Choose => self.choose(ui, b),
                            Page::Setup => self.setup(ui, b),
                            Page::Preferences => self.preferences(ui, b),
                            Page::Home => self.home(ui, b),
                            Page::Connecting => self.connecting(ui, b),
                            Page::Room => self.room(ui, b),
                            Page::Clips => self.clip_panel(ui, b),
                            Page::Library => self.library_page(ui, b),
                            Page::Viewer => self.viewer_page(ui, b),
                        });
                        // Custom controls are laid out explicitly. Tab must also
                        // reveal controls below the fold on a short display.
                        if let Some(id) = ctx.memory(|m| m.focused())
                            && id != Id::new("settings-gear")
                            && !(1..=3).any(|n| id == Id::new(("caption", n)))
                            && let Some(hit) = ctx.read_response(id)
                            && hit.gained_focus()
                            && hit.layer_id == ui.layer_id()
                            && !ui.clip_rect().contains_rect(hit.rect)
                        {
                            ui.scroll_to_rect(hit.rect.expand(8.), None);
                        }
                    });
                if let Some(events) = events {
                    ctx.input_mut(|i| i.events = events);
                }
                if modal && !self.policy_open {
                    self.discard_prompt(ctx);
                }
                if self.alerts_open {
                    self.alerts_dialog(ctx);
                } else if self.policy_open {
                    self.policy_prompt(ctx);
                } else if self.consent.is_some() {
                    self.consent_prompt(ctx);
                }
                if let Some(session) = &self.session {
                    session.capture_shortcut(
                        self.policy_open
                            || self.alerts_open
                            || self.consent.is_some()
                            || self.preferences.discard
                            || (self.previous.is_some()
                                && self.preferences.capturing
                                && ctx.input(|i| i.focused)),
                    );
                }
                if page != self.page {
                    ctx.request_repaint();
                }
            });
    }
}
impl eframe::App for ClipSync {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().minimized == Some(true)) {
            if let Some(viewer) = &self.viewer {
                viewer.pause();
            }
            self.events();
            if let Some(session) = &self.session {
                // A modal remains active when Windows minimizes the window.
                // Do not re-enable the global shortcut until it is dismissed.
                session.capture_shortcut(
                    self.policy_open
                        || self.alerts_open
                        || self.consent.is_some()
                        || self.preferences.discard,
                );
            }
            self.test_clip(ctx);
            self.background(ctx);
            return;
        }
        self.draw(ctx);
    }
}
