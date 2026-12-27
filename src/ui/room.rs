use super::*;

/// Previous positions live for just one transition. A departed player has no
/// action target even while the label is fading out.
#[derive(Default)]
pub(super) struct Roster {
    start: Option<Instant>,
    before: Vec<(u8, String)>,
}

impl Roster {
    pub(super) fn changed(&mut self, old: &[shortroom::Member], new: &[shortroom::Member]) {
        if old
            .iter()
            .map(|m| (m.slot, &m.name))
            .eq(new.iter().map(|m| (m.slot, &m.name)))
        {
            return;
        }
        self.before = old.iter().map(|m| (m.slot, m.name.clone())).collect();
        self.start = Some(Instant::now());
    }

    fn progress(&mut self, ui: &Ui) -> f32 {
        if let Some(start) = self.start {
            let t = start.elapsed().as_secs_f32() / 0.18;
            if motion(ui) && t < 1. {
                ui.ctx().request_repaint();
                return 1. - (1. - t).powi(3);
            }
            self.start = None;
            self.before.clear();
        }
        1.
    }
}

impl ClipSync {
    pub(super) fn room(&mut self, ui: &mut Ui, b: Rect) {
        let Some(room) = &self.room else {
            return;
        };
        let host = room.me == HOST_SLOT;
        let armed = self.session.as_ref().is_some_and(Session::armed);
        let clips = self
            .session
            .as_ref()
            .map(|s| s.clips.view())
            .unwrap_or_default();
        let mut action = None;
        let wide = b.width() >= 740.;
        let top = b.top() + (b.height() - if wide { 572. } else { 742. }).max(0.) / 2.;
        let footer = b.bottom() - 84.;
        let left = r(
            b.left(),
            top + 32.,
            if wide {
                (b.width() * 0.38).min(368.)
            } else {
                b.width()
            },
            if wide { 388. } else { 192. },
        );
        frame(ui, left, PANEL, EDGE);
        let x = left.left() + 24.;
        let y = left.top() + 26.;
        light(
            ui,
            left.shrink(5.),
            pos2(x + 54., y + 60.),
            vec2(210., 136.),
            Color32::from_rgba_unmultiplied(224, 111, 53, 18),
        );
        label(ui, x, y + 5., "Lobby code", medium(15.), SECONDARY);
        let no_code = room.code.is_empty();
        if no_code {
            label(ui, x, y + 55., "Use the full invite", strong(20.), FG);
        } else {
            label(ui, x, y + 55., &room.code, strong(31.), ACCENT);
            if mini(
                ui,
                r(x + 182., y + 37., 36., 36.),
                "Copy lobby code",
                Glyph::Copy,
            ) {
                ui.ctx().copy_text(room.code.clone());
                self.feedback = Some(Instant::now());
                self.message = Some(("Lobby code copied.".into(), false));
            }
        }
        if style::action(
            ui,
            r(x, y + 98., 172., 40.),
            "Copy full invite",
            Normal,
            Some(Glyph::Clipboard),
        ) {
            ui.ctx().copy_text(room.invite.clone());
            self.feedback = Some(Instant::now());
            self.message = Some(("Full invite copied. Share it privately.".into(), false));
        }
        let (sx, sy) = if wide {
            (x, y + 208.)
        } else {
            (x + 230., y + 12.)
        };
        if wide {
            line(ui, x, left.right() - 24., y + 168.);
        }
        if let Some(app) = self.settings.recorder {
            logo(ui, app, pos2(sx + 18., sy + 8.), 32.);
            if wide {
                self.indicator(app).draw(ui, sx + 48., sy + 19., SECONDARY);
            }
            label(
                ui,
                sx + 48.,
                sy + if wide { -4. } else { 7. },
                if wide || b.width() > 560. {
                    app.name()
                } else {
                    "Recorder"
                },
                medium(15.),
                FG,
            );
        }
        label(
            ui,
            sx,
            sy + 60.,
            if armed {
                "Group shortcut"
            } else {
                "Clipping paused"
            },
            font(14.),
            if armed { SECONDARY } else { ACCENT },
        );
        caps(ui, sx, sy + 94., &self.settings.group);

        let list_x = if wide { left.right() + 40. } else { b.left() };
        let list_y = if wide {
            left.top()
        } else {
            left.bottom() + 16.
        };
        let right = b.right();
        label(ui, list_x, list_y + 21., "Players", strong(20.), FG);
        label(
            ui,
            list_x + 90.,
            list_y + 22.,
            format!("{} / 8", room.members.len()),
            font(14.),
            QUIET,
        );
        if host
            && style::action(
                ui,
                r(right - 144., list_y + 1., 144., 38.),
                if self.locked {
                    "Unlock lobby"
                } else {
                    "Lock lobby"
                },
                Normal,
                Some(if self.locked {
                    Glyph::Unlock
                } else {
                    Glyph::Lock
                }),
            )
        {
            action = Some(Action::Lock(!self.locked));
        }
        line(ui, list_x, right, list_y + 55.);
        let t = self.roster.progress(ui);
        for (i, (slot, name)) in self.roster.before.iter().enumerate() {
            if !room
                .members
                .iter()
                .any(|m| m.slot == *slot && m.name == *name)
            {
                label(
                    ui,
                    list_x + 38.,
                    list_y + 80. + i as f32 * 40.,
                    name,
                    medium(15.),
                    SECONDARY.gamma_multiply((1. - t * 1.6).max(0.)),
                );
            }
        }
        for (i, m) in room.members.iter().take(8).enumerate() {
            let old = self
                .roster
                .before
                .iter()
                .position(|(slot, name)| m.slot == *slot && m.name == *name);
            let cy = list_y
                + 80.
                + i as f32 * 40.
                + old.map_or(5., |j| (j as f32 - i as f32) * 40.) * (1. - t);
            let me = m.slot == room.me;
            let opacity = if old.is_some() { 1. } else { t };
            let chip = pos2(list_x + 14., cy);
            let fill = if me { WARM } else { SURFACE };
            ui.painter()
                .circle_filled(chip, 13., fill.gamma_multiply(opacity));
            let initial = m.name.chars().next().unwrap_or('?').to_ascii_uppercase();
            center(
                ui,
                chip,
                initial,
                strong(12.),
                if me { ACCENT } else { SECONDARY }.gamma_multiply(opacity),
            );
            ui.painter().circle(
                chip + vec2(9., 9.),
                4.,
                GREEN.gamma_multiply(opacity),
                Stroke::new(1.7_f32, BASE),
            );
            let limit = right
                - if self.removing == Some(m.slot) {
                    138.
                } else if me || m.slot == HOST_SLOT {
                    104.
                } else {
                    48.
                };
            let mut job = egui::text::LayoutJob::simple_singleline(
                m.name.clone(),
                medium(15.),
                FG.gamma_multiply(opacity),
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(limit - list_x - 38.);
            let text = ui.painter().layout_job(job);
            ui.painter().galley(
                snap(ui, pos2(list_x + 38., cy - text.size().y / 2.)),
                text,
                FG,
            );
            let role = match (me, m.slot == HOST_SLOT) {
                (true, true) => "Host  ·  You",
                (true, false) => "You",
                (false, true) => "Host",
                _ => "",
            };
            if !role.is_empty() {
                let size = ui
                    .painter()
                    .layout_no_wrap(role.into(), font(13.), SECONDARY)
                    .size();
                label(ui, right - size.x - 4., cy, role, font(13.), SECONDARY);
            }
            if host && !me {
                ui.push_id(m.slot, |ui| {
                    if self.removing == Some(m.slot) {
                        if button(ui, r(right - 126., cy - 16., 86., 32.), "Remove", Danger) {
                            action = Some(Action::Remove(m.slot));
                            self.removing = None;
                        }
                        if mini(
                            ui,
                            r(right - 33., cy - 16., 32., 32.),
                            "Cancel removal",
                            Glyph::Close,
                        ) {
                            self.removing = None;
                        }
                    } else if mini(
                        ui,
                        r(right - 32., cy - 16., 32., 32.),
                        "Remove player",
                        Glyph::Remove,
                    ) {
                        self.removing = Some(m.slot);
                    }
                });
            }
        }
        if room.members.len() == 1 {
            let mid = pos2((list_x + right) / 2., list_y + 221.);
            icon(ui, Glyph::Users, mid - vec2(0., 32.), 30., QUIET);
            center(
                ui,
                mid + vec2(0., 9.),
                "Waiting for friends",
                strong(17.),
                FG,
            );
            center(
                ui,
                mid + vec2(0., 36.),
                if self.locked {
                    "Unlock the lobby so friends can join."
                } else {
                    "Share your invite to bring them into the lobby."
                },
                font(13.),
                SECONDARY,
            );
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.removing = None;
        }
        let mut fade = 1.;
        if let Some(when) = self.feedback
            && matches!(self.message, Some((_, false)))
        {
            let elapsed = when.elapsed().as_secs_f32();
            if elapsed >= 4.5 {
                self.message = None;
                self.feedback = None;
            } else {
                if motion(ui) {
                    fade = (elapsed / 0.125).min((4.5 - elapsed) / 0.16).clamp(0., 1.);
                }
                if fade < 1. {
                    ui.ctx().request_repaint();
                } else {
                    ui.ctx()
                        .request_repaint_after(Duration::from_secs_f32((4.34 - elapsed).max(0.16)));
                }
            }
        }
        let (notice, err) = if let Some((msg, e)) = &self.message {
            (msg.as_str(), *e)
        } else if !armed {
            ("Paused. Save requests and clip sharing are off.", false)
        } else if clips.sending {
            ("Sending your clip to the lobby…", false)
        } else if clips.queued > 0 {
            (
                "Review your clip in Clips before sending it to the lobby.",
                false,
            )
        } else if !clips.message.is_empty() {
            (clips.message.as_str(), false)
        } else if clips.automatic {
            ("Automatic sharing is on for these players.", false)
        } else {
            (
                "Open Clips to share a recording or choose your recorder folder.",
                false,
            )
        };
        let color = if err { ERROR } else { SECONDARY }.gamma_multiply(fade);
        icon(
            ui,
            if !err
                && self
                    .message
                    .as_ref()
                    .is_some_and(|(m, _)| m.contains("copied."))
            {
                Glyph::Success
            } else {
                Glyph::Info
            },
            pos2(b.left() + 9., footer - 36.),
            17.,
            color,
        );
        paragraph(
            ui,
            b.left() + 26.,
            footer - 46.,
            b.width() - 26.,
            notice,
            color,
        );
        line(ui, b.left(), right, footer);
        let cy = footer + 20.;
        let narrow = b.width() < 590.;
        let clip_w = if narrow { 144. } else { 184. };
        let pause_w = if narrow { 84. } else { 112. };
        let pause_x = right - clip_w - pause_w - 12.;
        let media_w = if narrow { 92. } else { 128. };
        let title = if clips.queued > 0 {
            format!("Clips ({})", clips.queued)
        } else if clips.sending {
            "Sending…".into()
        } else if clips.automatic {
            "Clips · Auto".into()
        } else {
            "Clips".into()
        };
        if button(
            ui,
            r(pause_x - 12. - media_w, cy, media_w, 44.),
            &title,
            if clips.queued > 0 { Primary } else { Normal },
        ) {
            self.go(Page::Clips);
            return;
        }
        let leave = style::action(
            ui,
            r(b.left() - 9., cy, if narrow { 122. } else { 140. }, 44.),
            if host { "End lobby" } else { "Leave lobby" },
            Text,
            Some(Glyph::Exit),
        );
        if style::action(
            ui,
            r(pause_x, cy, pause_w, 44.),
            if armed { "Pause" } else { "Resume" },
            Normal,
            (!narrow).then_some(if armed { Glyph::Pause } else { Glyph::Play }),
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
            ui.ctx().request_repaint();
        }
        if button(
            ui,
            r(right - clip_w, cy, clip_w, 44.),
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
}
