mod art;
mod style;
#[cfg(test)]
mod tests;

use crate::lobby::{Action, Event, Welcome, valid_invite};
use crate::recorder::{self, APPS, Recorder, Settings, Status};
use crate::session::{Session, Update};
use crate::tray::Tray;
use anyhow::{Result, ensure};
use eframe::egui::{self, Align2, Color32, Context, Id, Pos2, Rect, Sense, Stroke, Ui, pos2};
use shortroom::HOST_SLOT;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use style::*;

pub const WINDOW: [f32; 2] = [W, 552.0];

// Keep the footer accessible on compact laptop displays at high Windows DPI.
// The viewport reports points at the current app zoom, not physical pixels.
fn fit_zoom(size: egui::Vec2) -> f32 {
    let fit = ((size.x - 32.0) / W).min((size.y - 100.0) / WINDOW[1]);
    (fit * 100.0).floor().clamp(35.0, 100.0) / 100.0
}

fn fit_window(ctx: &Context) {
    let Some(monitor) = ctx.input(|i| i.viewport().monitor_size) else {
        return;
    };
    let zoom = ctx.zoom_factor();
    let desired = fit_zoom(monitor * zoom);
    if (zoom - desired).abs() > 0.005 {
        let size = egui::vec2(W, WINDOW[1]) * (desired / zoom);
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        ctx.set_zoom_factor(desired);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Choose,
    Setup,
    Home,
    Connecting,
    Room,
}

pub struct ClipSync {
    art: art::Art,
    tray: Option<Tray>,
    settings: Settings,
    previous: Option<Settings>,
    detected: [Status; 6],
    page: Page,
    invite: String,
    port: String,
    session: Option<Session>,
    room: Option<Welcome>,
    locked: bool,
    message: Option<(String, bool)>,
    countdown: Option<Instant>,
    testing: Option<mpsc::Receiver<Result<String>>>,
}

impl ClipSync {
    pub fn new(cc: &eframe::CreationContext<'_>, icon: egui::IconData) -> Result<Self> {
        let mut app = Self::init(&cc.egui_ctx, Settings::load(), recorder::detect());
        app.tray = Some(Tray::new(cc, icon)?);
        Ok(app)
    }
    fn init(ctx: &Context, mut settings: Settings, detected: [Status; 6]) -> Self {
        style(ctx);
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
            art: art::Art::new(ctx),
            tray: None,
            port: settings.obs_port.to_string(),
            settings,
            previous: None,
            detected,
            page,
            invite: String::new(),
            session: None,
            room: None,
            locked: false,
            message: None,
            countdown: None,
            testing: None,
        }
    }

    fn header(&mut self, ui: &mut Ui) {
        let picker = self.page == Page::Choose;
        if picker {
            self.art.backdrop(ui);
        }
        let mid = if picker { 42.0 } else { 34.0 };
        self.art.brand(ui, pos2(PAD + 15.0, mid));
        label(ui, PAD + 41.0, mid - 0.8, "ClipSync", bold(21.5), FG);
        if !picker {
            if icon_button(
                ui,
                r(END - 27.0, 15.0, 36.0, 36.0),
                "Hide in system tray",
                '\u{e896}',
            ) && let Some(tray) = &self.tray
            {
                tray.hide();
            }
            line(ui, 0.0, W, 66.0);
        }
    }

    fn scan(&mut self, ui: &mut Ui) {
        let count = self
            .detected
            .iter()
            .filter(|s| **s != Status::Missing)
            .count();
        let info = match count {
            0 => "Select an app manually".into(),
            1 => "1 app detected".into(),
            n => format!("{n} apps detected"),
        };
        label(ui, PAD, 256.0, info, strong(14.0), SECONDARY);
        let rect = r(END - 114.0, 239.0, 122.0, 34.0);
        let hit = ui
            .interact(rect, Id::new("scan"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Scan again"));
        let hot = hit.hovered() || hit.has_focus();
        if hot {
            ui.painter().rect_filled(rect, 4, PANEL);
        }
        let color = if hot { FG } else { SECONDARY };
        symbol(ui, pos2(rect.left() + 20.0, 256.0), '\u{e72c}', 14.0, color);
        label(
            ui,
            rect.left() + 36.0,
            256.0,
            "Scan again",
            font(14.0),
            color,
        );
        if hit.clicked() {
            self.detected = recorder::detect();
            if self.settings.recorder.is_none()
                && let Some(one) = recorder::single(&self.detected)
            {
                self.settings.select(one);
            }
            self.message = None;
            ui.ctx().request_repaint();
        }
    }
    fn logo(&self, ui: &Ui, app: Recorder, pos: Pos2) {
        if app == Recorder::Other {
            let p = ui.painter();
            let area = Rect::from_center_size(pos, egui::vec2(51.0, 36.0));
            p.rect_stroke(
                area,
                5,
                Stroke::new(2.4_f32, SECONDARY),
                egui::StrokeKind::Inside,
            );
            for row in [0.0, 7.0] {
                for col in [-14.0, -7.0, 0.0, 7.0, 14.0] {
                    p.rect_filled(
                        Rect::from_center_size(
                            pos + egui::vec2(col, row - 7.0),
                            egui::vec2(4.0, 3.8),
                        ),
                        1,
                        SECONDARY,
                    );
                }
            }
            p.rect_filled(
                Rect::from_center_size(pos + egui::vec2(0.0, 8.0), egui::vec2(26.0, 3.0)),
                1,
                SECONDARY,
            );
        } else {
            self.art.logo(ui, app, pos);
        }
    }

    fn choose(&mut self, ui: &mut Ui) {
        label(ui, PAD, 119.0, "Choose your recorder", bold(34.0), FG);
        label(
            ui,
            PAD,
            163.0,
            "One keypress tells everyone’s recorder to save",
            font(16.0),
            SECONDARY,
        );
        label(
            ui,
            PAD,
            187.0,
            "the same moment from their point of view.",
            font(16.0),
            SECONDARY,
        );
        self.scan(ui);
        let width = COL / 6.0;
        frame(
            ui,
            r(PAD, 281.0, COL, 155.0),
            Color32::from_gray(27),
            Color32::from_gray(49),
        );
        for (i, app) in APPS.into_iter().enumerate() {
            let rect = r(PAD + i as f32 * width, 281.0, width, 155.0);
            let hit = ui
                .interact(rect, Id::new(("recorder", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if hit.clicked() {
                self.settings.select(app);
                self.message = None;
                ui.ctx().request_repaint();
            }
            let chosen = self.settings.recorder == Some(app);
            hit.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, chosen, app.name())
            });
            let hot = hit.hovered() || hit.has_focus();
            if i > 0 {
                ui.painter().vline(
                    rect.left(),
                    303.0..=414.0,
                    Stroke::new(1.0_f32, Color32::from_gray(52)),
                );
            }
            let intensity = ui.ctx().animate_bool_with_time(hit.id, hot || chosen, 0.10);
            if intensity > 0.0 {
                ui.painter().rect_filled(
                    rect.shrink(2.0),
                    4,
                    Color32::from_white_alpha((intensity * 12.0) as u8),
                );
            }
            if chosen || hit.has_focus() {
                let edge = if chosen { ACCENT } else { SECONDARY };
                ui.painter().rect_stroke(
                    rect,
                    5,
                    Stroke::new(1.5_f32, edge),
                    egui::StrokeKind::Inside,
                );
            }
            if chosen {
                let pos = rect.right_top() + egui::vec2(-16.0, 16.0);
                ui.painter().circle_filled(pos, 8.0, ACCENT);
                symbol(ui, pos, '\u{e73e}', 10.0, BASE);
            }
            let x = rect.center().x;
            self.logo(ui, app, pos2(x, 330.0));
            let title = match app {
                Recorder::Nvidia => "ShadowPlay",
                Recorder::Moments => "SteelSeries GG",
                Recorder::Other => "Custom",
                _ => app.name(),
            };
            ui.painter().text(
                pos2(x, 379.0),
                Align2::CENTER_CENTER,
                title,
                strong(15.0),
                FG,
            );
            let active = self.detected[i] == Status::Running;
            let info = match (app, self.detected[i]) {
                (Recorder::Other, _) => "Set a hotkey",
                (_, Status::Running) => "Running",
                (_, Status::Installed) => "Installed",
                _ => "Not detected",
            };
            let status = ui.painter().text(
                pos2(x + if active { 6.0 } else { 0.0 }, 403.0),
                Align2::CENTER_CENTER,
                info,
                font(13.0),
                if active { SECONDARY } else { QUIET },
            );
            if active {
                ui.painter().circle_filled(
                    pos2(status.left() - 9.0, 403.0),
                    3.0,
                    Color32::from_rgb(103, 191, 141),
                );
            }
        }

        footer(ui);
        if self.previous.is_some() {
            if button(ui, r(PAD - 9.0, 490.0, 84.0, 40.0), "Cancel", Text) {
                self.settings = self.previous.take().unwrap();
                self.port = self.settings.obs_port.to_string();
                self.go(Page::Home);
            }
        } else {
            symbol(ui, pos2(PAD + 9.0, 510.0), '\u{e72e}', 15.0, SECONDARY);
            label(
                ui,
                PAD + 29.0,
                509.0,
                "Your clips stay on your PC.",
                font(14.0),
                SECONDARY,
            );
        }
        let current = self.settings.recorder.is_some();
        if button(
            ui,
            r(END - 136.0, 490.0, 136.0, 40.0),
            "Continue  →",
            if current { Primary } else { Disabled },
        ) {
            self.go(Page::Setup);
        }
    }

    fn go(&mut self, page: Page) {
        self.page = page;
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
                    Ok((_, target)) => {
                        let (tx, rx) = mpsc::channel();
                        self.testing = Some(rx);
                        let ctx = ctx.clone();
                        std::thread::spawn(move || {
                            let _ = tx.send(target.trigger());
                            ctx.request_repaint();
                        });
                    }
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        if let Some(rx) = &self.testing {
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

    fn summary(&self, ui: &Ui, app: Recorder, setup: bool) {
        split(ui);
        let x = PAD + 6.0;
        label(ui, x, 110.0, "Your recorder", strong(15.0), SECONDARY);
        self.logo(ui, app, pos2(x + 31.0, 173.0));
        label(ui, x, 231.0, app.name(), strong(23.0), FG);
        if setup {
            paragraph(ui, x, 261.0, 274.0, app.hint(), SECONDARY);
            let info = match (app, self.detected[app as usize]) {
                (Recorder::Other, _) => "Manual setup",
                (_, Status::Running) => "App running",
                (_, Status::Installed) => "Installed · App closed",
                _ => "App not detected",
            };
            let dot = if self.detected[app as usize] == Status::Running {
                Color32::from_rgb(103, 191, 141)
            } else {
                QUIET
            };
            ui.painter().circle_filled(pos2(x + 4.0, 416.0), 3.0, dot);
            label(ui, x + 17.0, 415.0, info, font(14.0), SECONDARY);
        } else {
            line(ui, x, 315.0, 266.0);
            let local = if app == Recorder::Obs {
                "WebSocket"
            } else {
                self.settings.key.as_str()
            };
            for (y, key, value) in [
                (306.0, "Save clip", local),
                (347.0, "Group clip", self.settings.group.as_str()),
            ] {
                label(ui, x, y, key, font(15.0), SECONDARY);
                ui.painter().text(
                    pos2(315.0, y),
                    Align2::RIGHT_CENTER,
                    value,
                    strong(15.0),
                    FG,
                );
            }
        }
    }

    fn setup(&mut self, ui: &mut Ui) {
        let Some(app) = self.settings.recorder else {
            self.go(Page::Choose);
            return;
        };
        self.summary(ui, app, true);
        let pending = self.countdown.is_some() || self.testing.is_some();
        let obs = app == Recorder::Obs;
        let x = 400.0;
        let w = W - x - 48.0;
        label(
            ui,
            x,
            115.0,
            if obs {
                "Connect to OBS"
            } else {
                "Set your shortcuts"
            },
            strong(26.0),
            FG,
        );
        let mut fields = ui.new_child(egui::UiBuilder::new().id_salt("settings"));
        if pending {
            fields.disable();
        }
        let changed = if obs {
            label(ui, x, 165.0, "Local port", strong(14.0), FG);
            label(ui, x + 138.0, 165.0, "WebSocket password", strong(14.0), FG);
            let port = field(
                &mut fields,
                r(x, 184.0, 122.0, 40.0),
                "port",
                &mut self.port,
                "4455",
                5,
                false,
            );
            self.settings.obs_port = self.port.parse().unwrap_or(0);
            let pass = field(
                &mut fields,
                r(x + 138.0, 184.0, w - 138.0, 40.0),
                "password",
                &mut self.settings.password,
                "Only kept for this session",
                256,
                true,
            );
            port.changed() || pass.changed()
        } else {
            label(ui, x, 165.0, "Save clip in your recorder", strong(14.0), FG);
            shortcut_field(
                &mut fields,
                r(x, 184.0, w, 42.0),
                "local",
                &mut self.settings.key,
            )
        };
        label(ui, x, 254.0, "Clip for everyone", strong(14.0), FG);
        let group = shortcut_field(
            &mut fields,
            r(x, 273.0, w, 42.0),
            "group",
            &mut self.settings.group,
        );
        if changed || group {
            self.message = None;
        }
        let route = self.settings.route();
        let text = if self.countdown.is_some() {
            "Cancel test"
        } else if self.testing.is_some() {
            "Testing…"
        } else {
            "Test clip"
        };
        if button(
            ui,
            r(x, 342.0, 118.0, 38.0),
            text,
            if route.is_ok() && self.testing.is_none() {
                Normal
            } else {
                Disabled
            },
        ) {
            self.message = None;
            self.countdown = if self.countdown.is_none() {
                Some(Instant::now() + Duration::from_secs(4))
            } else {
                None
            };
            ui.ctx().request_repaint();
        }
        if let Some(t) = self.countdown {
            label(
                ui,
                x + 135.0,
                360.0,
                format!(
                    "Switch to the game. Saving in {} s…",
                    t.saturating_duration_since(Instant::now()).as_secs() + 1
                ),
                font(14.0),
                ACCENT,
            );
        } else {
            label(
                ui,
                x + 135.0,
                360.0,
                "Tests your recorder after a 4-second delay.",
                font(14.0),
                SECONDARY,
            );
        }
        if let Err(e) = &route {
            paragraph(ui, x, 400.0, w, &format!("{e:#}"), ACCENT);
        } else if let Some((msg, failed)) = &self.message {
            paragraph(
                ui,
                x,
                400.0,
                w,
                msg,
                if *failed { ACCENT } else { SECONDARY },
            );
        } else {
            paragraph(
                ui,
                x,
                400.0,
                w,
                if obs {
                    "Your group shortcut only works while you’re in a lobby."
                } else {
                    "Match the save shortcut in your recorder. Other apps using the same shortcut may also respond."
                },
                QUIET,
            );
        }
        footer(ui);
        if button(
            ui,
            r(PAD - 9.0, 490.0, 86.0, 40.0),
            "←  Back",
            if pending { Disabled } else { Text },
        ) {
            self.go(Page::Choose);
        }
        if button(
            ui,
            r(END - 146.0, 490.0, 146.0, 40.0),
            "Save settings",
            if !pending && route.is_ok() {
                Primary
            } else {
                Disabled
            },
        ) && let Ok((group, target)) = route
        {
            self.settings.group = group.to_string();
            if let recorder::Target::Keys(_, key) = target {
                self.settings.key = key.to_string();
            }
            match self.settings.save() {
                Ok(()) => {
                    self.previous = None;
                    self.go(Page::Home);
                }
                Err(e) => self.error(e),
            }
        }
    }

    fn home(&mut self, ui: &mut Ui) {
        let Some(app) = self.settings.recorder else {
            self.go(Page::Choose);
            return;
        };
        self.summary(ui, app, false);
        if button(
            ui,
            r(PAD + 6.0, 394.0, 135.0, 38.0),
            "Edit settings",
            Normal,
        ) {
            self.previous = Some(self.settings.clone());
            self.detected = recorder::detect();
            self.go(Page::Choose);
            return;
        }
        let x = 400.0;
        let w = W - x - 48.0;
        label(ui, x, 115.0, "Play together", strong(26.0), FG);
        label(ui, x, 165.0, "Your nickname", strong(14.0), FG);
        let edit = field(
            ui,
            r(x, 184.0, w, 42.0),
            "player",
            &mut self.settings.player,
            "What friends will see",
            18,
            false,
        );
        if edit.changed() {
            self.message = None;
        }
        let named = !self.settings.player.trim().is_empty();
        if button(
            ui,
            r(x, 243.0, w, 42.0),
            "Create lobby",
            if named { Primary } else { Disabled },
        ) {
            self.connect(ui.ctx(), None);
            return;
        }
        line(ui, x, x + w / 2.0 - 23.0, 320.0);
        line(ui, x + w / 2.0 + 23.0, x + w, 320.0);
        ui.painter().text(
            pos2(x + w / 2.0, 319.0),
            Align2::CENTER_CENTER,
            "or",
            font(14.0),
            QUIET,
        );
        label(ui, x, 353.0, "Join a lobby", strong(14.0), FG);
        let code = field(
            ui,
            r(x, 373.0, w - 128.0, 42.0),
            "invite",
            &mut self.invite,
            "Six-character code or full invite",
            256,
            false,
        );
        if code.changed() {
            self.message = None;
        }
        let valid = named && valid_invite(self.invite.trim());
        if button(
            ui,
            r(x + w - 116.0, 373.0, 116.0, 42.0),
            "Join",
            if valid { Normal } else { Disabled },
        ) || (valid && code.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
        {
            self.connect(ui.ctx(), Some(self.invite.trim().to_owned()));
        }
        footer(ui);
        if let Some((msg, err)) = &self.message {
            paragraph(
                ui,
                PAD,
                490.0,
                COL,
                msg,
                if *err { ACCENT } else { SECONDARY },
            );
        } else {
            symbol(ui, pos2(PAD + 10.0, 510.0), '\u{e72e}', 16.0, SECONDARY);
            paragraph(
                ui,
                PAD + 34.0,
                489.0,
                COL - 34.0,
                "Anyone in the lobby can request a clip. Only share invites with people you trust.\nInvites use public discovery and relays. Your videos stay on your PC.",
                SECONDARY,
            );
        }
    }

    fn connect(&mut self, ctx: &Context, invite: Option<String>) {
        let begin = || -> Result<Session> {
            ensure!(
                !self.settings.player.trim().is_empty(),
                "Enter a nickname first."
            );
            self.settings.save()?;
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
        self.locked = false;
        self.invite.clear();
        if let Some(tray) = &self.tray {
            tray.update(false, "ClipSync");
        }
        self.go(Page::Home);
    }
    fn events(&mut self) {
        if self.tray.as_ref().is_some_and(Tray::leaving) {
            self.leave();
        }
        while let Some(update) = self.session.as_ref().and_then(|s| s.rx.try_recv().ok()) {
            match update {
                Update::Joined(hello) => {
                    self.room = Some(hello);
                    self.go(Page::Room);
                    if let Some(tray) = &self.tray {
                        tray.update(
                            true,
                            &format!("ClipSync • {} to clip for everyone", self.settings.group),
                        );
                    }
                }
                Update::Room(event) => {
                    if let Some(room) = &mut self.room {
                        match event {
                            Event::Members(members) => room.members = members,
                            Event::Locked(locked) => self.locked = locked,
                            Event::Busy => {
                                self.message = Some((
                                    "Already requested a clip. Wait three seconds.".into(),
                                    false,
                                ))
                            }
                            Event::Save(slot) => {
                                let player = room
                                    .members
                                    .iter()
                                    .find(|m| m.slot == slot)
                                    .map_or("A player", |m| m.name.as_str());
                                self.message = Some((format!("{player} requested a clip."), false));
                            }
                        }
                    }
                }
                Update::Message(msg) => self.message = Some((msg, false)),
                Update::Failed(msg) => self.message = Some((msg, true)),
                Update::Closed(reason) => {
                    self.leave();
                    self.message = Some((reason.chars().take(148).collect(), true));
                }
            }
        }
    }

    fn room(&mut self, ui: &mut Ui) {
        let Some(room) = &self.room else {
            return;
        };
        let host = room.me == HOST_SLOT;
        let armed = self.session.as_ref().is_some_and(Session::armed);
        let mut action = None;
        split(ui);
        let x = PAD + 6.0;
        label(ui, x, 110.0, "Lobby code", strong(15.0), SECONDARY);
        if room.code.is_empty() {
            paragraph(
                ui,
                x,
                143.0,
                265.0,
                "Short code unavailable. Share the full invite instead.",
                SECONDARY,
            );
        } else {
            label(ui, x, 161.0, &room.code, strong(35.0), FG);
            if icon_button(
                ui,
                r(272.0, 144.0, 36.0, 36.0),
                "Copy lobby code",
                '\u{e8c8}',
            ) {
                ui.ctx().copy_text(room.code.clone());
                self.message = Some(("Lobby code copied.".into(), false));
            }
        }
        if button(ui, r(x, 204.0, 142.0, 38.0), "Copy full invite", Normal) {
            ui.ctx().copy_text(room.invite.clone());
            self.message = Some(("Invite copied. Share it privately.".into(), false));
        }
        line(ui, x, 315.0, 274.0);
        if let Some(app) = self.settings.recorder {
            label(ui, x, 311.0, app.name(), strong(18.0), FG);
        }
        label(
            ui,
            x,
            345.0,
            if armed {
                format!("Group shortcut     {}", self.settings.group)
            } else {
                "Clipping paused".into()
            },
            font(15.0),
            if armed { SECONDARY } else { ACCENT },
        );
        let (msg, warning) = if let Some((msg, failed)) = &self.message {
            (msg.as_str(), *failed)
        } else if !armed {
            (
                "Your recorder will ignore group requests until you resume.",
                false,
            )
        } else {
            (
                "Anyone in the lobby can request a clip. Keep the invite private.",
                false,
            )
        };
        let trimmed: String = msg.chars().take(126).collect();
        paragraph(
            ui,
            x,
            376.0,
            276.0,
            &trimmed,
            if warning { ACCENT } else { SECONDARY },
        );
        let x = 390.0;
        label(ui, x, 114.0, "Players", strong(24.0), FG);
        label(
            ui,
            x + 96.0,
            116.0,
            format!("{} / 8", room.members.len()),
            font(15.0),
            SECONDARY,
        );
        if host
            && button(
                ui,
                r(END - 132.0, 96.0, 124.0, 36.0),
                if self.locked {
                    "Unlock lobby"
                } else {
                    "Lock lobby"
                },
                Normal,
            )
        {
            action = Some(Action::Lock(!self.locked));
        }
        line(ui, x, END - 8.0, 150.0);
        for (i, m) in room.members.iter().take(8).enumerate() {
            let y = 176.0 + i as f32 * 37.0;
            let me = m.slot == room.me;
            let name: String = m
                .name
                .chars()
                .filter(|c| !c.is_control())
                .take(18)
                .collect();
            ui.painter()
                .circle_filled(pos2(x + 6.0, y), 3.0, if me { ACCENT } else { QUIET });
            label(ui, x + 23.0, y, name, font(16.0), FG);
            let role = match (me, m.slot == HOST_SLOT) {
                (true, true) => "Host · You",
                (true, false) => "You",
                (false, true) => "Host",
                _ => "",
            };
            ui.painter().text(
                pos2(END - 14.0, y),
                Align2::RIGHT_CENTER,
                role,
                font(14.0),
                SECONDARY,
            );
            if host && !me {
                ui.push_id(m.slot, |ui| {
                    if icon_button(
                        ui,
                        r(END - 37.0, y - 14.0, 28.0, 28.0),
                        "Remove from lobby",
                        '\u{e711}',
                    ) {
                        action = Some(Action::Remove(m.slot));
                    }
                });
            }
        }
        footer(ui);
        let leave = button(
            ui,
            r(PAD - 9.0, 490.0, 114.0, 40.0),
            if host { "End lobby" } else { "Leave lobby" },
            Text,
        );
        if button(
            ui,
            r(END - 302.0, 490.0, 105.0, 40.0),
            if armed { "Pause" } else { "Resume" },
            Normal,
        ) {
            if let Some(s) = &self.session {
                s.set_armed(!armed);
            }
            if let Some(tray) = &self.tray {
                tray.update(
                    true,
                    if armed {
                        "ClipSync • Paused"
                    } else {
                        "ClipSync • In lobby"
                    },
                );
            }
            self.message = None;
        }
        if button(
            ui,
            r(END - 185.0, 490.0, 185.0, 40.0),
            "Clip for everyone",
            if armed { Primary } else { Disabled },
        ) {
            action = Some(Action::Clip);
        }
        if let Some(a) = action
            && let Some(s) = &self.session
            && let Err(e) = s.command(a)
        {
            self.error(e);
        }
        if leave {
            self.leave();
        }
    }

    fn draw(&mut self, ctx: &Context) {
        fit_window(ctx);
        if (ctx.pixels_per_point() - self.art.scale).abs() > 0.001 {
            self.art = art::Art::new(ctx);
        }
        self.events();
        self.test_clip(ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BASE))
            .show(ctx, |ui| {
                let before = self.page;
                self.header(ui);
                match self.page {
                    Page::Choose => self.choose(ui),
                    Page::Setup => self.setup(ui),
                    Page::Home => self.home(ui),
                    Page::Connecting => {
                        ui.put(
                            r(W / 2.0 - 14.0, 226.0, 28.0, 28.0),
                            egui::Spinner::new().color(ACCENT),
                        );
                        ui.painter().text(
                            pos2(W / 2.0, 292.0),
                            Align2::CENTER_CENTER,
                            "Connecting to lobby…",
                            strong(21.0),
                            FG,
                        );
                        if button(ui, r(W / 2.0 - 60.0, 350.0, 120.0, 38.0), "Cancel", Normal) {
                            self.leave();
                        }
                    }
                    Page::Room => self.room(ui),
                }
                if before != self.page {
                    ctx.request_repaint();
                }
            });
    }
}
impl eframe::App for ClipSync {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.draw(ctx);
    }
}
