use super::*;

impl ClipSync {
    pub(super) fn choose(&mut self, ui: &mut Ui, b: Rect) {
        let x = b.left();
        let top = b.top();
        let w = b.width();
        let cols = if w >= 742. { 3 } else { 2 };
        let gap = 12.;
        let tile_w = (w - (cols - 1) as f32 * gap) / cols as f32;
        // Keep the step indicator visible above a compact three-row grid.
        let tile_h = if cols == 2 {
            ((b.height() - 330.) / 3.).clamp(84., 108.)
        } else {
            ((b.height() - 200.) / 4.).clamp(84., 108.)
        };
        let footer = b.bottom() - 84.;
        let grid_y = footer - 36. - (tile_h + gap) * (6 / cols) as f32 + gap;
        let scan_y = grid_y - 32.;
        let center_y = (top + scan_y) / 2. - 4.;
        let stage = r(x, top, w, scan_y - top);
        if w >= 660. {
            let width = (w - if w >= 865. { 358. } else { 317. }).min(700.);
            let area = r(
                b.right() - width + 22.,
                top + 12.,
                width,
                scan_y - top - 35.,
            );
            light(
                ui,
                stage.expand2(vec2(48., 0.)),
                area.center(),
                vec2(width * 0.55, area.height() * 0.56),
                Color32::from_rgba_unmultiplied(226, 101, 32, 28),
            );
            self.film.draw(ui, area);
        }
        let large = w >= 865.;
        let first = self.previous.is_none();
        if first {
            steps(ui, x, center_y - 56., 1);
        }
        let title_y = center_y - if first { 11. } else { 27. };
        heading(
            ui,
            x,
            title_y,
            "Choose your recorder",
            if large { 34. } else { 29. },
        );
        paragraph(
            ui,
            x,
            title_y + 26.,
            if large { 333. } else { 298. },
            "One shortcut saves the moment from every player’s point of view.",
            SECONDARY,
        );
        let count = self
            .detected
            .iter()
            .filter(|s| **s != Status::Missing)
            .count();
        let scanned = self.discovery.recent(ui.ctx());
        let info = if self.discovery.failed {
            "Scan failed. Choose an app or try again.".to_owned()
        } else {
            match count {
                0 => "Select a recorder manually".into(),
                1 => "1 app detected".into(),
                n => format!("{n} apps detected"),
            }
        };
        label(
            ui,
            x,
            scan_y,
            info,
            medium(14.),
            if self.discovery.failed {
                ERROR
            } else {
                SECONDARY
            },
        );
        if action(
            ui,
            r(b.right() - 120., scan_y - 18., 130., 36.),
            if scanned { "Scanned" } else { "Scan again" },
            Text,
            Some(if scanned {
                Glyph::Check
            } else {
                Glyph::Refresh
            }),
        ) {
            self.replay = None;
            self.discovery.refresh(ui.ctx(), true);
        }

        for (i, app) in APPS.into_iter().enumerate() {
            let tile = rect(
                ui,
                r(
                    x + (i % cols) as f32 * (tile_w + gap),
                    grid_y + (i / cols) as f32 * (tile_h + gap),
                    tile_w,
                    tile_h,
                ),
            );
            let hit = ui
                .interact(tile, ui.id().with(("recorder", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if hit.clicked() {
                if self.settings.recorder != Some(app) {
                    self.replay = None;
                }
                self.settings.select(app);
                ui.ctx().request_repaint();
            }
            let selected = self.settings.recorder == Some(app);
            let name = match app {
                Recorder::Other => "Custom hotkey",
                Recorder::Moments => "SteelSeries GG",
                Recorder::Nvidia if tile_w < 270. => "ShadowPlay",
                _ => app.name(),
            };
            let status = self.indicator(app);
            let info = status.label;
            hit.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::RadioButton,
                    true,
                    selected,
                    format!("{name}, {info}"),
                )
            });
            let hover = tween(ui, hit.id.with("hover"), hit.hovered());
            let on = tween(ui, hit.id.with("selected"), selected);
            let pressed = press_feedback(ui, &hit);
            let running = !self.discovery.failed && self.detected[i] == Status::Running;
            let live = tween(ui, hit.id.with("running"), running);
            let surface = mix(
                mix(mix(PANEL, SURFACE, live), HOVER, hover),
                ACCENT,
                0.022 * on,
            );
            let edge = mix(
                mix(mix(EDGE, OUTLINE, live * 0.68), QUIET, hover * 0.55),
                ACCENT,
                on,
            );
            let stroke = hair(ui)
                * (1.
                    + if ui.ctx().pixels_per_point() >= 1.2 {
                        on
                    } else {
                        0.
                    });
            lift(ui, tile, 9);
            ui.painter().rect(
                tile,
                9,
                mix(surface, OUTLINE, pressed * 0.42),
                Stroke::new(stroke, edge),
                egui::StrokeKind::Inside,
            );
            light(
                ui,
                tile.shrink(3.),
                pos2(tile.center().x, tile.top()),
                vec2(tile_w * 0.78, tile_h * 0.95),
                Color32::from_white_alpha(5),
            );
            rim(
                ui,
                tile,
                Color32::from_white_alpha(((14. + live * 7. + hover * 15.) * (1. - on)) as u8),
            );
            focus(ui, tile, hit.has_focus());
            let small = tile_w < 250.;
            let cy = tile.center().y;
            let tx = tile.left() + if small { 66. } else { 84. };
            let logo_x = tile.left() + if small { 34. } else { 43. };
            let brand = match app {
                Recorder::Nvidia => [136, 203, 21],
                Recorder::Discord => [96, 111, 255],
                _ => [239, 239, 239],
            };
            light(
                ui,
                tile.shrink(4.),
                pos2(logo_x, cy),
                vec2(42., tile_h * 0.49),
                Color32::from_rgba_unmultiplied(
                    brand[0],
                    brand[1],
                    brand[2],
                    (live * 8. * (1. - on * 0.75)) as u8,
                ),
            );
            logo(ui, app, pos2(logo_x, cy), if small { 35. } else { 42. });
            label(
                ui,
                tx,
                cy - 11.,
                name,
                strong(if tile_w < 270. { 14. } else { 16. }),
                mix(Color32::from_gray(220), FG, live.max(hover).max(on)),
            );
            status.draw(ui, tx, cy + 13., mix(QUIET, Color32::from_gray(199), live));
            hit.on_hover_text(status.help);
            if on > 0. {
                let p = pos2(tile.right() - 16., tile.top() + 16.);
                ui.painter()
                    .circle_filled(p, 6. + 1.5 * on, ACCENT.gamma_multiply(on));
                icon(ui, Glyph::Check, p, 11.5, BASE.gamma_multiply(on));
            }
        }
        line(ui, x, b.right(), footer);
        let mid = footer + 42.;
        if self.previous.is_some() {
            if action(
                ui,
                r(x - 10., mid - 22., 92., 44.),
                "Back",
                Text,
                Some(Glyph::Left),
            ) || ui.input(|i| i.key_pressed(egui::Key::Escape))
            {
                self.revert_recorder();
                return;
            }
        } else {
            icon(ui, Glyph::Lock, pos2(x + 8., mid), 16., QUIET);
            label(
                ui,
                x + 25.,
                mid,
                "Clips stay local until you share them",
                font(13.),
                SECONDARY,
            );
        }
        let valid = self.settings.recorder.is_some();
        if action_hint(
            ui,
            r(b.right() - 153., mid - 22., 153., 44.),
            "Continue",
            if valid { Primary } else { Disabled },
            Some(Glyph::Right),
            "Choose a recorder to continue.",
        ) {
            self.go(Page::Setup);
        }
    }
}
