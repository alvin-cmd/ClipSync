use super::*;

pub(super) struct Drag {
    edge: Edge,
    origin: f32,
    time: i64,
}

impl Editor {
    pub(super) fn preview_range(
        &self,
        track: Track,
        index: usize,
        slot: &Span,
        kept: Span,
    ) -> Span {
        if self.track == track
            && self.selected == Some(index)
            && let Some(drag) = &self.trim
        {
            return drag.edge.moved(track, &kept, slot, drag.time);
        }
        kept
    }
}

// Hit areas meet in the middle on tiny pieces. A zoom boundary is not a
// trim handle: only show edges that actually fall inside the viewport.
fn grip(row: Rect, range: &Span, view: &Span, edge: Edge) -> Option<Rect> {
    let time = edge.time(range);
    if time < view.start || time > view.end {
        return None;
    }
    let left = paint::px_at(row, range.start, view);
    let right = paint::px_at(row, range.end, view);
    let width = ((right - left) * 0.45).min(12.);
    if width < 1. {
        return None;
    }
    let x = if edge == Edge::Left {
        left
    } else {
        right - width
    };
    Some(r(x, row.top(), width, row.height()))
}

impl Viewer {
    // Keep the original bounds and decoder throughout the gesture. One
    // release produces one undo entry and at most one decoder restart.
    pub(super) fn trim_controls(
        &mut self,
        ui: &mut Ui,
        strip: Rect,
        audio: Rect,
        view: &Span,
    ) -> Option<Action> {
        if self.editor.tool != Tool::Pointer
            || !ui.is_enabled()
            || egui::Popup::is_any_open(ui.ctx())
        {
            self.editor.trim = None;
            return None;
        }
        let track = self.editor.track;
        let index = self.editor.selected?;
        let (slot, range) = self.cut.ranges(track, index)?;
        let row = if track == Track::Video { strip } else { audio };
        for edge in [Edge::Left, Edge::Right] {
            let Some(rect) = grip(row, &range, view, edge) else {
                continue;
            };
            let hit = ui.interact(
                rect,
                ui.id().with(("trim", track, index, edge)),
                Sense::click_and_drag(),
            );
            hit.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Slider,
                    true,
                    if edge == Edge::Left {
                        "Trim start"
                    } else {
                        "Trim end"
                    },
                )
            });
            if hit.hovered() || hit.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
            }
            if hit.drag_started_by(egui::PointerButton::Primary)
                && let Some(origin) = ui.input(|i| i.pointer.press_origin())
            {
                self.pause();
                self.editor.trim = Some(Drag {
                    edge,
                    origin: origin.x,
                    time: edge.time(&range),
                });
            }
            let Some(drag) = self.editor.trim.as_mut().filter(|d| d.edge == edge) else {
                continue;
            };
            self.editor.dragging = true;
            if let Some(point) = hit.interact_pointer_pos() {
                let fraction = (point.x - drag.origin) as f64 / row.width() as f64;
                let wanted =
                    edge.time(&range) + (fraction * (view.end - view.start) as f64).round() as i64;
                let time = edge.time(&edge.moved(track, &range, &slot, wanted));
                if time != drag.time {
                    drag.time = time;
                    let preview = if edge == Edge::Right {
                        (time - MIN / 2).max(0)
                    } else {
                        time
                    };
                    self.seek(preview);
                }
            }
            if hit.drag_stopped() {
                let drag = self.editor.trim.take()?;
                self.editor.dragging = false;
                return Some(Action::Trim(drag.edge, drag.time));
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.editor.trim = None;
        }
        None
    }

    pub(super) fn paint_handles(&self, ui: &Ui, strip: Rect, audio: Rect, view: &Span) {
        if self.editor.tool != Tool::Pointer {
            return;
        }
        let track = self.editor.track;
        let Some(index) = self.editor.selected else {
            return;
        };
        let Some((slot, kept)) = self.cut.ranges(track, index) else {
            return;
        };
        let range = self.editor.preview_range(track, index, &slot, kept);
        let (row, accent) = if track == Track::Video {
            (strip, ACCENT)
        } else {
            (audio, paint::TEAL)
        };
        let p = ui.painter();
        for edge in [Edge::Left, Edge::Right] {
            let Some(rect) = grip(row, &range, view, edge) else {
                continue;
            };
            let dragging = self.editor.trim.as_ref().is_some_and(|d| d.edge == edge);
            let hot = dragging || self.editor.trim.is_none() && ui.rect_contains_pointer(rect);
            let fill = if hot { FG } else { accent };
            let inner = rect.shrink2(vec2((rect.width() * 0.10).min(1.5), 1.));
            p.rect_filled(inner, 3, fill);
            if inner.width() > 4. {
                p.rect_filled(
                    Rect::from_center_size(rect.center(), vec2(2., 16.)),
                    1,
                    BASE,
                );
            }
            if dragging {
                let time = edge.time(&range);
                let px = paint::px_at(row, time, view);
                let tag = r(
                    (px - 38.).clamp(row.left(), row.right() - 76.),
                    strip.top() - 35.,
                    76.,
                    22.,
                );
                p.rect_filled(tag, 5, accent);
                center(ui, tag.center(), clock(time), medium(12.), BASE);
            }
        }
    }

    pub(super) fn segment_buttons(&self, ui: &mut Ui, row: Rect, view: &Span) -> Option<Action> {
        let parts = self.cut.audio.as_ref()?;
        if self.editor.tool != Tool::Pointer {
            return None;
        }
        let mut action = None;
        let mut start = 0;
        for (index, part) in parts.iter().enumerate() {
            let source = &part.source;
            let slot = start..start + source.end - source.start;
            start = slot.end;
            let kept = self.cut.kept(Track::Audio, source);
            let shift = slot.start - source.start;
            let range = self.editor.preview_range(
                Track::Audio,
                index,
                &slot,
                kept.start + shift..kept.end + shift,
            );
            if range.end <= view.start || range.start >= view.end {
                continue;
            }
            // Keep the badge clear of both grips, even while zooming.
            let Some(left) = self.cut.video_ranges(false).find_map(|s| {
                let a = paint::px_at(row, range.start.max(s.start), view);
                let b = paint::px_at(row, range.end.min(s.end), view);
                (b - a >= 52.).then_some(a)
            }) else {
                continue;
            };
            let muted = self.cut.silent || part.muted;
            let title = if muted {
                "Unmute this segment"
            } else {
                "Mute this segment"
            };
            let at = pos2(left + 26., row.center().y);
            let target = Rect::from_center_size(at, vec2(26., 28.));
            let hit = ui
                .interact(
                    target,
                    ui.id().with(("segment-speaker", index)),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(title);
            hit.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Button, true, muted, title)
            });
            let hot = hit.hovered();
            let bg = if hot {
                FG
            } else {
                Color32::from_black_alpha(if muted { 205 } else { 185 })
            };
            ui.painter().circle_filled(at, 12., bg);
            icon(
                ui,
                if muted { Glyph::Muted } else { Glyph::Volume },
                at,
                15.,
                if hot { BASE } else { FG },
            );
            focus(ui, target, hit.has_focus());
            if hit.clicked() {
                action = Some(Action::Toggle(index));
            }
        }
        action
    }
}
