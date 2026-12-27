use super::*;

impl ClipSync {
    fn recorder_info(&mut self, ui: &mut Ui, area: Rect, app: Recorder, editing: bool) {
        frame(ui, area, PANEL, EDGE);
        let x = area.left() + 22.;
        let top = area.top();
        let short = area.height() < 160.;
        let y = top + if short { 38. } else { 48. };
        light(
            ui,
            area.shrink(2.),
            pos2(x + 20., y),
            vec2(65., 51.),
            Color32::from_white_alpha(7),
        );
        logo(ui, app, pos2(x + 20., y), 39.);
        label(ui, x + 60., y - 10., app.name(), strong(16.), FG);
        let indicator = self.indicator(app);
        indicator.draw(ui, x + 60., y + 13., SECONDARY);
        indicator.explain(ui, r(x + 60., y + 1., 145., 24.));
        if editing {
            if short {
                paragraph(ui, x, top + 69., area.width() - 44., app.hint(), SECONDARY);
            } else {
                line(ui, x, area.right() - 22., top + 94.);
                label(ui, x, top + 125., "Before you start", medium(15.), FG);
                paragraph(ui, x, top + 148., area.width() - 44., app.hint(), SECONDARY);
            }
            return;
        }
        if mini(
            ui,
            r(area.right() - 51., y - 17., 34., 34.),
            "Settings",
            Glyph::Settings,
        ) {
            self.previous = Some(self.settings.clone());
            self.discovery.refresh(ui.ctx(), false);
            self.go(Page::Preferences);
        }
        let split = top + if short { 73. } else { 88. };
        line(ui, x, area.right() - 22., split);
        let key_x = x + if area.width() > 350. { 116. } else { 96. };
        for (i, (desc, key)) in [
            ("Save clip", &self.settings.key),
            ("Group clip", &self.settings.group),
        ]
        .into_iter()
        .enumerate()
        {
            let cy = split + 27. + i as f32 * 36.;
            label(ui, x, cy, desc, font(13.), SECONDARY);
            if i == 0 && app == Recorder::Obs {
                label(ui, key_x, cy, "OBS WebSocket", medium(13.), FG);
            } else {
                caps(ui, key_x, cy, key);
            }
        }
    }

    pub(super) fn setup(&mut self, ui: &mut Ui, b: Rect) {
        let Some(app) = self.settings.recorder else {
            self.go(Page::Choose);
            return;
        };
        let wide = b.width() >= 740.;
        let obs = app == Recorder::Obs;
        let busy = self.countdown.is_some() || self.testing.is_some() || self.saving.is_some();
        let top = b.top() + (b.height() - if wide { 540. } else { 686. }).max(0.) / 2.;
        let footer = b.bottom() - 84.;
        let pane_w = if wide {
            (b.width() * 0.36).min(344.)
        } else {
            b.width()
        };
        heading(
            ui,
            b.left(),
            top + 45.,
            if obs {
                "Connect OBS Studio"
            } else {
                "Set your shortcuts"
            },
            31.,
        );
        if self.first_run {
            steps(ui, b.right() - 141., top + 45., 2);
        }
        let left = r(b.left(), top + 92., pane_w, if wide { 276. } else { 148. });
        self.recorder_info(ui, left, app, true);
        let x = if wide { left.right() + 40. } else { b.left() };
        let w = b.right() - x;
        let y = if wide {
            left.top()
        } else {
            left.bottom() + 20.
        };
        let mut fields = ui.new_child(egui::UiBuilder::new().id_salt("settings"));
        if busy {
            fields.disable();
        }
        let changed = if obs {
            label(ui, x, y + 10., "Local port", medium(14.), FG);
            label(ui, x + 140., y + 10., "WebSocket password", medium(14.), FG);
            let port = field(
                &mut fields,
                r(x, y + 30., 124., 44.),
                "port",
                &mut self.port,
                "4455",
                5,
                false,
            );
            self.settings.obs_port = self.port.parse().unwrap_or(0);
            let pass = field(
                &mut fields,
                r(x + 140., y + 30., w - 140., 44.),
                "password",
                &mut self.settings.password,
                "Only kept for this session",
                256,
                true,
            );
            let editing = port.has_focus() || pass.has_focus();
            if editing != self.editing_obs {
                self.editing_obs = editing;
                ui.ctx().request_repaint();
            }
            if port.changed() || pass.changed() {
                self.replay = None;
                true
            } else {
                false
            }
        } else {
            label(
                ui,
                x,
                y + 10.,
                "Save a clip in your recorder",
                medium(14.),
                FG,
            );
            shortcut_field(
                &mut fields,
                r(x, y + 30., w, 44.),
                "local",
                &mut self.settings.key,
            )
        };
        label(ui, x, y + 108., "Clip for everyone", medium(14.), FG);
        let group = shortcut_field(
            &mut fields,
            r(x, y + 128., w, 44.),
            "group",
            &mut self.settings.group,
        );
        if changed || group {
            self.message = None;
        }
        let route = self.settings.route();
        let tip = if let Some(end) = self.countdown {
            format!(
                "Switch to the game. Saving in {} s…",
                end.saturating_duration_since(Instant::now()).as_secs() + 1
            )
        } else {
            "You’ll have 4 seconds to switch to your game.".into()
        };
        let text = if self.countdown.is_some() {
            "Cancel test"
        } else if self.testing.is_some() {
            "Testing…"
        } else {
            "Test clip"
        };
        if action(
            ui,
            r(x, y + 202., 132., 40.),
            text,
            if route.is_ok() && self.testing.is_none() && self.saving.is_none() {
                Normal
            } else {
                Disabled
            },
            Some(if busy { Glyph::Close } else { Glyph::Play }),
        ) {
            self.message = None;
            self.countdown = if self.countdown.is_none() {
                Some(Instant::now() + Duration::from_secs(4))
            } else {
                None
            };
            ui.ctx().request_repaint();
        }
        paragraph(
            ui,
            x + 148.,
            y + 210.,
            w - 148.,
            &tip,
            if busy { ACCENT } else { SECONDARY },
        );
        if let Err(e) = &route {
            paragraph(ui, x, y + 265., w, &format!("{e:#}"), ERROR);
        } else if let Some((msg, failed)) = &self.message {
            paragraph(
                ui,
                x,
                y + 265.,
                w,
                msg,
                if *failed { ERROR } else { SECONDARY },
            );
        } else {
            paragraph(
                ui,
                x,
                y + 265.,
                w,
                if obs {
                    "The group shortcut is active only while you’re in a lobby."
                } else {
                    "Choose a unique shortcut. Other apps can respond if they use the same one."
                },
                QUIET,
            );
        }
        line(ui, b.left(), b.right(), footer);
        if action(
            ui,
            r(b.left() - 10., footer + 22., 92., 40.),
            "Back",
            if busy { Disabled } else { Text },
            Some(Glyph::Left),
        ) {
            self.go(Page::Choose);
        }
        if button(
            ui,
            r(b.right() - 152., footer + 20., 152., 44.),
            if self.saving.is_some() {
                "Saving…"
            } else if self.first_run {
                "Continue"
            } else if self.previous.is_some() {
                "Done"
            } else {
                "Save settings"
            },
            if !busy && route.is_ok() {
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
            if self.first_run || self.previous.is_some() {
                self.go(Page::Preferences);
            } else {
                self.save_settings(ui.ctx());
            }
        }
    }

    pub(super) fn home(&mut self, ui: &mut Ui, b: Rect) {
        let Some(app) = self.settings.recorder else {
            self.go(Page::Choose);
            return;
        };
        let wide = b.width() >= 740.;
        let x = b.left();
        let w = b.width();
        let y = b.top()
            + (b.height()
                - if !wide {
                    758.
                } else if w < 870. {
                    624.
                } else {
                    555.
                })
            .max(0.)
                / 2.;
        heading(ui, x, y + 45., "Play together", 32.);
        let panel = r(
            x,
            y + 92.,
            if wide { (w * 0.424).max(332.) } else { w },
            if wide { 180. } else { 156. },
        );
        self.recorder_info(ui, panel, app, false);
        if self.page != Page::Home {
            return;
        }
        let nx = if wide { panel.right() + 40. } else { x };
        let ny = if wide {
            panel.top() + 6.
        } else {
            panel.bottom() + 20.
        };
        let nw = b.right() - nx;
        label(ui, nx, ny + 12., "Your nickname", medium(15.), FG);
        let name = field(
            ui,
            r(nx, ny + 34., nw, 44.),
            "player",
            &mut self.settings.player,
            "What friends will see",
            18,
            false,
        );
        if name.changed() {
            self.message = None;
        }
        let named = !self.settings.player.trim().is_empty();
        let host = action(
            ui,
            r(nx, ny + 100., 164., 44.),
            "Create lobby",
            if !named {
                Disabled
            } else if self.invite.value().is_some() {
                Normal
            } else {
                Primary
            },
            Some(Glyph::Plus),
        );
        if host {
            self.connect(ui.ctx(), None);
            return;
        }
        if nw > 360. {
            label(
                ui,
                nx + 182.,
                ny + 122.,
                "Up to 8 players",
                font(13.),
                QUIET,
            );
        }
        let join_y = if wide {
            panel.bottom() + 32.
        } else {
            ny + 170.
        };
        let stacked = w < 870.;
        let panel_h = if stacked { 176. } else { 126. };
        let area = r(x, join_y, w, panel_h);
        frame(ui, area, PANEL, EDGE);
        let text_y = if stacked {
            join_y + 41.
        } else {
            area.center().y
        };
        let left = x + if stacked { 20. } else { 24. };
        icon(
            ui,
            Glyph::Users,
            pos2(left + 10., text_y - 11.),
            21.,
            ACCENT,
        );
        label(
            ui,
            left + 34.,
            text_y - 12.,
            "Got a lobby code?",
            strong(17.),
            FG,
        );
        label(
            ui,
            if stacked { left + 34. } else { left },
            text_y + 14.,
            "Enter your code to join your friends.",
            font(13.),
            SECONDARY,
        );
        let row_w = if stacked {
            (w - 40.).min(528.)
        } else {
            (w - 322.).min(528.)
        };
        let row_x = if stacked {
            left
        } else {
            b.right() - 24. - row_w
        };
        let row_y = if stacked { join_y + 87. } else { text_y - 28. };
        let btn_w = if row_w < 490. { 124. } else { 152. };
        let boxes = r(row_x, row_y, row_w - btn_w - 16., 56.);
        let edit = self.invite.show(ui, boxes);
        if edit.changed {
            self.message = None;
        }
        let invite = self.invite.value();
        let valid = invite.is_some() && named;
        let clicked = action(
            ui,
            r(boxes.right() + 16., row_y, btn_w, 56.),
            "Join lobby",
            if valid { Primary } else { Disabled },
            Some(Glyph::Right),
        );
        if (clicked || edit.submit) && valid {
            self.connect(ui.ctx(), invite);
            return;
        }
        let message = if let Some(err) = self.invite.error {
            Some((err, true))
        } else if invite.is_some() && !named {
            Some(("Enter your nickname to join.", false))
        } else {
            self.message.as_ref().map(|(s, e)| (s.as_str(), *e))
        };
        if let Some((msg, err)) = message {
            paragraph(
                ui,
                x,
                area.bottom() + 10.,
                w,
                msg,
                if err { ERROR } else { SECONDARY },
            );
        }
        let fy = b.bottom() - 72.;
        line(ui, x, b.right(), fy);
        icon(ui, Glyph::Shield, pos2(x + 10., fy + 35.), 19., QUIET);
        label(
            ui,
            x + 32.,
            fy + 25.,
            "Any player can request a clip. You decide what to share.",
            font(13.),
            SECONDARY,
        );
        label(
            ui,
            x + 32.,
            fy + 46.,
            "Choose Manual or Automatic in Settings. To change it in a lobby, open Clips.",
            font(13.),
            QUIET,
        );
    }
}
