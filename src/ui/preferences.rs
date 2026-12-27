use super::*;
use crate::clips;
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct Form {
    folder: Option<mpsc::Receiver<Result<Option<PathBuf>>>>,
}

fn option(ui: &mut Ui, area: Rect, name: &str, description: &str, selected: bool) -> bool {
    let hit = ui
        .interact(area, ui.id().with(name), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    hit.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::RadioButton,
            true,
            selected,
            format!("{name}. {description}"),
        )
    });
    let active = tween(ui, hit.id.with("active"), selected);
    let hover = tween(ui, hit.id.with("hot"), hit.hovered());
    let fill = mix(mix(PANEL, SURFACE, hover), ACCENT, active * 0.025);
    frame(
        ui,
        area,
        fill,
        mix(mix(EDGE, QUIET, hover * 0.45), ACCENT, active),
    );
    let dot = pos2(area.right() - 22., area.top() + 25.);
    ui.painter()
        .circle_stroke(dot, 7., Stroke::new(1.5_f32, mix(QUIET, ACCENT, active)));
    if active > 0. {
        ui.painter().circle_filled(dot, 4. * active, ACCENT);
    }
    label(
        ui,
        area.left() + 17.,
        area.top() + 25.,
        name,
        strong(16.),
        FG,
    );
    paragraph(
        ui,
        area.left() + 17.,
        area.top() + 44.,
        area.width() - 34.,
        description,
        SECONDARY,
    );
    focus(ui, area, hit.has_focus());
    hit.clicked()
}

impl ClipSync {
    pub(super) fn preferences(&mut self, ui: &mut Ui, b: Rect) {
        let Some(app) = self.settings.recorder else {
            self.go(Page::Choose);
            return;
        };
        let first = self.first_run;
        let x = b.left();
        let top = b.top();
        let right = b.right();
        let w = b.width();
        let narrow = w < 740.;
        let footer = b.bottom() - 84.;
        if let Some(task) = &self.preferences.folder {
            match task.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                result => {
                    self.preferences.folder = None;
                    match result {
                        Ok(Ok(Some(path))) => match clips::check_folder(&path) {
                            Ok(()) => {
                                self.settings.clip_folder = Some(path);
                                self.message = None;
                            }
                            Err(e) => self.error(e),
                        },
                        Ok(Ok(None)) => {}
                        _ => self.message = Some(("Couldn’t open the folder picker.".into(), true)),
                    }
                }
            }
        }
        let busy = self.saving.is_some() || self.preferences.folder.is_some();
        let title = if first { "Clip sharing" } else { "Settings" };
        heading(ui, x, top + 48., title, 31.);
        if first {
            steps(ui, right - 142., top + 48., 3);
            paragraph(
                ui,
                x,
                top + 80.,
                w,
                "Your recorder saves each clip on this PC. Choose what happens next.",
                SECONDARY,
            );
        } else {
            line(ui, x, right, top + 88.);
            let y = top + 128.;
            logo(ui, app, pos2(x + 19., y), 36.);
            label(ui, x + 53., y - 10., app.name(), strong(16.), FG);
            let indicator = self.indicator(app);
            indicator.draw(ui, x + 53., y + 13., SECONDARY);
            indicator.explain(ui, r(x + 53., y + 1., 145., 24.));
            if button(
                ui,
                r(right - 152., y - 19., 152., 38.),
                "Change recorder",
                if busy { Disabled } else { Normal },
            ) {
                self.go(Page::Choose);
                return;
            }
            line(ui, x, right, top + 168.);
            label(ui, x, top + 201., "Shortcuts", medium(15.), FG);
            let shortcuts = if app == Recorder::Obs {
                format!("Group clip   {}", self.settings.group)
            } else {
                format!(
                    "Save clip   {}     ·     Group clip   {}",
                    self.settings.key, self.settings.group
                )
            };
            sharing::clipped(ui, x, top + 224., w - 165., shortcuts);
            if button(
                ui,
                r(right - 152., top + 191., 152., 38.),
                "Edit shortcuts",
                if busy { Disabled } else { Normal },
            ) {
                self.go(Page::Setup);
                return;
            }
            line(ui, x, right, top + 250.);
        }
        let y = top + if first { 155. } else { 279. };
        label(
            ui,
            x,
            y,
            if first {
                "Do you want to share clips automatically?"
            } else {
                "Clip sharing"
            },
            strong(17.),
            FG,
        );
        let width = (w - 14.) / 2.;
        let h = if narrow { 126. } else { 100. };
        let manual = option(
            ui,
            r(x, y + 24., width, h),
            "Manual",
            "Review each clip and decide whether to send it.",
            !self.settings.prefer_auto,
        );
        let auto = option(
            ui,
            r(right - width, y + 24., width, h),
            "Automatic",
            "Confirm who’s in the lobby, then send new clips to everyone.",
            self.settings.prefer_auto,
        );
        if !busy && (manual || auto) {
            self.settings.prefer_auto = auto;
            self.message = None;
        }
        let fy = y + 24. + h + 36.;
        let has_folder = self.settings.clip_folder.is_some();
        if button(
            ui,
            r(right - 152., fy - 19., 152., 38.),
            if has_folder {
                "Change folder"
            } else {
                "Choose folder"
            },
            if busy { Disabled } else { Normal },
        ) {
            self.preferences.folder =
                Some(background::background(ui.ctx(), || clips::choose(true)));
        }
        let path = self.settings.clip_folder.as_ref();
        label(ui, x, fy - 11., "Recorder folder", medium(15.), FG);
        let hint = if self.settings.prefer_auto {
            "Choose a dedicated folder to enable automatic sharing."
        } else {
            "Optional. Find new clips for review."
        };
        sharing::clipped(
            ui,
            x,
            fy + 12.,
            w - if has_folder { 209. } else { 163. },
            path.map_or_else(|| hint.to_string(), |p| p.display().to_string()),
        );
        if has_folder
            && !busy
            && mini(
                ui,
                r(right - 194., fy - 17., 34., 34.),
                "Forget folder",
                Glyph::Close,
            )
        {
            self.settings.clip_folder = None;
            self.settings.prefer_auto = false;
        }
        if first {
            paragraph(
                ui,
                x,
                fy + 56.,
                w,
                "You can change this in Settings. If the player list changes, automatic sharing turns off.",
                QUIET,
            );
        }
        line(ui, x, right, footer);
        if !busy
            && (action(
                ui,
                r(x - 10., footer + 22., 105., 40.),
                if first { "Back" } else { "Cancel" },
                Text,
                if first { Some(Glyph::Left) } else { None },
            ) || ui.input(|i| i.key_pressed(egui::Key::Escape)))
        {
            if first {
                self.go(Page::Setup);
            } else {
                if let Some(original) = self.previous.take() {
                    self.settings = original;
                    self.port = self.settings.obs_port.to_string();
                }
                self.go(Page::Home);
            }
            return;
        }
        if let Some((msg, true)) = &self.message {
            paragraph(ui, x + 102., footer + 12., w - 266., msg, ERROR);
        }
        let can_save =
            !busy && (!self.settings.prefer_auto || has_folder) && self.settings.route().is_ok();
        if button(
            ui,
            r(right - 152., footer + 20., 152., 44.),
            if self.saving.is_some() {
                "Saving…"
            } else if first {
                "Finish setup"
            } else {
                "Save settings"
            },
            if can_save { Primary } else { Disabled },
        ) {
            if let Some(p) = self.settings.clip_folder.as_ref()
                && let Err(e) = clips::check_folder(p)
            {
                self.error(e);
                return;
            }
            self.save_settings(ui.ctx());
        }
    }
}
