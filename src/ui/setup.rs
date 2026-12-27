use super::*;

// egui releases focus before drawing the field. The first Escape should end
// editing without also navigating away from the form.
pub(super) fn guard_shortcut_escape(fields: &Ui) {
    let editing = fields.memory(|m| {
        ["local", "group"]
            .iter()
            .any(|id| m.had_focus_last_frame(fields.id().with(("field", *id))))
    });
    if editing {
        fields.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    }
}

// Validation errors can include a long OS explanation. Keep the controls
// unobstructed, with the complete message available on hover or to a reader.
pub(super) fn feedback_text(ui: &Ui, area: Rect, text: &str, color: Color32) {
    let mut job = egui::text::LayoutJob::simple(text.into(), font(14.), color, area.width());
    job.sections[0].format.line_height = Some(21.);
    job.wrap.max_rows = (area.height() / 21.).max(1.) as usize;
    let galley = ui.painter().layout_job(job);
    if galley.elided {
        let hit = ui.interact(area, ui.id().with("feedback"), Sense::hover());
        hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, text));
        hit.on_hover_text(text);
    }
    ui.painter().galley(snap(ui, area.min), galley, color);
}

impl ClipSync {
    pub(super) fn recorder_badge(&self, ui: &Ui, app: Recorder, at: egui::Pos2) {
        logo(ui, app, pos2(at.x + 18., at.y), 32.);
        label(ui, at.x + 48., at.y - 12., app.name(), medium(15.), FG);
        let indicator = self.indicator(app);
        indicator.draw(ui, at.x + 48., at.y + 11., SECONDARY);
        indicator.explain(ui, r(at.x, at.y - 25., 214., 51.));
    }

    fn recorder_info(&mut self, ui: &mut Ui, area: Rect, app: Recorder, editing: bool) {
        frame(ui, area, PANEL, EDGE);
        let x = area.left() + 22.;
        let top = area.top();
        let short = area.height() < 160.;
        let y = top
            + if short {
                38.
            } else if editing {
                48.
            } else {
                40.
            };
        self.recorder_badge(ui, app, pos2(x, y));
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
        let split = top + if short { 69. } else { 81. };
        line(ui, x, area.right() - 22., split);
        let key_x = x + if area.width() > 350. { 116. } else { 96. };
        for (i, (desc, key)) in [
            ("Save clip", &self.settings.key),
            ("Group clip", &self.settings.group),
        ]
        .into_iter()
        .enumerate()
        {
            let cy = split + 27. + i as f32 * if short { 33. } else { 36. };
            label(ui, x, cy, desc, font(13.), SECONDARY);
            if i == 0 && app == Recorder::Obs {
                label(ui, key_x, cy, "OBS WebSocket", medium(13.), FG);
            } else {
                caps_fit(ui, key_x, cy, key, area.right() - key_x - 20.);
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
            b.top() + 48.,
            if obs {
                "Connect OBS Studio"
            } else {
                "Set your shortcuts"
            },
            31.,
        );
        if self.first_run && self.previous.is_none() {
            steps(ui, b.right() - 142., b.top() + 48., 2);
        }
        let left = r(
            b.left(),
            (top + 92.).min(b.top() + 114.),
            pane_w,
            if wide { 276. } else { 148. },
        );
        self.recorder_info(ui, left, app, true);
        let x = if wide { left.right() + 40. } else { b.left() };
        let w = b.right() - x;
        let y = if wide {
            left.top()
        } else {
            left.bottom() + 20.
        };
        let mut fields = ui.new_child(egui::UiBuilder::new().id_salt("settings"));
        guard_shortcut_escape(&fields);
        let escape = !self.editing_obs && ui.input(|i| i.key_pressed(egui::Key::Escape));
        if escape && self.countdown.is_some() {
            self.countdown = None;
            ui.ctx().request_repaint();
        }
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
                if self.session.is_none() {
                    self.replay = None;
                }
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
        self.preferences.capturing = shortcut_focused(&fields);
        if changed || group {
            self.message = None;
        }
        let route = self.settings.route();
        let tip = if let Some(end) = self.countdown {
            let seconds = end
                .saturating_duration_since(Instant::now())
                .as_secs_f32()
                .ceil() as u64;
            format!("Switch to your game. Saving in {seconds} s…")
        } else if self.testing.is_some() {
            "Waiting for your recorder…".into()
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
        if action_hint(
            ui,
            r(x, y + 202., 132., 40.),
            text,
            if route.is_ok() && self.testing.is_none() && self.saving.is_none() {
                Normal
            } else {
                Disabled
            },
            Some(if self.countdown.is_some() {
                Glyph::Close
            } else {
                Glyph::Play
            }),
            if busy {
                "A request is in progress."
            } else {
                "Check your recorder and shortcuts first."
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
        let tip_y = if ui
            .painter()
            .layout_no_wrap(tip.clone(), font(14.), SECONDARY)
            .size()
            .x
            > w - 148.
        {
            y + 201.
        } else {
            y + 211.5
        };
        paragraph(
            ui,
            x + 148.,
            tip_y,
            w - 148.,
            &tip,
            if self.countdown.is_some() {
                ACCENT
            } else {
                SECONDARY
            },
        );
        let feedback = r(x, y + 265., w, footer - y - 271.);
        if !obs && self.settings.key.trim().is_empty() {
            feedback_text(
                ui,
                feedback,
                "Enter the shortcut your recorder uses to save a clip, such as Alt+C.",
                SECONDARY,
            );
        } else if let Err(e) = &route {
            feedback_text(ui, feedback, &format!("{e:#}"), ERROR);
        } else if let Some((msg, failed)) = &self.message {
            feedback_text(ui, feedback, msg, if *failed { ERROR } else { SECONDARY });
        } else {
            paragraph(
                ui,
                x,
                y + 265.,
                w,
                if obs {
                    "The group shortcut is active only while you’re in a lobby."
                } else {
                    "For group clips, choose a shortcut that other apps don’t use."
                },
                QUIET,
            );
        }
        line(ui, b.left(), b.right(), footer);
        if action(
            ui,
            r(b.left() - 10., footer + 20., 92., 44.),
            "Back",
            if busy { Disabled } else { Text },
            Some(Glyph::Left),
        ) || (escape && !busy)
        {
            if self.previous.is_some() {
                self.revert_recorder();
            } else {
                self.go(Page::Choose);
            }
            return;
        }
        let first = self.first_run && self.previous.is_none();
        if action_hint(
            ui,
            r(b.right() - 153., footer + 20., 153., 44.),
            if self.saving.is_some() {
                "Saving…"
            } else if first {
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
            first.then_some(Glyph::Right),
            if busy {
                "Wait for the current request to finish."
            } else {
                "Check your recorder and shortcuts first."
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
        heading(ui, x, y + 32., "Play together", 31.);
        label(
            ui,
            x,
            y + 65.,
            "Create or join a lobby for up to 8 players.",
            font(14.),
            SECONDARY,
        );
        let panel = r(
            x,
            y + 92.,
            if wide { (w * 0.424).max(332.) } else { w },
            if wide { 172. } else { 156. },
        );
        self.recorder_info(ui, panel, app, false);
        if self.page != Page::Home {
            return;
        }
        let nx = if wide { panel.right() + 40. } else { x };
        let ny = if wide {
            panel.top() + 8.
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
        let named = crate::lobby::nickname(&self.settings.player).is_ok();
        let needs_name = "Enter a nickname to create a lobby.";
        let host = action_hint(
            ui,
            r(nx, ny + 107., 178., 44.),
            "Create lobby",
            if !named {
                Disabled
            } else if self.invite.value().is_some() {
                Normal
            } else {
                Primary
            },
            Some(Glyph::Plus),
            needs_name,
        );
        if host {
            self.connect(ui.ctx(), None);
            return;
        }
        let join_y = if wide {
            panel.bottom() + 36.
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
            left + 34.,
            text_y + 14.,
            "Paste a code or full invite.",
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
        let clicked = action_hint(
            ui,
            r(boxes.right() + 16., row_y, btn_w, 56.),
            "Join lobby",
            if valid { Primary } else { Disabled },
            Some(Glyph::Right),
            if !named {
                "Enter a nickname to join."
            } else {
                "Enter all six characters or paste a full invite."
            },
        );
        if (clicked || edit.submit) && valid {
            self.connect(ui.ctx(), invite);
            return;
        }
        if edit.submit && !named {
            name.request_focus();
        }
        let message = if !named && !self.settings.player.trim().is_empty() {
            Some(("Use a nickname of 1–18 visible characters.", true))
        } else if let Some(err) = self.invite.error {
            Some((err, true))
        } else if invite.is_some() && !named {
            Some(("Enter your nickname to join.", false))
        } else {
            self.message.as_ref().map(|(s, e)| (s.as_str(), *e))
        };
        let fy = b.bottom() - 84.;
        if let Some((msg, err)) = message {
            feedback_text(
                ui,
                r(x, area.bottom() + 10., w, fy - area.bottom() - 14.),
                msg,
                if err { ERROR } else { SECONDARY },
            );
        }
        line(ui, x, b.right(), fy);
        icon(ui, Glyph::Shield, pos2(x + 10., fy + 42.), 18., QUIET);
        label(
            ui,
            x + 30.,
            fy + 42.,
            if self.settings.prefer_auto {
                "Confirm your lobby before automatic sharing starts."
            } else {
                "You choose which clips to share."
            },
            font(13.),
            SECONDARY,
        );
    }
}
