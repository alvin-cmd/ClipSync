use super::*;

pub(super) struct Scale {
    pub factor: f64,
    start: i64,
    anchor: Option<(f32, i64)>,
    pub samples: Option<(Span, Instant)>,
    pub requested: Option<Span>,
}

impl Default for Scale {
    fn default() -> Self {
        Self {
            factor: 1.,
            start: 0,
            anchor: None,
            samples: None,
            requested: None,
        }
    }
}

impl Scale {
    pub fn window(&self, duration: i64) -> Span {
        let length = ((duration as f64 / self.factor).round() as i64).clamp(1, duration);
        let start = self.start.clamp(0, duration - length);
        start..start + length
    }

    fn max_zoom(duration: i64) -> f64 {
        (duration as f64 / (2 * MIN) as f64).clamp(1., 512.)
    }

    fn zoom(&mut self, ratio: f64, pivot: f64, duration: i64) {
        let old = self.window(duration);
        let pivot = pivot.clamp(0., 1.);
        self.factor = (self.factor * ratio).clamp(1., Self::max_zoom(duration));
        if self.factor < 1.001 {
            self.factor = 1.;
        }
        let length = (duration as f64 / self.factor).round() as i64;
        self.start = (old.start + ((old.end - old.start - length) as f64 * pivot).round() as i64)
            .clamp(0, duration - length);
    }

    pub fn follow(&mut self, time: i64, duration: i64) {
        let view = self.window(duration);
        if time < view.start || time > view.end {
            let width = view.end - view.start;
            self.start = (time - width / 6).clamp(0, duration - width);
        }
    }

    pub fn wheel(&mut self, ui: &Ui, tracks: Rect, duration: i64) {
        self.factor = self.factor.min(Self::max_zoom(duration));
        self.start = self.window(duration).start;
        if !ui.is_enabled() || egui::Popup::is_any_open(ui.ctx()) {
            return;
        }
        let Some(cursor) = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|p| tracks.contains(*p) && ui.clip_rect().contains(*p))
        else {
            return;
        };
        let fraction = ((cursor.x - tracks.left()) / tracks.width()) as f64;
        ui.input_mut(|input| {
            for event in &input.events {
                if let egui::Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                } = event
                    && modifiers.ctrl
                {
                    let step = match unit {
                        egui::MouseWheelUnit::Point => delta.y / 48.,
                        egui::MouseWheelUnit::Line => delta.y,
                        egui::MouseWheelUnit::Page => delta.y * 3.,
                    };
                    self.zoom(
                        1.32_f64.powf(step.clamp(-6., 6.) as f64),
                        fraction,
                        duration,
                    );
                    input.smooth_scroll_delta = egui::Vec2::ZERO;
                }
            }
        });
    }

    pub fn controls(&mut self, ui: &mut Ui, area: Rect, pos: i64, duration: i64) {
        let end = area.right();
        let y = area.top();
        let view = self.window(duration);
        let pivot = if view.contains(&pos) {
            (pos - view.start) as f64 / (view.end - view.start) as f64
        } else {
            0.5
        };
        if paint::tool(
            ui,
            r(end - 112., y, 30., 34.),
            "Zoom out (Ctrl + scroll)",
            Glyph::Minus,
            false,
            self.factor > 1.,
        ) {
            self.zoom(1. / 1.5, pivot, duration);
        }
        let mid = r(end - 82., y, 52., 34.);
        let hit = ui
            .interact(mid, ui.id().with("fit"), Sense::click())
            .on_hover_text("Fit entire clip (0)")
            .on_hover_cursor(CursorIcon::PointingHand);
        hit.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Fit entire clip")
        });
        if hit.hovered() {
            ui.painter().rect_filled(mid, 5, HOVER);
        }
        let text = if self.factor >= 10. || self.factor == 1. {
            format!("{:.0}×", self.factor)
        } else {
            format!("{:.1}×", self.factor)
        };
        center(
            ui,
            mid.center(),
            text,
            medium(12.),
            if self.factor > 1. { ACCENT } else { SECONDARY },
        );
        focus(ui, mid, hit.has_focus());
        if hit.clicked()
            || ui.is_enabled()
                && !egui::Popup::is_any_open(ui.ctx())
                && ui.input(|i| i.key_pressed(Key::Num0))
        {
            self.factor = 1.;
            self.start = 0;
        }
        if paint::tool(
            ui,
            r(end - 30., y, 30., 34.),
            "Zoom in (Ctrl + scroll)",
            Glyph::Plus,
            false,
            self.factor < Self::max_zoom(duration),
        ) {
            self.zoom(1.5, pivot, duration);
        }
    }

    pub fn scrollbar(&mut self, ui: &Ui, area: Rect, duration: i64) {
        if self.factor <= 1. {
            self.anchor = None;
            return;
        }
        let view = self.window(duration);
        let length = view.end - view.start;
        let width = (area.width() / self.factor as f32).max(23.);
        let extent = (duration - length).max(1);
        let run = area.width() - width;
        let left = area.left() + run * (view.start as f64 / extent as f64) as f32;
        let hit = ui.interact(area, ui.id().with("pan"), Sense::click_and_drag());
        hit.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Slider, true, "Pan timeline")
        });
        if let Some(p) = hit.interact_pointer_pos()
            && (hit.is_pointer_button_down_on() || hit.clicked() || hit.dragged())
        {
            let (origin, start) = *self.anchor.get_or_insert_with(|| {
                if (left..=left + width).contains(&p.x) {
                    (p.x, view.start)
                } else {
                    (area.left() + width / 2., 0)
                }
            });
            self.start = (start
                + ((p.x - origin) as f64 * extent as f64 / run as f64).round() as i64)
                .clamp(0, extent);
            ui.ctx().request_repaint();
        } else {
            self.anchor = None;
        }
        let cy = area.center().y;
        ui.painter()
            .rect_filled(r(area.left(), cy - 2., area.width(), 4.), 2, SURFACE);
        ui.painter().rect_filled(
            r(left, cy - 3., width, 6.),
            3,
            if hit.hovered() || hit.dragged() {
                SECONDARY
            } else {
                INPUT_EDGE
            },
        );
        let cursor = if hit.dragged() {
            CursorIcon::Grabbing
        } else {
            CursorIcon::Grab
        };
        hit.on_hover_cursor(cursor);
    }

    // Re-sample only after the viewport settles. Zooming and panning stay
    // responsive while Windows decodes a fresh visible filmstrip.
    pub fn update_samples(&mut self, ctx: &Context, span: &Span, player: &Player, duration: i64) {
        if self.requested.as_ref() == Some(span)
            || self.requested.is_none() && *span == (0..duration)
        {
            return;
        }
        if self
            .samples
            .as_ref()
            .is_none_or(|(target, _)| target != span)
        {
            self.samples = Some((span.clone(), Instant::now()));
        }
        let wait = Duration::from_millis(130);
        let elapsed = self.samples.as_ref().unwrap().1.elapsed();
        if elapsed >= wait {
            self.requested = Some(span.clone());
            player.send(Command::Visible(span.clone()));
            self.samples = None;
        } else {
            ctx.request_repaint_after(wait - elapsed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cursor_anchored_zoom_pan_and_fit() {
        let mut zoom = Scale::default();
        let total = 60 * SECOND;
        zoom.zoom(3., 0.75, total);
        assert_eq!(zoom.window(total), 30 * SECOND..50 * SECOND);
        zoom.zoom(2., 0.75, total);
        assert_eq!(zoom.window(total), 375 * MIN..475 * MIN);
        zoom.follow(59 * SECOND, total);
        assert_eq!(zoom.window(total), 50 * SECOND..total);
        zoom.zoom(0.01, 0.2, total);
        assert_eq!(zoom.window(total), 0..total);
    }
}
