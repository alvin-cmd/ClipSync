use super::*;
use crate::clips;
use std::path::PathBuf;

// The form owns the draft in ClipSync.settings until the user applies it.
// The session always uses the committed profile, including when a peer joins.
pub(super) struct Edit {
    pub from: Page,
    pub original: Settings,
    pub message: Option<(String, bool)>,
    port: String,
    recorder: Option<Settings>,
}

#[derive(Default)]
pub(super) struct Form {
    folder: Option<mpsc::Receiver<Result<Option<PathBuf>>>>,
    pub discard: bool,
    pub capturing: bool,
    pub stop_auto: bool,
}

impl ClipSync {
    pub(super) fn alerts_dialog(&mut self, ctx: &Context) {
        use crate::banner::{Corner::*, Notice};
        let banner = &mut self.settings.banner;
        let response = privacy::modal("clip-alerts").show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width()-86.).min(422.));
            ui.label(egui::RichText::new("Clip banner").font(strong(22.)));
            ui.add_space(8.);
            ui.checkbox(&mut banner.enabled, "Show a short banner when ClipSync requests a save");
            ui.add_space(6.);
            ui.add_enabled_ui(banner.enabled, |ui| {
                ui.horizontal(|ui| {
                    for (corner, title) in [(TopLeft,"Top left"),(TopRight,"Top right"),(BottomLeft,"Bottom left"),(BottomRight,"Bottom right")] {
                        ui.selectable_value(&mut banner.corner, corner, title);
                    }
                });
                ui.add_space(4.);
                ui.horizontal(|ui| {
                    ui.label("Extra space from edge");
                    ui.add(egui::Slider::new(&mut banner.inset, 0..=320).suffix(" px"));
                });
            });
            ui.add_space(6.);
            ui.label(egui::RichText::new("Leave room for Medal or NVIDIA alerts. ClipSync requests Windows capture exclusion. Some recorders may still show the banner.").color(SECONDARY));
            ui.add_space(10.);
            ui.horizontal(|ui| {
                if ui.add_enabled(banner.enabled,egui::Button::new("Preview banner")).clicked() {
                    banner.notify(Notice::Test);
                }
                ui.button("Done").clicked()
            }).inner
        });
        if response.inner || response.should_close() {
            self.alerts_open = false;
        }
    }

    pub(super) fn active_profile(&self) -> &Settings {
        self.previous
            .as_ref()
            .map_or(&self.settings, |e| &e.original)
    }

    pub(super) fn update_tray(&self) {
        if let (Some(tray), Some(session)) = (&self.tray, &self.session) {
            if session.armed() {
                tray.update(&format!(
                    "ClipSync • {} to clip for everyone",
                    self.active_profile().group
                ));
            } else {
                tray.update("ClipSync • Paused");
            }
        }
    }

    fn changed(&self) -> bool {
        self.previous
            .as_ref()
            .is_some_and(|e| e.original != self.settings || self.preferences.stop_auto)
    }

    pub(super) fn toggle_settings(&mut self, ctx: &Context) {
        if self.saving.is_some() || self.preferences.folder.is_some() || self.preferences.discard {
            return;
        }
        if self.previous.is_none() {
            self.previous = Some(Edit {
                original: self.settings.clone(),
                from: self.page,
                message: self.message.take(),
                port: self.port.clone(),
                recorder: None,
            });
            self.removing = None;
            self.discovery.refresh(ctx, false);
            self.go(Page::Preferences);
        } else if self.page != Page::Preferences {
            // The gear returns to the main form without undoing a pending change.
            self.go(Page::Preferences);
        } else if self.changed() {
            self.preferences.discard = true;
        } else {
            self.finish_settings(false);
        }
        ctx.request_repaint();
    }

    pub(super) fn finish_settings(&mut self, save: bool) {
        let Some(edit) = self.previous.take() else {
            return;
        };
        let mut from = edit.from;
        if save {
            let old = &edit.original;
            if old.recorder != self.settings.recorder
                || old.password != self.settings.password
                || old.obs_port != self.settings.obs_port
            {
                self.replay = None;
            }
            if let Some(session) = &self.session {
                if self.preferences.stop_auto
                    || old.prefer_auto != self.settings.prefer_auto
                    || old.clip_folder != self.settings.clip_folder
                    || old.recorder != self.settings.recorder
                {
                    self.ask_auto = self.settings.prefer_auto && !session.clips.view().automatic;
                    self.sharing.confirm = false;
                }
                self.update_tray();
            }
            if from == Page::Setup && self.settings.recorder.is_none() {
                from = Page::Choose;
            }
        } else {
            self.settings = edit.original;
            self.port = edit.port;
        }
        self.preferences = Form::default();
        self.go(from);
        self.message = edit.message;
        if self.message.is_some() {
            self.feedback = Some(Instant::now());
        }
    }

    pub(super) fn revert_recorder(&mut self) {
        if let Some(edit) = &mut self.previous
            && let Some(settings) = edit.recorder.take()
        {
            self.settings = settings;
            self.port = self.settings.obs_port.to_string();
        }
        self.go(Page::Preferences);
    }

    pub(super) fn discard_prompt(&mut self, ctx: &Context) {
        let id = Id::new("discard-settings");
        let popup = egui::Modal::new(id)
            .area(egui::Modal::default_area(id).fade_in(false))
            .frame(
                egui::Frame::NONE
                    .fill(PANEL)
                    .corner_radius(10)
                    .stroke(Stroke::new(1.0_f32, OUTLINE))
                    .inner_margin(22),
            )
            .backdrop_color(Color32::from_black_alpha(154))
            .show(ctx, |ui| {
                ui.set_min_size(vec2(362., 122.));
                let at = ui.min_rect().min;
                label(ui, at.x, at.y + 11., "Discard changes?", strong(19.), FG);
                label(
                    ui,
                    at.x,
                    at.y + 45.,
                    "Your previous settings will stay in use.",
                    font(14.),
                    SECONDARY,
                );
                let keep = button(
                    ui,
                    r(at.x + 57., at.y + 82., 144., 40.),
                    "Keep editing",
                    Normal,
                );
                let discard = button(
                    ui,
                    r(at.x + 213., at.y + 82., 149., 40.),
                    "Discard changes",
                    Danger,
                );
                (keep, discard)
            });
        if popup.inner.1 {
            self.finish_settings(false);
        } else if popup.inner.0 || popup.should_close() {
            self.preferences.discard = false;
        }
    }

    fn poll_folder(&mut self) {
        let Some(task) = &self.preferences.folder else {
            return;
        };
        let result = task.try_recv();
        if matches!(result, Err(mpsc::TryRecvError::Empty)) {
            return;
        }
        self.preferences.folder = None;
        match result {
            Ok(Ok(Some(path))) => {
                self.settings.clip_folder = Some(path);
                self.message = None;
            }
            Ok(Ok(None)) => {}
            Ok(Err(e)) => self.error(e),
            Err(_) => self.message = Some(("Couldn’t open the folder picker.".into(), true)),
        }
    }

    fn recorder_controls(&mut self, ui: &mut Ui, area: Rect, busy: bool) {
        let x = area.left();
        let top = area.top();
        let app = self.settings.recorder;
        frame(ui, area, PANEL, EDGE);
        if let Some(app) = app {
            self.recorder_badge(ui, app, pos2(x + 18., top + 35.));
        } else {
            label(
                ui,
                x + 18.,
                top + 33.,
                "No recorder selected",
                medium(15.),
                SECONDARY,
            );
        }
        let change = button(
            ui,
            r(x + 16., area.bottom() - 53., 159., 38.),
            if app.is_some() {
                "Change recorder"
            } else {
                "Choose recorder"
            },
            if busy { Disabled } else { Normal },
        );
        let configure = app.is_some()
            && action(
                ui,
                r(area.right() - 116., area.bottom() - 53., 104., 38.),
                "Setup",
                if busy { Disabled } else { Text },
                Some(Glyph::Right),
            );
        if !busy && (change || configure) {
            if let Some(edit) = &mut self.previous {
                edit.recorder = Some(self.settings.clone());
            }
            self.go(if change { Page::Choose } else { Page::Setup });
        }
    }

    /// Return whether a shortcut error is already visible next to the fields.
    fn shortcut_controls(&mut self, ui: &mut Ui, area: Rect, busy: bool) -> bool {
        let Some(app) = self.settings.recorder else {
            label(
                ui,
                area.left(),
                area.top() + 30.,
                "Choose a recorder to set your shortcuts.",
                font(14.),
                QUIET,
            );
            return false;
        };
        let mut fields = ui.new_child(egui::UiBuilder::new().id_salt("shortcuts"));
        setup::guard_shortcut_escape(&fields);
        if busy {
            fields.disable();
        }
        let width = (area.width() - 145.).min(309.);
        let left = area.right() - width;
        let y = area.top();
        label(
            ui,
            area.left(),
            y + 31.,
            "Save clip",
            medium(14.),
            SECONDARY,
        );
        label(
            ui,
            area.left(),
            y + 96.,
            "Clip for everyone",
            medium(14.),
            SECONDARY,
        );
        let mut changed = false;
        if app == Recorder::Obs {
            label(ui, left, y + 31., "OBS WebSocket", medium(14.), FG);
        } else {
            changed = shortcut_field(
                &mut fields,
                r(left, y + 9., width, 44.),
                "local",
                &mut self.settings.key,
            );
        }
        if shortcut_field(
            &mut fields,
            r(left, y + 74., width, 44.),
            "group",
            &mut self.settings.group,
        ) || changed
        {
            self.message = None;
        }
        self.preferences.capturing = shortcut_focused(&fields);
        // The footer may be below the fold. Flag a conflicting pair in place.
        if !busy
            && app != Recorder::Obs
            && let Ok(save) = self.settings.key.parse::<crate::shortcut::Shortcut>()
            && self
                .settings
                .group
                .parse::<crate::shortcut::Shortcut>()
                .ok()
                == Some(save)
        {
            for offset in [9., 74.] {
                let area = r(left, y + offset, width, 44.);
                ui.painter().rect_stroke(
                    rect(ui, area),
                    8,
                    Stroke::new(hair(ui), ERROR),
                    egui::StrokeKind::Inside,
                );
            }
            label(
                ui,
                left,
                y + 63.,
                "Choose two different shortcuts.",
                font(12.),
                ERROR,
            );
            return ui.clip_rect().contains_rect(r(left, y + 54., width, 18.));
        }
        false
    }

    fn folder_controls(&mut self, ui: &mut Ui, x: f32, cy: f32, width: f32, busy: bool) {
        let end = x + width;
        let path = self.settings.clip_folder.as_ref();
        let has = path.is_some();
        let hint = if self.settings.prefer_auto {
            "Required for automatic sharing"
        } else {
            "Optional for manual sharing"
        };
        icon(ui, Glyph::Folder, pos2(x + 10., cy), 19., SECONDARY);
        label(ui, x + 31., cy - 11., "Recording folder", medium(14.), FG);
        let w = width - if has { 229. } else { 194. };
        if let Some(path) = path {
            sharing::folder_path(ui, path, x + 31., cy + 12., w);
        } else {
            sharing::clipped(ui, x + 31., cy + 12., w, hint.to_owned());
        }
        if button(
            ui,
            r(end - 145., cy - 20., 145., 40.),
            if has {
                "Change folder"
            } else {
                "Choose folder"
            },
            if busy { Disabled } else { Normal },
        ) {
            self.preferences.folder = Some(background::background(ui.ctx(), || {
                let folder = clips::choose(true)?;
                if let Some(path) = &folder {
                    clips::check_folder(path)?;
                }
                Ok(folder)
            }));
        }
        if has
            && !busy
            && mini(
                ui,
                r(end - 188., cy - 17., 34., 34.),
                if self.settings.prefer_auto {
                    "Forget folder and switch to manual sharing"
                } else {
                    "Forget folder"
                },
                Glyph::Close,
            )
        {
            self.settings.clip_folder = None;
            self.settings.prefer_auto = false;
            self.message = None;
        }
    }
    pub(super) fn preferences(&mut self, ui: &mut Ui, b: Rect) {
        self.poll_folder();
        let busy =
            self.saving.is_some() || self.preferences.folder.is_some() || self.preferences.discard;
        let first = self.first_run && self.previous.is_none();
        let x = b.left();
        let end = b.right();
        let top = b.top();
        let w = b.width();
        let narrow = w < 780.;
        let footer = b.bottom() - 84.;
        let mut inline_error = false;
        let y = if first {
            heading(ui, x, top + 48., "Clip sharing", 31.);
            steps(ui, end - 142., top + 48., 3);
            paragraph(
                ui,
                x,
                top + 81.,
                w,
                "Your recorder saves clips on this PC.",
                SECONDARY,
            );
            top + 155.
        } else {
            if mini(ui, r(x - 6., top + 24., 40., 40.), "Back", Glyph::Left) && !busy {
                self.toggle_settings(ui.ctx());
                return;
            }
            heading(ui, x + 46., top + 44., "Settings", 30.);
            if style::action(
                ui,
                r(x + 190., top + 26., 140., 36.),
                "Clip banner",
                Normal,
                Some(Glyph::Mark),
            ) && !busy
            {
                self.alerts_open = true;
            }
            if let Some(room) = &self.room {
                let t = format!("In lobby  ·  {} / 8", room.members.len());
                let width = ui
                    .painter()
                    .layout_no_wrap(t.clone(), font(13.), SECONDARY)
                    .size()
                    .x;
                ui.painter().circle_filled(
                    snap(ui, pos2(end - width - 13., top + 44.)),
                    3.3,
                    GREEN,
                );
                label(ui, end - width, top + 44., t, font(13.), SECONDARY);
            }
            let rec_w = if narrow { w } else { (w * 0.405).min(425.) };
            let rec = r(x, top + 112., rec_w, 128.);
            label(ui, x, top + 89., "Recorder", strong(17.), FG);
            self.recorder_controls(ui, rec, busy);
            if self.page != Page::Preferences {
                return;
            }
            let fields = if narrow {
                r(x, top + 288., w, 128.)
            } else {
                r(rec.right() + 36., top + 112., w - rec_w - 36., 128.)
            };
            label(
                ui,
                fields.left(),
                fields.top() - 23.,
                "Shortcuts",
                strong(17.),
                FG,
            );
            inline_error = self.shortcut_controls(ui, fields, busy);
            fields.bottom() + 37.
        };

        let live_auto = self
            .session
            .as_ref()
            .is_some_and(|s| s.clips.view().automatic);
        label(
            ui,
            x,
            y,
            if first {
                "How do you want to share clips?"
            } else if live_auto {
                "Sharing preference  ·  Automatic in this lobby"
            } else if self.room.is_some() {
                "Sharing preference  ·  Manual in this lobby"
            } else {
                "Clip sharing"
            },
            strong(17.),
            FG,
        );
        let width = (w - 14.) / 2.;
        let h = if narrow {
            104.
        } else if width < 433. {
            92.
        } else {
            80.
        };
        let mut choices = ui.new_child(egui::UiBuilder::new().id_salt("sharing-mode"));
        if busy {
            choices.disable();
        }
        let manual = option(
            &mut choices,
            r(x, y + 23., width, h),
            "Manual",
            "Review each clip before sending it.",
            !self.settings.prefer_auto,
        );
        let can_auto = self.settings.recorder == Some(Recorder::Obs);
        if !can_auto {
            choices.disable();
        }
        let auto = option(
            &mut choices,
            r(end - width, y + 23., width, h),
            "Automatic",
            if can_auto {
                "Send full OBS clips without review."
            } else {
                "Requires OBS to identify the saved file."
            },
            self.settings.prefer_auto,
        );
        if !busy && (manual || auto) {
            self.settings.prefer_auto = can_auto && auto;
            self.preferences.stop_auto = manual && live_auto;
            self.message = None;
        }
        let row = y + 23. + h + 46.;
        self.folder_controls(ui, x, row, w, busy);
        if first {
            paragraph(
                ui,
                x,
                row + 53.,
                w,
                "Automatic sharing turns off when players change. You can update this choice in Settings.",
                QUIET,
            );
        }

        line(ui, x, end, footer);
        let reopen = self.previous.is_some();
        let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if first {
            if !busy
                && (action(
                    ui,
                    r(x - 10., footer + 20., 92., 44.),
                    "Back",
                    Text,
                    Some(Glyph::Left),
                ) || escape)
            {
                self.go(Page::Setup);
                return;
            }
        } else {
            if button(
                ui,
                r(end - 267., footer + 20., 102., 44.),
                "Cancel",
                if busy { Disabled } else { Normal },
            ) {
                self.finish_settings(false);
                return;
            }
            if !busy && escape && !self.preferences.capturing {
                self.toggle_settings(ui.ctx());
                return;
            }
        }

        let route = self.settings.route();
        let waiting = self.session.is_some() && self.room.is_none();
        let valid =
            route.is_ok() && (!self.settings.prefer_auto || self.settings.clip_folder.is_some());
        let dirty = self.changed();
        let can_save = !busy && !waiting && valid && (first || dirty);
        let issue = if let Some((msg, true)) = &self.message {
            Some((msg.to_string(), ERROR))
        } else if waiting {
            Some(("Connecting to lobby…".into(), SECONDARY))
        } else if inline_error {
            None
        } else if self.settings.recorder.is_some()
            && let Err(e) = &route
        {
            Some((format!("{e:#}"), ERROR))
        } else if self.settings.prefer_auto && self.settings.clip_folder.is_none() {
            Some(("Choose a recording folder first.".into(), SECONDARY))
        } else if self.session.is_none()
            && let Some((msg, true)) = self.previous.as_ref().and_then(|e| e.message.as_ref())
        {
            Some((msg.clone(), ERROR))
        } else {
            None
        };
        if let Some((text, color)) = &issue {
            let tx = x + if first { 100. } else { 0. };
            let width = w - if first { 272. } else { 283. };
            let height = ui
                .painter()
                .layout(text.clone(), font(14.), *color, width)
                .rows
                .len()
                .clamp(1, 3) as f32
                * 21.;
            setup::feedback_text(
                ui,
                r(tx, footer + 42. - height / 2., width, height),
                text,
                *color,
            );
        }
        let caption = if self.saving.is_some() {
            "Saving…"
        } else if first {
            "Finish setup"
        } else if self.first_run {
            "Apply"
        } else {
            "Save settings"
        };
        let hint = if busy {
            "Wait for the current request to finish."
        } else if self.settings.recorder.is_none() {
            "Choose a recorder first."
        } else if !valid || waiting {
            issue
                .as_ref()
                .map_or("Check the highlighted settings.", |(s, _)| s.as_str())
        } else {
            "No changes to save."
        };
        if action_hint(
            ui,
            r(end - 153., footer + 20., 153., 44.),
            caption,
            if can_save { Primary } else { Disabled },
            None,
            hint,
        ) && let Ok((group, target)) = route
        {
            self.settings.group = group.to_string();
            if let recorder::Target::Keys(_, key) = target {
                self.settings.key = key.to_string();
            }
            if self.first_run && reopen {
                self.finish_settings(true);
            } else {
                self.save_settings(ui.ctx());
            }
        }
    }
}

fn option(ui: &mut Ui, area: Rect, name: &str, description: &str, selected: bool) -> bool {
    let hit = ui
        .interact(area, ui.id().with(name), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    hit.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::RadioButton,
            ui.is_enabled(),
            selected,
            format!("{name}. {description}"),
        )
    });
    let active = tween(ui, hit.id.with("active"), selected);
    let hover = tween(ui, hit.id.with("hot"), hit.hovered());
    let press = press_feedback(ui, &hit);
    let fill = mix(
        mix(mix(PANEL, SURFACE, hover), ACCENT, active * 0.018),
        OUTLINE,
        press * 0.4,
    );
    let edge = mix(mix(EDGE, QUIET, hover * 0.45), ACCENT, active);
    let stroke = if ui.ctx().pixels_per_point() >= 1.2 {
        1. + active
    } else {
        1.
    };
    lift(ui, area, 8);
    ui.painter().rect(
        rect(ui, area),
        8,
        fill,
        Stroke::new(stroke * hair(ui), edge),
        egui::StrokeKind::Inside,
    );
    rim(
        ui,
        area,
        Color32::from_white_alpha((12. * (1. - active)) as u8),
    );
    let dot = snap(ui, pos2(area.left() + 22., area.top() + 24.));
    ui.painter()
        .circle_stroke(dot, 7., Stroke::new(1.5_f32, mix(QUIET, ACCENT, active)));
    if active > 0. {
        ui.painter().circle_filled(dot, 4. * active, ACCENT);
    }
    label(
        ui,
        area.left() + 40.,
        area.top() + 24.,
        name,
        strong(15.),
        FG,
    );
    paragraph(
        ui,
        area.left() + 17.,
        area.top() + 40.,
        area.width() - 34.,
        description,
        SECONDARY,
    );
    focus(ui, area, hit.has_focus());
    hit.clicked()
}
