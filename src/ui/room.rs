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
            Color32::from_rgb(255, 154, 89),
            Color32::from_rgb(162, 77, 21),
            Color32::from_gray(20),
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
    let wait = crate::lobby::COOLDOWN.as_secs_f32();
    let elapsed = saved.map(|t| t.elapsed().as_secs_f32()).unwrap_or(wait);
    let success = elapsed < 1.3;
    let cooldown = elapsed < wait;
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
    let fg = action_ink(fill);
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
        // Keep the arc visible at every phase, including reduced motion.
        let phase = if motion(ui) {
            ui.ctx().request_repaint();
            ui.input(|i| (i.time * 5.) as f32)
        } else {
            0.
        };
        let arc = (0..=24)
            .map(|i| point + egui::Vec2::angled(phase + i as f32 * 0.19) * 6.5)
            .collect();
        ui.painter()
            .add(egui::Shape::line(arc, Stroke::new(1.8_f32, fg)));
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
        ui.scope(|ui| {
            if !armed {
                ui.multiply_opacity(0.7);
            }
            key(
                ui,
                pos2(area.right() - width / 2. - 12., cy),
                shortcut,
                armed,
            );
        });
    }
    if cooldown {
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f32(if success {
                1.31 - elapsed
            } else {
                wait + 0.01 - elapsed
            }));
    }
    if !armed {
        hit.on_hover_text("Resume clipping to request a clip.");
        false
    } else {
        enabled
            && hit
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
    }
}

const INVITE_COPIED: &str = "Full invite copied. Share it privately.";

fn invite(
    ui: &mut Ui,
    area: Rect,
    room: &Welcome,
    copied: &mut Option<Instant>,
    full_copied: bool,
) -> bool {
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
        // A code of six wide letters still needs room for its copy affordance.
        let scale = ((area.width() - 43.) / title.size().x).min(1.);
        let width = title.size().x * scale + 49.;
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
            strong(31. * scale),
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
        label(ui, x, y + 48., "Full invite only", strong(19.), FG);
    }
    if style::action(
        ui,
        r(x, y + 82., area.width().min(176.), 36.),
        "Copy full invite",
        Normal,
        Some(if full_copied {
            Glyph::Check
        } else {
            Glyph::Clipboard
        }),
    ) {
        ui.ctx().copy_text(room.invite.clone());
        *copied = None;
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

fn recorder_status(ui: &mut Ui, area: Rect, report: Option<Report>, me: bool, opacity: f32) {
    let Some(report) = report else {
        return;
    };
    let indicator = status::Indicator::from_report(report);
    let response = ui.interact(area, ui.id().with("row-recorder"), Sense::hover());
    let hot = tween(ui, response.id, response.hovered());
    ui.painter().rect_filled(
        rect(ui, area),
        6,
        Color32::from_white_alpha((hot * 15.) as u8),
    );
    ui.scope(|ui| {
        ui.multiply_opacity(opacity);
        logo(ui, report.app, area.center(), 20.);
    });
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Image,
            true,
            format!("{}, {}", report.app.name(), indicator.label),
        )
    });
    let mut tip = egui::Tooltip::for_enabled(&response).gap(8.).width(225.);
    tip.popup = tip.popup.align(egui::emath::RectAlign::LEFT).frame(
        egui::Frame::popup(ui.style())
            .inner_margin(10)
            .corner_radius(7),
    );
    tip.show(|ui| {
        let (body, _) = ui.allocate_exact_size(vec2(198., 45.), Sense::hover());
        label(
            ui,
            body.left() + 2.,
            body.top() + 12.,
            report.app.name(),
            strong(14.),
            FG,
        );
        indicator.draw(ui, body.left() + 2., body.top() + 34., SECONDARY);
        if report.activity == Activity::Running || !me {
            ui.add_space(3.);
            let detail = if report.activity == Activity::Running {
                "Clipping hasn’t been verified."
            } else {
                "Reported by this player’s PC."
            };
            ui.label(egui::RichText::new(detail).font(font(12.)).color(SECONDARY));
        }
    });
}
fn actions_menu(
    ui: &mut Ui,
    row: Rect,
    footer: f32,
    member: &shortroom::Member,
    keyboard_open: bool,
) -> (bool, bool) {
    // The popup can cover a different row. Always name the actual target.
    let title = format!("Kick {} & lock lobby", member.name);
    let mut job =
        egui::text::LayoutJob::simple(title.clone(), medium(14.), ERROR, row.width() - 70.);
    job.wrap.break_anywhere = true;
    let text = ui.painter().layout_job(job);
    let size = vec2(
        (text.size().x + 68.).max(142.),
        (text.size().y + 28.).max(48.),
    );
    let y = if row.bottom() + size.y + 8. < footer.min(ui.clip_rect().bottom()) {
        row.bottom() + 2.
    } else {
        row.top() - size.y - 2.
    };
    let show = egui::Area::new(ui.id().with(("member-actions", member.slot, &member.peer)))
        .order(egui::Order::Foreground)
        .fixed_pos(pos2(row.right() - size.x, y))
        .fade_in(false)
        .movable(false)
        .show(ui.ctx(), |ui| {
            let bounds = Rect::from_min_size(ui.min_rect().min, size);
            ui.set_min_size(bounds.size());
            lift(ui, bounds, 8);
            box_at(ui, bounds, 8, SURFACE, OUTLINE);
            let area = bounds.shrink(5.);
            let hit = ui
                .interact(area, ui.id().with("kick"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &title));
            if keyboard_open {
                hit.request_focus();
            }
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
            ui.painter().galley_with_override_text_color(
                snap(
                    ui,
                    pos2(area.left() + 40., area.center().y - text.size().y / 2.),
                ),
                text,
                fg,
            );
            focus(ui, area, hit.has_focus());
            // Holding Enter to open the menu must never also kick the player.
            !keyboard_open
                && hit.clicked()
                && !ui.input(|i| {
                    i.events.iter().any(|e| {
                        matches!(
                            e,
                            egui::Event::Key {
                                key: egui::Key::Enter | egui::Key::Space,
                                repeat: true,
                                pressed: true,
                                ..
                            }
                        )
                    })
                })
        });
    (show.inner, show.response.clicked_elsewhere())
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
        "Unlock the lobby to let friends join."
    } else if has_code {
        "Share your lobby code or full invite with friends."
    } else {
        "Friends can paste the invite to join."
    };
    paragraph(ui, x, y + 22., w, hint, SECONDARY);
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
        let invite_feedback = matches!(&self.message, Some((msg, false)) if msg == INVITE_COPIED);
        let full_copied = invite_feedback
            && self.feedback.is_some_and(|time| {
                let remaining = Duration::from_millis(1600).saturating_sub(time.elapsed());
                if remaining.is_zero() {
                    return false;
                }
                ui.ctx().request_repaint_after(remaining);
                true
            });
        if invite(
            ui,
            r(
                x,
                y,
                if wide {
                    left.width() - 2. * pad
                } else {
                    212. - pad
                },
                115.,
            ),
            room,
            &mut self.copied,
            full_copied,
        ) {
            self.feedback = Some(Instant::now());
            self.message = Some((INVITE_COPIED.into(), false));
            ui.ctx().request_repaint();
        } else if invite_feedback && self.copied.is_some() {
            self.feedback = None;
            self.message = None;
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
        label(ui, sx, gy, "Group clip", font(14.), SECONDARY);
        key(ui, pos2(end - key_w / 2., gy), &self.settings.group, false);
        let auto_confirm =
            self.ask_auto && room.members.len() > 1 && clips.folder.is_some() && armed;
        let sharing = if !armed {
            "Paused"
        } else if auto_confirm {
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
                let start = right - if host { 80. } else { 38. };
                name.max.x = start - 8.;
                member_name(ui, name, m, me, opacity);
                let report = if me {
                    local_report
                } else {
                    self.session.as_ref().and_then(|s| s.reports.get(m))
                };
                recorder_status(ui, r(start, cy - 17., 34., 34.), report, me, opacity);
                if allow {
                    let tip = format!("Actions for {}", m.name);
                    if mini(ui, r(right - 36., cy - 16., 32., 32.), &tip, Glyph::More) {
                        self.removing = if self.removing == Some(m.slot) {
                            None
                        } else {
                            Some(m.slot)
                        };
                        changed = true;
                        ui.ctx().request_repaint();
                    }
                    if self.removing == Some(m.slot) && !ui.clip_rect().contains(row.center()) {
                        self.removing = None;
                    }
                    if self.removing == Some(m.slot) {
                        at = Some((row, m, ui.id().with(tip.as_str())));
                    }
                }
            });
        }
        if let Some((row, member, trigger)) = at {
            let keyboard_open = changed
                && ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space));
            let (kick, outside) = actions_menu(ui, row, footer, member, keyboard_open);
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                ui.memory_mut(|m| m.request_focus(trigger));
                self.removing = None;
            } else if kick && !changed {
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
        } else if !clips.last_delivery.is_empty() {
            (clips.last_delivery.as_str(), false)
        } else if !clips.message.is_empty() {
            (clips.message.as_str(), false)
        } else if clips.queued > 0 {
            ("Open Clips to review pending videos before sharing.", false)
        } else if auto_confirm {
            (
                "Review the players in Clips before starting automatic sharing.",
                false,
            )
        } else if clips.automatic {
            ("Automatic sharing is on for these players.", false)
        } else {
            (
                "Anyone can request a clip. Review yours in Clips before sharing.",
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
                    .is_some_and(|(m, _)| m == INVITE_COPIED)
            {
                Glyph::Success
            } else {
                Glyph::Info
            },
            pos2(b.left() + 9., footer - 39.),
            17.,
            color,
        );
        let notice_area = r(b.left() + 26., footer - 49., b.width() - 26., 42.);
        let mut job =
            egui::text::LayoutJob::simple(notice.into(), font(14.), color, notice_area.width());
        job.sections[0].format.line_height = Some(21.);
        job.wrap.max_rows = 2;
        let text = ui.painter().layout_job(job);
        if text.elided {
            ui.interact(notice_area, ui.id().with("lobby-notice"), Sense::hover())
                .on_hover_text(notice);
        }
        ui.painter().galley(snap(ui, notice_area.min), text, color);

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
        if let Some(start) = self.pending {
            let remaining = Duration::from_secs(3).saturating_sub(start.elapsed());
            if remaining.is_zero() {
                self.pending = None;
            } else {
                ui.ctx().request_repaint_after(remaining);
            }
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
