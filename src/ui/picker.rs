use super::*;

impl ClipSync {
    pub(super) fn choose(&mut self, ui: &mut Ui, b: Rect) {
        let x = b.left();
        let top = b.top();
        let w = b.width();
        let cols = if w >= 742. { 3 } else { 2 };
        let gap = 12.;
        let tile_w = (w - (cols - 1) as f32 * gap) / cols as f32;
        let tile_h = ((b.height() - 200.) / 4.).clamp(84., 108.);
        let footer = b.bottom() - 84.;
        let grid_y = footer - 36. - (tile_h + gap) * (6 / cols) as f32 + gap;
        let scan_y = grid_y - 32.;
        let center_y = (top + scan_y - 10.) / 2.;
        label(
            ui,
            x,
            center_y - 30.,
            "Choose your recorder",
            strong(if w > 800. { 31. } else { 28. }),
            FG,
        );
        let desc = if w > 830. {
            "One shortcut saves the same moment from\nevery player’s point of view."
        } else {
            "One shortcut saves the same moment\nfrom everyone’s point of view."
        };
        paragraph(ui, x, center_y + 4., 360., desc, SECONDARY);
        if w >= 660. {
            let width = (w - 364.).min((scan_y - top - 10.) * 2.45).min(496.);
            self.film.draw(
                ui,
                r(b.right() - width + 6., top, width, scan_y - top - 12.),
            );
        }
        let count = self
            .detected
            .iter()
            .filter(|s| **s != Status::Missing)
            .count();
        let scanned = self
            .scan
            .is_some_and(|t| t.elapsed() < Duration::from_secs(2));
        if scanned {
            ui.ctx().request_repaint_after(Duration::from_secs(2));
        }
        let info = match count {
            0 => "Select a recorder manually".into(),
            1 => "1 app detected".into(),
            n => format!("{n} apps detected"),
        };
        label(ui, x, scan_y, info, medium(14.), SECONDARY);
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
            self.detected = recorder::detect();
            if self.settings.recorder.is_none()
                && let Some(app) = recorder::single(&self.detected)
            {
                self.settings.select(app);
            }
            self.scan = Some(Instant::now());
            ui.ctx().request_repaint();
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
            let info = match (app, self.detected[i]) {
                (Recorder::Other, _) => "Other recorders",
                (_, Status::Running) => "Running",
                (_, Status::Installed) => "Installed",
                _ => "Not detected",
            };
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
            let pressed = tween(ui, hit.id.with("pressed"), hit.is_pointer_button_down_on());
            let surface = mix(mix(PANEL, HOVER, hover), WARM, on);
            let edge = mix(mix(EDGE, OUTLINE, hover), ACCENT, on);
            let stroke = hair(ui)
                * (1.
                    + if ui.ctx().pixels_per_point() >= 1.2 {
                        on
                    } else {
                        0.
                    });
            ui.painter().rect(
                tile,
                9,
                mix(surface, OUTLINE, pressed * 0.42),
                Stroke::new(stroke, edge),
                egui::StrokeKind::Inside,
            );
            focus(ui, tile, hit.has_focus());
            let small = tile_w < 250.;
            let cy = tile.center().y;
            let tx = tile.left() + if small { 62. } else { 80. };
            logo(
                ui,
                app,
                pos2(tile.left() + if small { 32. } else { 42. }, cy),
                if small { 30. } else { 36. },
            );
            label(
                ui,
                tx,
                cy - 11.,
                name,
                medium(if tile_w < 270. { 14. } else { 15. }),
                FG,
            );
            let running = self.detected[i] == Status::Running;
            if running {
                ui.painter()
                    .circle_filled(snap(ui, pos2(tx + 3., cy + 13.)), 3.3, GREEN);
            }
            label(
                ui,
                tx + if running { 13. } else { 0. },
                cy + 13.,
                info,
                font(13.),
                if running { SECONDARY } else { QUIET },
            );
            if on > 0. {
                let p = pos2(tile.right() - 16., tile.top() + 16.);
                ui.painter()
                    .circle_filled(p, 7.5, ACCENT.gamma_multiply(on));
                icon(ui, Glyph::Check, p, 11.5, BASE.gamma_multiply(on));
            }
        }
        line(ui, x, b.right(), footer);
        let mid = footer + 42.;
        if self.previous.is_some() {
            if button(ui, r(x, mid - 20., 90., 40.), "Cancel", Normal)
                || ui.input(|i| i.key_pressed(egui::Key::Escape))
            {
                self.settings = self.previous.take().unwrap();
                self.port = self.settings.obs_port.to_string();
                self.go(Page::Home);
                return;
            }
        } else {
            icon(ui, Glyph::Lock, pos2(x + 8., mid), 16., QUIET);
            label(
                ui,
                x + 25.,
                mid,
                "Clips stay on your PC",
                font(13.),
                SECONDARY,
            );
        }
        let valid = self.settings.recorder.is_some();
        if action(
            ui,
            r(b.right() - 148., mid - 22., 148., 44.),
            "Continue",
            if valid { Primary } else { Disabled },
            Some(Glyph::Right),
        ) {
            self.scan = None;
            self.go(Page::Setup);
        }
    }
}
