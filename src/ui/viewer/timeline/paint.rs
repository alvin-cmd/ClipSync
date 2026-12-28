use super::*;

pub(super) fn tool(
    ui: &mut Ui,
    area: Rect,
    tip: &str,
    glyph: Glyph,
    active: bool,
    enabled: bool,
) -> bool {
    let enabled = enabled && ui.is_enabled();
    let hit = ui
        .interact(
            area,
            ui.id().with(glyph),
            if enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
        )
        .on_hover_text(tip);
    hit.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, active, tip));
    let hot = enabled && hit.hovered();
    if active || hot {
        ui.painter()
            .rect_filled(area, 6, if active { WARM } else { HOVER });
    }
    let ink = if !enabled {
        Color32::from_rgb(89, 91, 97)
    } else if active {
        ACCENT
    } else if hot {
        FG
    } else {
        SECONDARY
    };
    icon(ui, glyph, area.center(), 18., ink);
    focus(ui, area, hit.has_focus());
    enabled && hit.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

pub(super) fn menu(ui: &mut Ui, title: &str, key: &str, glyph: Glyph, enabled: bool) -> bool {
    let (_, area) = ui.allocate_space(vec2(ui.available_width(), 31.));
    let hit = ui.interact(
        area,
        Id::new(("segment-context", title)),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, title));
    if enabled && (hit.hovered() || hit.has_focus()) {
        ui.painter().rect_filled(area, 5, HOVER);
    }
    let ink = if !enabled {
        INPUT_EDGE
    } else if glyph == Glyph::Trash {
        ERROR
    } else {
        FG
    };
    let y = area.center().y;
    icon(ui, glyph, pos2(area.left() + 15., y), 15., ink);
    label(ui, area.left() + 33., y, title, medium(14.), ink);
    center(
        ui,
        pos2(area.right() - 20., y),
        key,
        font(12.),
        if enabled { SECONDARY } else { INPUT_EDGE },
    );
    enabled && hit.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

pub(super) const TEAL: Color32 = Color32::from_rgb(89, 220, 196);
pub(super) const SEA: Color32 = Color32::from_rgb(23, 59, 57);

pub(super) fn px_at(row: Rect, t: i64, view: &Span) -> f32 {
    x(row, t - view.start, view.end - view.start)
}

fn ruler(ui: &Ui, strip: Rect, view: &Span) {
    let spacing = 80. * (view.end - view.start) as f64 / strip.width() as f64;
    let step = [
        0.02, 0.05, 0.1, 0.2, 0.5, 1., 2., 5., 10., 15., 30., 60., 120., 300., 600., 900., 1800.,
        3600.,
    ]
    .into_iter()
    .map(|n| (n * SECOND as f64) as i64)
    .find(|&n| n as f64 >= spacing)
    .unwrap_or_else(|| spacing.ceil() as i64);
    let mut time = view.start / step * step;
    let p = ui.painter();
    let y = strip.top() - 6.;
    while time <= view.end {
        let px = px_at(strip, time, view);
        if time >= view.start && px < strip.right() - 27. {
            let text = if step >= SECOND {
                format!("{}:{:02}", time / SECOND / 60, time / SECOND % 60)
            } else {
                clock(time)
            };
            let offset = (p.layout_no_wrap(text.clone(), font(11.), QUIET).size().x / 2.)
                .min(px - strip.left());
            label(ui, px - offset, y - 17., text, font(11.), QUIET);
        }
        for tick in 0..5 {
            let t = time + tick * step / 5;
            if t < view.start || t > view.end {
                continue;
            }
            let px = px_at(strip, t, view);
            let (h, color) = if tick == 0 {
                (7., QUIET)
            } else {
                (3., INPUT_EDGE)
            };
            p.vline(px, y - h..=y, Stroke::new(hair(ui), color));
        }
        time += step;
    }
}

fn video(ui: &Ui, row: Rect, v: &Viewer, view: &Span) {
    let p = ui.painter();
    let count = THUMBS;
    let width = row.width() / count as f32;
    let output = v.cut.output_time(view.start)..v.cut.output_time(view.end);
    let length = v.cut.output_duration().max(1);
    p.rect_filled(row, 5, SURFACE);
    for i in 0..count {
        let tile = r(
            row.left() + width * i as f32,
            row.top(),
            width,
            row.height(),
        );
        let time = view.start + (2 * i as i64 + 1) * (view.end - view.start) / (2 * count as i64);
        let time = v.cut.output_time(time);
        let sample = |start: i64, end: i64| {
            (((time - start) as f64 / (end - start).max(1) as f64 * count as f64) as usize)
                .min(count - 1)
        };
        let coarse = sample(0, length);
        let detail = v
            .detail_range
            .as_ref()
            .filter(|range| *range == &output)
            .and_then(|_| v.detail.get(sample(output.start, output.end)));
        if let Some(texture) = detail.or_else(|| v.thumbs.get(coarse)) {
            let ratio = tile.aspect_ratio() / texture.aspect_ratio();
            let uv = vec2(ratio.min(1.), (1. / ratio).min(1.));
            p.image(
                texture.id(),
                tile,
                Rect::from_center_size(pos2(0.5, 0.5), uv),
                Color32::WHITE,
            );
        } else {
            p.rect_filled(tile, 0, if i % 2 == 0 { SURFACE } else { PANEL });
        }
    }
}

fn sound(
    ui: &Ui,
    area: Rect,
    source: Span,
    wave: Option<&media::Waveform>,
    muted: bool,
    selected: bool,
) {
    let p = ui.painter();
    let cy = area.center().y;
    let background = if muted {
        Color32::from_rgb(39, 42, 45)
    } else if selected {
        Color32::from_rgb(22, 76, 71)
    } else {
        SEA
    };
    p.rect_filled(area, 4, background);
    let ink = if muted {
        Color32::from_rgb(90, 99, 102)
    } else if selected {
        Color32::from_rgb(135, 246, 217)
    } else {
        TEAL
    };
    if let Some(wave) = wave {
        let bars = (area.width() / 2.6).ceil().max(1.) as i64;
        let width = area.width() / bars as f32;
        let sample = |i: i64| source.start + i * (source.end - source.start) / bars;
        for i in 0..bars {
            let amp = wave.peak(sample(i)..sample(i + 1));
            let h = (amp * (area.height() / 2. - 6.)).max(0.7);
            p.rect_filled(
                r(
                    area.left() + i as f32 * width,
                    cy - h,
                    (width - 0.8).max(0.5),
                    2. * h,
                ),
                1,
                ink,
            );
        }
    }
}

fn segments(
    ui: &Ui,
    row: Rect,
    track: Track,
    v: &Viewer,
    view: &Span,
    hover: Option<(Track, i64)>,
) {
    let audio = track == Track::Audio;
    let sounds = v.cut.audio.as_deref().unwrap_or_default();
    let count = if audio {
        sounds.len()
    } else {
        v.cut.spans.len()
    };
    let selected = v.editor.track == track && v.editor.selected.is_some();
    let p = ui.painter();
    let mut offset = 0;
    if audio {
        p.rect_filled(row, 5, PANEL);
    }
    for i in 0..count {
        let source = if audio {
            &sounds[i].source
        } else {
            &v.cut.spans[i]
        };
        let slot = offset..offset + source.end - source.start;
        let kept = v.cut.kept(track, source);
        let visible = v.editor.preview_range(
            track,
            i,
            &slot,
            offset + (kept.start - source.start)..offset + (kept.end - source.start),
        );
        let start = visible.start;
        let end = visible.end;
        offset = slot.end;
        if !audio {
            for gap in [slot.start..start, end..slot.end] {
                if !gap.is_empty() && gap.end > view.start && gap.start < view.end {
                    let l = px_at(row, gap.start, view);
                    let width = px_at(row, gap.end, view) - l;
                    p.rect_filled(r(l, row.top(), width, row.height()), 0, PANEL);
                }
            }
        }
        if visible.is_empty() {
            continue;
        }
        if end > view.start && start < view.end {
            let left = px_at(row, start, view);
            let right = px_at(row, end, view);
            let hot = v.editor.tool == Tool::Pointer
                && hover.is_some_and(|(lane, t)| lane == track && (start..end).contains(&t));
            let active = selected && v.editor.selected == Some(i);
            let margin = 1.5_f32.min((right - left) / 4.);
            let a = if start > view.start { margin } else { 0. };
            let b = if end < view.end { margin } else { 0. };
            let area = r(
                left + a,
                row.top(),
                (right - left - a - b).max(0.5),
                row.height(),
            );
            if start > view.start {
                p.rect_filled(
                    r(left - margin, row.top(), 2. * margin, row.height()),
                    0,
                    BASE,
                );
            }
            if audio {
                let from = source.start + start.max(view.start) - slot.start;
                let to = source.start + end.min(view.end) - slot.start;
                sound(
                    ui,
                    area,
                    from..to,
                    v.peaks.wave.as_ref(),
                    v.cut.silent || sounds[i].muted,
                    active,
                );
            } else if active {
                p.rect_filled(area, 4, Color32::from_rgba_unmultiplied(255, 132, 57, 38));
            } else if selected && !hot {
                p.rect_filled(area, 4, Color32::from_black_alpha(78));
            }
            let edge = if active {
                if audio { TEAL } else { ACCENT }
            } else if hot {
                FG
            } else if audio {
                Color32::from_rgb(62, 107, 102)
            } else {
                INPUT_EDGE
            };
            p.rect_stroke(
                area,
                4,
                Stroke::new(if active { 2.3_f32 } else { 1_f32 }, edge),
                egui::StrokeKind::Inside,
            );
        }
    }
    if audio {
        // Audio in video gaps never plays or gets sent to the export.
        let mut start = 0;
        for s in v
            .cut
            .video_ranges(false)
            .chain(std::iter::once(view.end..view.end))
        {
            let l = px_at(row, start, view);
            let right = px_at(row, s.start, view);
            if right > l {
                p.rect_filled(r(l, row.top(), right - l, row.height()), 0, PANEL);
            }
            start = s.end;
        }
    }
    if audio && v.peaks.wave.is_none() && !v.peaks.failed {
        center(
            ui,
            row.center(),
            "Reading waveform…",
            medium(12.),
            SECONDARY,
        );
    }
}

pub(super) fn timeline(
    ui: &Ui,
    strip: Rect,
    audio: Rect,
    v: &Viewer,
    view: &Span,
    hover: Option<(Track, i64)>,
) {
    let p = ui.painter();
    ruler(ui, strip, view);
    video(ui, strip, v, view);
    segments(ui, strip, Track::Video, v, view, hover);
    let bottom = if v.cut.audio.is_some() {
        segments(ui, audio, Track::Audio, v, view, hover);
        audio.bottom() + 3.
    } else {
        strip.bottom() + 3.
    };
    if (view.start..=view.end).contains(&v.position) {
        let px = px_at(strip, v.position, view);
        let y = strip.top() - 13.;
        p.vline(
            px,
            y + 9. ..=bottom,
            Stroke::new(4.0_f32, Color32::from_black_alpha(150)),
        );
        p.vline(px, y + 9. ..=bottom, Stroke::new(1.7_f32, ACCENT));
        p.add(egui::Shape::convex_polygon(
            vec![
                pos2(px - 5.5, y),
                pos2(px + 5.5, y),
                pos2(px + 5.5, y + 7.),
                pos2(px, y + 13.),
                pos2(px - 5.5, y + 7.),
            ],
            ACCENT,
            Stroke::NONE,
        ));
    }
    if let Some((track, time)) = hover
        && v.editor.tool != Tool::Pointer
        && !v.editor.dragging
    {
        let px = px_at(strip, time, view);
        let lane = if track == Track::Audio { audio } else { strip };
        p.vline(
            px,
            lane.y_range(),
            Stroke::new(4_f32, Color32::from_black_alpha(140)),
        );
        p.vline(px, lane.y_range(), Stroke::new(1.5_f32, FG));
        let text = clock(time);
        let w = p.layout_no_wrap(text.clone(), medium(12.), FG).size().x + 33.;
        let left = (px - w / 2.).clamp(strip.left(), strip.right() - w);
        let tag = r(left, strip.top() - 33., w, 22.);
        box_at(ui, tag, 5, SURFACE, INPUT_EDGE);
        icon(
            ui,
            Glyph::Scissors,
            pos2(left + 12., tag.center().y),
            14.,
            if track == Track::Audio { TEAL } else { ACCENT },
        );
        label(ui, left + 24., tag.center().y, text, medium(12.), FG);
    }
}
