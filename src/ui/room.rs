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

fn key_width(ui: &Ui, value: &str) -> f32 {
    (ui.painter()
        .layout_no_wrap(value.into(), medium(12.), FG)
        .size()
        .x
        + 15.)
        .max(31.)
}

fn key(ui: &Ui, at: egui::Pos2, value: &str, orange: bool) {
    let area = rect(
        ui,
        Rect::from_center_size(at, vec2(key_width(ui, value), 23.)),
    );
    let (fill, edge, color) = if orange {
        (
            Color32::from_white_alpha(66),
            Color32::from_white_alpha(100),
            Color32::from_gray(24),
        )
    } else {
        (SURFACE, OUTLINE, FG)
    };
    box_at(ui, area, 5, fill, edge);
    center(ui, at, value, medium(12.), color);
}

fn primary(
    ui: &mut Ui,
    area: Rect,
    shortcut: &str,
    armed: bool,
    pending: bool,
    saved: Option<Instant>,
) -> bool {
    let elapsed = saved.map(|t| t.elapsed().as_secs_f32()).unwrap_or(4.);
    let success = elapsed < 1.3;
    let cooldown = elapsed < crate::lobby::COOLDOWN.as_secs_f32();
    let enabled = armed && !pending && !cooldown;
    let hit = ui.interact(
        area,
        ui.id().with("group-clip"),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let title = if !armed {
        "Clip for everyone"
    } else if pending {
        "Requesting…"
    } else if success {
        "Requested"
    } else if cooldown {
        "Please wait…"
    } else {
        "Clip for everyone"
    };
    hit.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            enabled,
            format!("{title}, {shortcut}"),
        )
    });
    let hover = tween(ui, hit.id.with("hover"), enabled && hit.hovered());
    let press = press_feedback(ui, &hit);
    let active = tween(ui, hit.id.with("active"), armed);
    let hot = mix(ACCENT, Color32::from_rgb(255, 154, 90), hover);
    let fill = mix(
        SURFACE,
        mix(hot, Color32::from_rgb(206, 93, 26), press),
        active,
    );
    let fg = mix(QUIET, Color32::from_gray(20), active);
    box_at(ui, area, 7, fill, fill);
    rim(ui, area, Color32::from_white_alpha((active * 50.) as u8));
    focus(ui, area, hit.has_focus());
    let width = key_width(ui, shortcut);
    let cy = area.center().y + press * hair(ui);
    let has_key = area.width() >= width + 191.;
    let right = area.right() - if has_key { width + 17. } else { 0. };
    let label_width = ui
        .painter()
        .layout_no_wrap(title.into(), strong(14.), fg)
        .size()
        .x;
    let tx = (area.left() + right - label_width + 25.) / 2.;
    let point = pos2(tx - 17., cy);
    if pending && armed {
        ui.put(
            Rect::from_center_size(point, vec2(18., 18.)),
            egui::Spinner::new().size(16.).color(fg),
        );
    } else {
        icon(
            ui,
            if success && armed {
                Glyph::Check
            } else {
                Glyph::Scissors
            },
            point,
            17.,
            fg,
        );
    }
    label(ui, tx, cy, title, strong(14.), fg);
    if has_key {
        key(
            ui,
            pos2(area.right() - width / 2. - 12., cy),
            shortcut,
            armed,
        );
    }
    if cooldown {
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f32(if success {
                1.31 - elapsed
            } else {
                3.01 - elapsed
            }));
    }
    enabled
        && hit
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
}

fn invite(ui: &mut Ui, area: Rect, room: &Welcome, copied: &mut Option<Instant>) -> bool {
    let x = area.left();
    let y = area.top();
    let available = !room.code.is_empty();
    let age = copied
        .map(|time| time.elapsed().as_secs_f32())
        .unwrap_or(3.);
    let done = age < 1.6;
    if done {
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f32(1.61 - age));
    }
    let flash = tween(ui, ui.id().with("copied"), done);
    label(ui, x, y + 12., "Lobby code", medium(14.), SECONDARY);
    let mut full = false;
    if available {
        let title = ui
            .painter()
            .layout_no_wrap(room.code.clone(), strong(31.), ACCENT);
        let width = (title.size().x + 49.).min(area.width() + 6.);
        let zone = r(x - 6., y + 26., width, 46.);
        let hit = ui
            .interact(zone, ui.id().with("code-copy"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        hit.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                true,
                format!("Copy code {}", room.code),
            )
        });
        let hover = tween(ui, hit.id, hit.hovered());
        ui.painter()
            .rect_filled(zone, 6, Color32::from_white_alpha((hover * 8.) as u8));
        focus(ui, zone, hit.has_focus());
        let cy = zone.center().y;
        label(
            ui,
            x,
            cy,
            &room.code,
            strong(31.),
            mix(ACCENT, Color32::from_rgb(255, 165, 99), hover),
        );
        icon(
            ui,
            if done { Glyph::Check } else { Glyph::Copy },
            pos2(zone.right() - 18., cy),
            17.,
            mix(mix(SECONDARY, FG, hover), GREEN, flash),
        );
        if done {
            label(
                ui,
                area.right() - 53.,
                y + 12.,
                "Copied",
                medium(13.),
                GREEN.gamma_multiply(flash),
            );
        }
        if hit.on_hover_text("Copy lobby code").clicked() {
            ui.ctx().copy_text(room.code.clone());
            *copied = Some(Instant::now());
            ui.ctx().request_repaint();
        }
    } else {
        label(ui, x, y + 48., "Use the full invite", strong(19.), FG);
    }
    if style::action(
        ui,
        r(x, y + 82., area.width().min(176.), 36.),
        "Copy full invite",
        Normal,
        Some(Glyph::Clipboard),
    ) {
        ui.ctx().copy_text(room.invite.clone());
        full = true;
    }
    full
}

fn member_name(ui: &mut Ui, row: Rect, m: &shortroom::Member, me: bool, opacity: f32) {
    let x = row.left() + 27.;
    let cy = row.center().y;
    let host = m.slot == HOST_SLOT;
    let budget = row.width() - 37. - if me { 47. } else { 0. } - if host { 26. } else { 0. };
    let mut job = egui::text::LayoutJob::simple_singleline(
        m.name.clone(),
        medium(15.),
        FG.gamma_multiply(opacity),
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(budget.max(1.));
    let g = ui.painter().layout_job(job);
    let mut end = x + g.size().x;
    let truncated = g.elided;
    ui.painter()
        .galley(snap(ui, pos2(x, cy - g.size().y / 2.)), g, FG);
    if truncated {
        ui.interact(
            r(x, cy - 15., end - x, 30.),
            ui.id().with("full-name"),
            Sense::hover(),
        )
        .on_hover_text(&m.name);
    }
    let dot = pos2(row.left() + 11., cy);
    ui.painter()
        .circle_filled(snap(ui, dot), 3.6, GREEN.gamma_multiply(opacity));
    ui.interact(
        Rect::from_center_size(dot, vec2(16., 22.)),
        ui.id().with("status"),
        Sense::hover(),
    )
    .on_hover_text("Connected");
    if host {
        let at = pos2(end + 17., cy);
        icon(ui, Glyph::Crown, at, 17., ACCENT.gamma_multiply(opacity));
        ui.interact(
            Rect::from_center_size(at, vec2(21., 24.)),
            ui.id().with("host"),
            Sense::hover(),
        )
        .on_hover_text("Host");
        end += 26.;
    }
    if me {
        label(
            ui,
            end + 7.,
            cy,
            "(You)",
            font(14.),
            QUIET.gamma_multiply(opacity),
        );
    }
}

fn recorder_status(ui: &mut Ui, zone: Rect, report: Option<Report>, me: bool, opacity: f32) {
    let y = zone.center().y;
    let x = zone.left();
    let Some(report) = report else {
        label(
            ui,
            x + 28.,
            y,
            "Unavailable",
            font(13.),
            QUIET.gamma_multiply(opacity),
        );
        ui.interact(zone, ui.id().with("no-report"), Sense::hover())
            .on_hover_text("This player hasn’t reported a recorder status.");
        return;
    };
    let status = status::Indicator::from_report(report);
    let color = match report.activity {
        Activity::Ready => GREEN,
        Activity::Disabled => ACCENT,
        Activity::Paused | Activity::Missing | Activity::Unknown => QUIET,
        _ => SECONDARY,
    };
    ui.scope(|ui| {
        ui.multiply_opacity(opacity);
        logo(ui, report.app, pos2(x + 9., y), 16.);
        label(ui, x + 28., y, status.label, font(13.), color);
    });
    let text = if me {
        format!("{}\n{}", report.app.name(), status.help)
    } else {
        format!(
            "{} · Reported by this player\n{}",
            report.app.name(),
            status.help
        )
    };
    ui.interact(zone, ui.id().with("row-recorder"), Sense::hover())
        .on_hover_text(text);
}

fn actions_menu(ui: &mut Ui, at: egui::Pos2, slot: u8) -> (bool, bool) {
    let show = egui::Area::new(ui.id().with(("member-actions", slot)))
        .order(egui::Order::Foreground)
        .fixed_pos(at)
        .fade_in(false)
        .movable(false)
        .show(ui.ctx(), |ui| {
            let bounds = Rect::from_min_size(ui.min_rect().min, vec2(158., 48.));
            ui.set_min_size(bounds.size());
            lift(ui, bounds, 8);
            box_at(ui, bounds, 8, SURFACE, OUTLINE);
            let area = bounds.shrink(5.);
            let hit = ui
                .interact(area, ui.id().with("kick"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            hit.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Kick player")
            });
            let hover = tween(ui, hit.id, hit.hovered() || hit.has_focus());
            let fg = mix(ERROR, Color32::from_rgb(255, 152, 152), hover);
            ui.painter()
                .rect_filled(area, 5, mix(SURFACE, Color32::from_rgb(72, 35, 39), hover));
            icon(
                ui,
                Glyph::Remove,
                pos2(area.left() + 21., area.center().y),
                17.,
                fg,
            );
            label(
                ui,
                area.left() + 40.,
                area.center().y,
                "Kick player",
                medium(14.),
                fg,
            );
            hit.clicked()
        });
    (
        show.inner,
        show.response.clicked_elsewhere() || ui.input(|i| i.key_pressed(egui::Key::Escape)),
    )
}

fn waiting(ui: &mut Ui, bounds: Rect, locked: bool, has_code: bool) {
    let x = bounds.left() + 6.;
    let y = bounds.top() + 36.;
    let w = (bounds.width() - 22.).min(427.);
    line(ui, bounds.left(), bounds.right(), bounds.top());
    label(
        ui,
        x,
        y,
        if locked {
            "Lobby locked"
        } else {
            "Waiting for friends"
        },
        strong(18.),
        FG,
    );
    let hint = if locked {
        "Unlock the lobby so friends can join with your invite."
    } else if has_code {
        "Click your lobby code to copy it, then send it to a friend. They can join from Play together."
    } else {
        "Share the full invite. Your friends can paste it directly into the lobby code boxes."
    };
    paragraph(ui, x, y + 24., w, hint, SECONDARY);
    if locked {
        return;
    }
    if has_code {
        label(ui, x, y + 92., "On their PC", medium(14.), SECONDARY);
        key(ui, pos2(x + 124., y + 92.), "Ctrl + V", false);
        icon(ui, Glyph::Right, pos2(x + 171., y + 92.), 15., QUIET);
        key(ui, pos2(x + 213., y + 92.), "Enter", false);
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
        let top = b.top()
            + if wide {
                ((b.height() - 564.) * 0.5).max(0.) + 26.
            } else {
                18.
            };
        let footer = b.bottom() - if b.width() < 645. { 132. } else { 84. };
        let left = r(
            b.left(),
            top,
            if wide {
                (b.width() * 0.38).min(368.)
            } else {
                b.width()
            },
            if wide {
                (footer - top - 75.).clamp(370., 404.)
            } else {
                178.
            },
        );
        let right = b.right();
        frame(ui, left, PANEL, EDGE);
        if wide {
            let top_band = Rect::from_min_max(
                left.min + vec2(hair(ui), hair(ui)),
                pos2(left.right() - hair(ui), left.top() + 163.),
            );
            ui.painter().rect_filled(
                rect(ui, top_band),
                egui::CornerRadius {
                    nw: 7,
                    ne: 7,
                    sw: 0,
                    se: 0,
                },
                Color32::from_rgb(22, 22, 25),
            );
            line(ui, top_band.left(), top_band.right(), top_band.bottom());
        } else {
            let split = left.left() + 220.;
            ui.painter().vline(
                split,
                left.top() + 18. ..=left.bottom() - 18.,
                Stroke::new(hair(ui), EDGE),
            );
        }
        let pad = if b.width() < 620. { 17. } else { 23. };
        let x = left.left() + pad;
        let y = left.top() + 22.;
        if invite(
            ui,
            r(
                x,
                y,
                if wide { left.width() - 2. * pad } else { 201. },
                115.,
            ),
            room,
            &mut self.copied,
        ) {
            self.feedback = Some(Instant::now());
            self.message = Some(("Full invite copied. Share it privately.".into(), false));
        }
        let sx = if wide { x } else { x + 221. };
        let sy = if wide { y + 170. } else { y + 4. };
        let end = left.right() - pad;
        if let Some(app) = self.settings.recorder {
            logo(ui, app, pos2(sx + 18., sy + 18.), 32.);
            label(ui, sx + 48., sy + 6., app.name(), medium(15.), FG);
            let indicator = self.indicator(app);
            indicator.draw(ui, sx + 48., sy + 29., SECONDARY);
            indicator.explain(ui, r(sx, sy - 7., end - sx, 51.));
        }
        let gy = if wide { left.bottom() - 91. } else { sy + 72. };
        if wide {
            line(ui, sx, end, sy + 59.);
        }
        let key_w = key_width(ui, &self.settings.group);
        let short = end - sx - key_w < 127.;
        label(
            ui,
            sx,
            gy,
            if short { "Shortcut" } else { "Group shortcut" },
            font(14.),
            SECONDARY,
        );
        key(ui, pos2(end - key_w / 2., gy), &self.settings.group, false);
        let auto_confirm =
            self.ask_auto && room.members.len() > 1 && clips.folder.is_some() && armed;
        let sharing = if auto_confirm {
            "Review"
        } else if clips.automatic {
            "Automatic"
        } else {
            "Manual"
        };
        let row = r(
            sx - 8.,
            gy + if wide { 28. } else { 21. },
            end - sx + 16.,
            38.,
        );
        let mode = ui
            .interact(row, ui.id().with("sharing"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        mode.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                true,
                format!("Clip sharing, {sharing}"),
            )
        });
        let hover = tween(ui, mode.id, mode.hovered());
        ui.painter()
            .rect_filled(row, 6, Color32::from_white_alpha((hover * 11.) as u8));
        focus(ui, row, mode.has_focus());
        label(ui, sx, row.center().y, "Sharing", font(14.), SECONDARY);
        let tint = if auto_confirm || clips.automatic {
            ACCENT
        } else {
            FG
        };
        let len = ui
            .painter()
            .layout_no_wrap(sharing.into(), medium(14.), tint)
            .size()
            .x;
        label(
            ui,
            end - len - 22.,
            row.center().y,
            sharing,
            medium(14.),
            tint,
        );
        icon(
            ui,
            Glyph::Right,
            pos2(end - 7., row.center().y),
            15.,
            mix(SECONDARY, FG, hover),
        );
        let open = mode
            .on_hover_text("Change sharing for this lobby")
            .clicked();

        let list_x = if wide { left.right() + 40. } else { b.left() };
        let list_y = if wide {
            left.top()
        } else {
            left.bottom() + 16.
        };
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
                r(right - 136., list_y + 2., 136., 38.),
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
        if !host && self.locked {
            icon(
                ui,
                Glyph::Lock,
                pos2(right - 115., list_y + 20.),
                16.,
                QUIET,
            );
            label(
                ui,
                right - 98.,
                list_y + 20.,
                "Lobby locked",
                medium(14.),
                SECONDARY,
            );
        }
        line(ui, list_x, right, list_y + 55.);
        let count = room.members.len();
        let pitch = ((footer - 69. - list_y - 58.) / count.max(1) as f32).clamp(38., 52.);
        let t = self.roster.progress(ui);
        let local_report = self.settings.recorder.map(|app| self.report(app, armed));
        let mut at = None;
        let mut changed = false;
        for (i, m) in room.members.iter().enumerate() {
            let old = self
                .roster
                .before
                .iter()
                .position(|(slot, name)| m.slot == *slot && m.name == *name);
            let cy = list_y
                + 58.
                + (i as f32 + 0.5) * pitch
                + old.map_or(4., |j| (j as f32 - i as f32) * pitch) * (1. - t);
            let allow = host && m.slot != room.me;
            let row = r(list_x, cy - pitch / 2. + 1., right - list_x, pitch - 2.);
            ui.push_id(("player", m.slot), |ui| {
                let hovered = ui.rect_contains_pointer(row) || self.removing == Some(m.slot);
                let a = tween(ui, ui.id().with("hover"), hovered);
                ui.painter().rect_filled(row, 6, mix(BASE, PANEL, a));
                let mut name = row;
                let me = m.slot == room.me;
                let opacity = if old.is_some() { 1. } else { t };
                let start = right - if host { 188. } else { 149. };
                name.max.x = start - 8.;
                member_name(ui, name, m, me, opacity);
                let report = if me {
                    local_report
                } else {
                    self.session.as_ref().and_then(|s| s.reports.get(m))
                };
                recorder_status(ui, r(start, cy - 16., 144., 32.), report, me, opacity);
                if allow {
                    if mini(
                        ui,
                        r(right - 36., cy - 16., 32., 32.),
                        &format!("Actions for {}", m.name),
                        Glyph::More,
                    ) {
                        self.removing = if self.removing == Some(m.slot) {
                            None
                        } else {
                            Some(m.slot)
                        };
                        changed = true;
                        ui.ctx().request_repaint();
                    }
                    if self.removing == Some(m.slot) {
                        at = Some((
                            pos2(
                                right - 158.,
                                if cy + 72. < footer {
                                    cy + 17.
                                } else {
                                    cy - 65.
                                },
                            ),
                            m,
                        ));
                    }
                }
            });
        }
        if let Some((point, member)) = at {
            let (kick, outside) = actions_menu(ui, point, member.slot);
            if kick {
                action = Some(Action::Remove(member.slot, member.peer.clone()));
                self.removing = None;
            } else if outside && !changed {
                self.removing = None;
            }
        }
        if count == 1 {
            waiting(
                ui,
                r(list_x, list_y + 118., right - list_x, 218.),
                self.locked,
                !room.code.is_empty(),
            );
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
        } else if auto_confirm {
            (
                "Review the players in Clips before starting automatic sharing.",
                false,
            )
        } else if !clips.message.is_empty() {
            (clips.message.as_str(), false)
        } else if clips.automatic {
            ("Automatic sharing is on for these players.", false)
        } else {
            (
                "Anyone can request a clip. Open Clips to review yours before sharing.",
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
            pos2(b.left() + 9., footer - 39.),
            17.,
            color,
        );
        paragraph(
            ui,
            b.left() + 26.,
            footer - 49.,
            b.width() - 26.,
            notice,
            color,
        );

        line(ui, b.left(), right, footer);
        let small = b.width() < 645.;
        let cy = footer + if small { 72. } else { 20. };
        let key_w = key_width(ui, &self.settings.group);
        let primary_w = (198. + key_w)
            .min(b.width() - if small { 251. } else { 405. })
            .max(186.);
        let pause_x = right - primary_w - 121.;
        let clip_w = if small { 105. } else { 121. };
        let leave = style::action(
            ui,
            r(
                b.left() - 10.,
                footer + if small { 10. } else { 20. },
                140.,
                44.,
            ),
            if host { "End lobby" } else { "Leave lobby" },
            Danger,
            Some(Glyph::Exit),
        );
        let clips_title = if clips.queued > 0 {
            format!("Clips ({})", clips.queued)
        } else {
            "Clips".to_string()
        };
        let open_clips = style::action(
            ui,
            r(pause_x - 12. - clip_w, cy, clip_w, 44.),
            &clips_title,
            Normal,
            Some(Glyph::Clips),
        );
        if style::action(
            ui,
            r(pause_x, cy, 109., 44.),
            if armed { "Pause" } else { "Resume" },
            Normal,
            Some(if armed { Glyph::Pause } else { Glyph::Play }),
        ) {
            if let Some(s) = &self.session {
                s.set_armed(!armed);
            }
            if let Some(tray) = &self.tray {
                tray.update(if armed {
                    "ClipSync • Paused"
                } else {
                    "ClipSync • In lobby"
                });
            }
            self.pending = None;
            self.message = None;
            ui.ctx().request_repaint();
        }
        if self
            .pending
            .is_some_and(|p| p.elapsed() > Duration::from_secs(3))
        {
            self.pending = None;
        }
        if primary(
            ui,
            r(right - primary_w, cy, primary_w, 44.),
            &self.settings.group,
            armed,
            self.pending.is_some(),
            self.saved,
        ) {
            action = Some(Action::Clip);
            self.pending = Some(Instant::now());
            ui.ctx().request_repaint();
        }
        if let Some(a) = action
            && let Some(s) = &self.session
            && let Err(e) = s.command(a)
        {
            self.pending = None;
            self.error(e);
        }
        if leave {
            self.leave();
        } else if open || open_clips {
            self.removing = None;
            self.go(Page::Clips);
        }
    }
}
