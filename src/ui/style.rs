use super::art::{Glyph, icon};
use eframe::egui::*;

pub const BASE: Color32 = Color32::from_rgb(17, 17, 19);
pub const PANEL: Color32 = Color32::from_rgb(27, 27, 30);
pub const SURFACE: Color32 = Color32::from_rgb(34, 34, 37);
pub const HOVER: Color32 = Color32::from_rgb(43, 43, 46);
pub const RECESS: Color32 = Color32::from_rgb(15, 16, 18);
pub const FG: Color32 = Color32::from_rgb(245, 245, 246);
pub const SECONDARY: Color32 = Color32::from_rgb(177, 181, 190);
pub const QUIET: Color32 = Color32::from_rgb(151, 155, 165);
pub const EDGE: Color32 = Color32::from_rgb(48, 50, 54);
pub const OUTLINE: Color32 = Color32::from_rgb(64, 67, 73);
pub const INPUT_EDGE: Color32 = Color32::from_rgb(100, 103, 110);
pub const ACCENT: Color32 = Color32::from_rgb(255, 132, 57);
pub const GREEN: Color32 = Color32::from_rgb(94, 201, 146);
pub const ERROR: Color32 = Color32::from_rgb(255, 136, 116);
pub const WARM: Color32 = Color32::from_rgb(48, 36, 29);

pub fn setup(ctx: &Context) {
    ctx.set_theme(Theme::Dark);
    ctx.options_mut(|opt| opt.zoom_with_keyboard = false);
    let mut defs = FontDefinitions::default();
    let fallback = defs.families[&FontFamily::Proportional].clone();
    for (family, name, bytes) in [
        (
            FontFamily::Proportional,
            "Inter",
            include_bytes!("../../assets/fonts/Inter-Regular.ttf").as_slice(),
        ),
        (
            FontFamily::Name("medium".into()),
            "Inter Medium",
            include_bytes!("../../assets/fonts/Inter-Medium.ttf").as_slice(),
        ),
        (
            FontFamily::Name("semibold".into()),
            "Inter Semibold",
            include_bytes!("../../assets/fonts/Inter-SemiBold.ttf").as_slice(),
        ),
        (
            FontFamily::Name("display".into()),
            "Geist Bold",
            include_bytes!("../../assets/fonts/Geist-Bold.ttf").as_slice(),
        ),
    ] {
        defs.font_data
            .insert(name.into(), FontData::from_static(bytes).into());
        let mut list = vec![name.to_owned()];
        list.extend(fallback.iter().cloned());
        defs.families.insert(family, list);
    }
    ctx.set_fonts(defs);
    ctx.style_mut(|s| {
        s.text_styles.insert(TextStyle::Body, font(14.));
        s.text_styles.insert(TextStyle::Button, medium(14.));
        s.text_styles.insert(TextStyle::Heading, strong(18.));
        s.visuals.panel_fill = BASE;
        s.visuals.window_fill = SURFACE;
        s.visuals.window_stroke = Stroke::new(1.0_f32, OUTLINE);
        s.visuals.window_corner_radius = 8.into();
        s.visuals.popup_shadow = epaint::Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 0,
            color: Color32::from_black_alpha(90),
        };
        s.visuals.override_text_color = Some(FG);
        s.visuals.faint_bg_color = PANEL;
        s.visuals.extreme_bg_color = RECESS;
        s.visuals.selection.bg_fill = Color32::from_rgb(103, 64, 39);
        s.visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
        s.visuals.text_cursor.stroke = Stroke::new(1.5_f32, ACCENT);
        // The default dark ramp nearly doubles edge coverage on small glyphs.
        // Use a gentler coverage curve with the real Inter faces.
        s.visuals.text_alpha_from_coverage = epaint::AlphaFromCoverage::Gamma(0.82);
        s.visuals.widgets.hovered.bg_fill = HOVER;
        s.visuals.widgets.active.bg_fill = OUTLINE;
        s.visuals.widgets.inactive.bg_fill = SURFACE;
        s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, EDGE);
        s.animation_time = if crate::window::motion_enabled() {
            0.12
        } else {
            0.0
        };
        s.spacing.interact_size.y = 30.;
        // A short window can hide the next action. Keep a slim scroll thumb
        // visible without taking space from the page at its layout breakpoint.
        s.spacing.scroll.floating_width = 4.;
        s.spacing.scroll.bar_width = 9.;
        s.spacing.scroll.dormant_handle_opacity = 0.6;
        s.spacing.scroll.interact_handle_opacity = 0.95;
        s.spacing.tooltip_width = 300.;
        s.spacing.window_margin = Margin::same(10);
        s.interaction.tooltip_delay = 0.38;
    });
}
pub fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}
pub fn strong(size: f32) -> FontId {
    FontId::new(
        size,
        FontFamily::Name(if size >= 19. { "display" } else { "semibold" }.into()),
    )
}
pub fn px(ui: &Ui, v: f32) -> f32 {
    let p = ui.ctx().pixels_per_point();
    (v * p).round() / p
}
pub fn snap(ui: &Ui, pos: Pos2) -> Pos2 {
    pos2(px(ui, pos.x), px(ui, pos.y))
}
pub fn rect(ui: &Ui, area: Rect) -> Rect {
    Rect::from_min_max(snap(ui, area.min), snap(ui, area.max))
}
pub fn hair(ui: &Ui) -> f32 {
    1. / ui.ctx().pixels_per_point()
}
pub fn line(ui: &Ui, a: f32, b: f32, y: f32) {
    ui.painter()
        .rect_filled(rect(ui, r(a, y, b - a, hair(ui))), 0, EDGE);
}
pub fn box_at(ui: &Ui, area: Rect, rad: u8, fill: Color32, border: Color32) {
    ui.painter().rect(
        rect(ui, area),
        rad,
        fill,
        Stroke::new(hair(ui), border),
        StrokeKind::Inside,
    );
}
pub fn frame(ui: &Ui, area: Rect, fill: Color32, edge: Color32) {
    if fill == PANEL || fill == SURFACE {
        lift(ui, area, 8);
    }
    box_at(ui, area, 8, fill, edge);
    if fill == PANEL || fill == SURFACE {
        rim(ui, area, Color32::from_white_alpha(12));
    }
}

pub fn lift(ui: &Ui, area: Rect, radius: u8) {
    let shadow = epaint::Shadow {
        offset: [0, 3],
        blur: 8,
        spread: 0,
        color: Color32::from_black_alpha(42),
    };
    ui.painter().add(shadow.as_shape(rect(ui, area), radius));
}
pub fn rim(ui: &Ui, area: Rect, color: Color32) {
    ui.painter().rect_filled(
        rect(
            ui,
            r(area.left() + 7., area.top(), area.width() - 14., hair(ui)),
        ),
        0,
        color,
    );
}
/// A broad ellipse with a transparent edge. Only the center receives the
/// tint. The stage and recorder tiles use the same material at two scales.
pub fn light(ui: &Ui, area: Rect, center: Pos2, radius: Vec2, color: Color32) {
    if color.a() == 0 {
        return;
    }
    let mut m = Mesh::default();
    m.colored_vertex(center, color);
    for i in 0..=32 {
        let offset = Vec2::angled(std::f32::consts::TAU * i as f32 / 32.) * radius;
        m.colored_vertex(center + offset, Color32::TRANSPARENT);
        if i > 0 {
            m.add_triangle(0, i, i + 1);
        }
    }
    ui.painter()
        .with_clip_rect(area.intersect(ui.clip_rect()))
        .add(m);
}

pub fn heading(ui: &Ui, x: f32, y: f32, title: &str, size: f32) {
    let mut job = text::LayoutJob::simple_singleline(title.to_string(), strong(size), FG);
    job.sections[0].format.extra_letter_spacing = -size * 0.035;
    let g = ui.painter().layout_job(job);
    ui.painter()
        .galley(snap(ui, pos2(x, y - g.size().y / 2.)), g, FG);
}
pub fn label(ui: &Ui, x: f32, y: f32, text: impl ToString, face: FontId, color: Color32) {
    let g = ui.painter().layout_no_wrap(text.to_string(), face, color);
    ui.painter()
        .galley(snap(ui, pos2(x, y - g.size().y / 2.)), g, color);
}
pub fn center(ui: &Ui, pos: Pos2, text: impl ToString, face: FontId, color: Color32) {
    let g = ui.painter().layout_no_wrap(text.to_string(), face, color);
    ui.painter().galley(snap(ui, pos - g.size() / 2.), g, color);
}
pub fn paragraph(ui: &Ui, x: f32, y: f32, w: f32, text: &str, color: Color32) -> f32 {
    let mut job = text::LayoutJob::simple(text.into(), font(14.), color, w);
    job.sections[0].format.line_height = Some(21.);
    let galley = ui.painter().layout_job(job);
    let height = galley.size().y;
    ui.painter().galley(snap(ui, pos2(x, y)), galley, color);
    height
}
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |i: u8, j: u8| (i as f32 + (j as f32 - i as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        f(a.r(), b.r()),
        f(a.g(), b.g()),
        f(a.b(), b.b()),
        f(a.a(), b.a()),
    )
}
pub fn tween(ui: &Ui, id: Id, b: bool) -> f32 {
    if ui.style().animation_time == 0. {
        return if b { 1. } else { 0. };
    }
    let t = ui
        .ctx()
        .animate_bool_with_time(id, b, ui.style().animation_time);
    t * t * (3. - 2. * t)
}
/// Respond on the first frame of a press, then ease back on release.
pub fn press_feedback(ui: &Ui, hit: &Response) -> f32 {
    let down = hit.is_pointer_button_down_on();
    if !motion(ui) {
        return if down { 1. } else { 0. };
    }
    ui.ctx()
        .animate_bool_with_time(hit.id.with("down"), down, if down { 0.001 } else { 0.1 })
}
pub fn motion(ui: &Ui) -> bool {
    ui.style().animation_time > 0.
        && ui.input(|i| i.focused && i.viewport().minimized != Some(true))
}
pub fn focus(ui: &Ui, area: Rect, focused: bool) {
    if focused {
        ui.painter().rect_stroke(
            rect(ui, area.expand(2.)),
            9,
            Stroke::new(hair(ui), ACCENT),
            StrokeKind::Outside,
        );
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Normal,
    Text,
    Disabled,
    Danger,
}
pub use Kind::*;

pub fn action(ui: &mut Ui, area: Rect, title: &str, kind: Kind, glyph: Option<Glyph>) -> bool {
    action_hint(ui, area, title, kind, glyph, "")
}

/// Use a single hit target for the button and its unavailable-state explanation.
pub fn action_hint(
    ui: &mut Ui,
    area: Rect,
    title: &str,
    kind: Kind,
    glyph: Option<Glyph>,
    disabled_hint: &str,
) -> bool {
    let enabled = kind != Disabled && ui.is_enabled();
    let hit = ui.interact(
        area,
        ui.id().with(("button", title)),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    hit.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, title));
    if !enabled && !disabled_hint.is_empty() {
        hit.clone()
            .on_disabled_hover_text(disabled_hint)
            .on_hover_text(disabled_hint);
        ui.ctx()
            .accesskit_node_builder(hit.id, |node| node.set_description(disabled_hint));
    }
    let hot = tween(ui, hit.id.with("hot"), enabled && hit.hovered());
    let press = press_feedback(ui, &hit);
    let primary = tween(ui, hit.id.with("on"), kind == Primary);
    let (fill, color, border) = match kind {
        Primary | Disabled => {
            let active = mix(
                mix(ACCENT, Color32::from_rgb(255, 151, 87), hot),
                Color32::from_rgb(226, 109, 38),
                press,
            );
            // Never cross-fade light text through a background of equal brightness.
            let fill = mix(HOVER, active, primary);
            (fill, action_ink(fill), Color32::TRANSPARENT)
        }
        Normal => (
            mix(mix(SURFACE, HOVER, hot), OUTLINE, press),
            FG,
            mix(OUTLINE, QUIET, hot * 0.5),
        ),
        Text | Danger => (
            if kind == Danger {
                mix(
                    mix(Color32::TRANSPARENT, Color32::from_rgb(61, 30, 34), hot),
                    Color32::from_rgb(84, 34, 41),
                    press,
                )
            } else {
                mix(mix(Color32::TRANSPARENT, HOVER, hot), OUTLINE, press)
            },
            if kind == Danger {
                mix(SECONDARY, Color32::from_rgb(255, 123, 128), hot)
            } else {
                mix(SECONDARY, FG, hot)
            },
            Color32::TRANSPARENT,
        ),
    };
    if kind == Normal {
        lift(ui, area, 8);
    }
    box_at(ui, area, 8, fill, border);
    if kind == Normal {
        rim(ui, area, Color32::from_white_alpha(12));
    } else if primary > 0. {
        rim(ui, area, Color32::from_white_alpha((56. * primary) as u8));
    }
    focus(ui, area, hit.has_focus());
    let text = ui.painter().layout_no_wrap(
        title.into(),
        if kind == Text {
            medium(14.)
        } else {
            strong(14.)
        },
        color,
    );
    let width = text.size().x;
    let pos = area.center() + vec2(0., press * hair(ui));
    let trailing = glyph == Some(Glyph::Right);
    let left = pos.x - width / 2.
        + if glyph.is_none() {
            0.
        } else if trailing {
            -12.
        } else {
            12.
        };
    if let Some(g) = glyph {
        icon(
            ui,
            g,
            pos2(
                if trailing {
                    left + width + 16.
                } else {
                    left - 16.
                },
                pos.y,
            ),
            17.,
            color,
        );
    }
    ui.painter().galley(
        snap(ui, pos2(left, pos.y - text.size().y / 2.)),
        text,
        color,
    );
    enabled && hit.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
/// Switch foregrounds at the midpoint in perceived lightness. Near the
/// neutral endpoint the muted label still identifies a disabled control.
pub fn action_ink(fill: Color32) -> Color32 {
    let c = ecolor::Rgba::from(fill);
    let l = 0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b();
    if l > 0.179 {
        Color32::BLACK
    } else if l < 0.03 {
        SECONDARY
    } else {
        Color32::WHITE
    }
}
pub fn button(ui: &mut Ui, area: Rect, title: &str, kind: Kind) -> bool {
    action(ui, area, title, kind, None)
}
pub fn mini(ui: &mut Ui, area: Rect, tip: &str, g: Glyph) -> bool {
    let hit = ui
        .interact(area, ui.id().with(tip), Sense::click())
        .on_hover_text(tip)
        .on_hover_cursor(CursorIcon::PointingHand);
    hit.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, tip));
    let t = tween(ui, hit.id, hit.hovered() || hit.has_focus());
    ui.painter().rect_filled(
        rect(ui, area),
        6,
        mix(
            mix(Color32::TRANSPARENT, HOVER, t),
            OUTLINE,
            press_feedback(ui, &hit) * 0.6,
        ),
    );
    icon(ui, g, area.center(), 17., mix(SECONDARY, FG, t));
    focus(ui, area, hit.has_focus());
    hit.clicked()
}
/// Keep chords readable in a recorder summary and beside the edit pencil.
/// Reduce padding before resorting to plain text on very narrow layouts.
pub fn caps_fit(ui: &Ui, x: f32, y: f32, value: &str, max_width: f32) {
    let keys: Vec<_> = value
        .split('+')
        .map(|key| ui.painter().layout_no_wrap(key.into(), medium(13.), FG))
        .collect();
    let gaps = keys.len().saturating_sub(1) as f32;
    let width = |pad: f32, min: f32| {
        keys.iter()
            .map(|g| (g.size().x + pad).max(min))
            .sum::<f32>()
    };
    let (pad, min, gap) = if width(14., 26.) + gaps * 18. <= max_width {
        (14., 26., 18.)
    } else if width(8., 21.) + gaps * 13. <= max_width {
        (8., 21., 13.)
    } else {
        let mut job = text::LayoutJob::simple_singleline(value.into(), medium(13.), FG);
        job.wrap = text::TextWrapping::truncate_at_width(max_width.max(1.));
        let g = ui.painter().layout_job(job);
        if g.elided {
            ui.interact(
                r(x, y - 12., max_width, 24.),
                ui.id().with(("key-help", y.to_bits())),
                Sense::hover(),
            )
            .on_hover_text(value);
        }
        ui.painter()
            .galley(snap(ui, pos2(x, y - g.size().y / 2.)), g, FG);
        return;
    };
    let mut at = x;
    for (i, galley) in keys.into_iter().enumerate() {
        if i > 0 {
            center(ui, pos2(at + gap / 2., y), "+", font(13.), QUIET);
            at += gap;
        }
        let width = (galley.size().x + pad).max(min);
        let cap = r(at, y - 12., width, 24.);
        box_at(ui, cap, 5, HOVER, OUTLINE);
        ui.painter()
            .galley(snap(ui, cap.center() - galley.size() / 2.), galley, FG);
        at += width;
    }
}
pub fn field(
    ui: &mut Ui,
    area: Rect,
    id: &str,
    value: &mut String,
    hint: &str,
    limit: usize,
    secret: bool,
) -> Response {
    let mut inner = ui.new_child(
        UiBuilder::new()
            .id_salt(id)
            .max_rect(area.shrink2(vec2(12.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    let bg = ui.painter().add(Shape::Noop);
    let clicked = ui
        .interact(area, ui.id().with(("padding", id)), Sense::hover())
        .on_hover_cursor(CursorIcon::Text);
    let resp = inner.add(
        TextEdit::singleline(value)
            .id(ui.id().with(("field", id)))
            .hint_text(RichText::new(hint).font(font(14.)).color(QUIET))
            .char_limit(limit)
            .font(font(15.0))
            .frame(false)
            .margin(0)
            .password(secret)
            .desired_width(area.width() - 24.0),
    );
    if ui.is_enabled() && clicked.contains_pointer() && ui.input(|i| i.pointer.primary_clicked()) {
        resp.request_focus();
    }
    let t = tween(ui, resp.id.with("active"), resp.has_focus());
    let hover = tween(
        ui,
        resp.id.with("hover"),
        clicked.contains_pointer() && ui.is_enabled(),
    );
    let border = mix(mix(INPUT_EDGE, QUIET, hover), ACCENT, t);
    ui.ctx().accesskit_node_builder(resp.id, |node| {
        node.set_label(match id {
            "player" => "Nickname",
            "library-search" => "Search clips",
            "port" => "OBS WebSocket port",
            "password" => "OBS WebSocket password",
            "group" => "Group shortcut",
            _ => "Recorder shortcut",
        })
    });
    ui.painter().set(
        bg,
        Shape::Rect(epaint::RectShape::new(
            rect(ui, area),
            8,
            RECESS,
            Stroke::new(hair(ui), border),
            StrokeKind::Inside,
        )),
    );
    resp
}
pub fn shortcut_focused(ui: &Ui) -> bool {
    ui.memory(|m| {
        ["local", "group"]
            .iter()
            .any(|id| m.has_focus(ui.id().with(("field", *id))))
    })
}

/// A shortcut stays legible at a glance and can also be typed literally.
/// Typing the name lets players avoid firing a recorder's global shortcut.
pub fn shortcut_field(ui: &mut Ui, area: Rect, id: &str, value: &mut String) -> bool {
    let edit = ui.id().with(("field", id));
    let editing = ui.is_enabled() && ui.memory(|m| m.has_focus(edit));
    if editing {
        let chord = ui.input(|i| {
            i.events.iter().find_map(|event| {
                let Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    repeat: false,
                    ..
                } = event
                else {
                    return None;
                };
                let key = key.name();
                let function = key
                    .strip_prefix('F')
                    .is_some_and(|s| s.parse::<u8>().is_ok_and(|n| (1..=24).contains(&n)));
                let alternate =
                    modifiers.alt && key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric();
                if !function && !alternate || modifiers.mac_cmd {
                    return None;
                }
                let mut s = String::new();
                if modifiers.ctrl {
                    s.push_str("Ctrl+");
                }
                if modifiers.alt {
                    s.push_str("Alt+");
                }
                if modifiers.shift {
                    s.push_str("Shift+");
                }
                s.push_str(key);
                Some(s)
            })
        });
        let resp = field(
            ui,
            area,
            id,
            value,
            "Type a shortcut, e.g. Ctrl+F8",
            32,
            false,
        );
        if let Some(chord) = chord {
            *value = chord;
            resp.surrender_focus();
            ui.ctx().request_repaint();
            return true;
        }
        return resp.changed();
    }

    let hit = ui
        .interact(area, edit, Sense::click())
        .on_hover_cursor(CursorIcon::Text);
    hit.widget_info(|| {
        WidgetInfo::labeled(
            WidgetType::Button,
            ui.is_enabled(),
            format!("Edit shortcut {value}"),
        )
    });
    let hot = hit.hovered() || hit.has_focus();
    frame(
        ui,
        area,
        RECESS,
        mix(INPUT_EDGE, QUIET, tween(ui, hit.id.with("hover"), hot)),
    );
    let cy = area.center().y;
    let x = area.left() + 11.0;
    if value.is_empty() {
        label(ui, x, cy, "Set shortcut", font(14.0), QUIET);
    } else if let Ok(key) = value.parse::<crate::shortcut::Shortcut>() {
        caps_fit(ui, x, cy, &key.to_string(), area.width() - 49.);
    } else {
        let mut job = text::LayoutJob::simple_singleline(value.clone(), font(14.), FG);
        job.wrap = text::TextWrapping::truncate_at_width(area.width() - 50.);
        let text = ui.painter().layout_job(job);
        ui.painter()
            .galley(snap(ui, pos2(x, cy - text.size().y / 2.)), text, FG);
    }
    icon(
        ui,
        Glyph::Edit,
        pos2(area.right() - 21., cy),
        15.,
        if hot { FG } else { QUIET },
    );
    if hit.clicked() || hit.gained_focus() {
        use eframe::egui::text::{CCursor, CCursorRange};
        let mut state = TextEdit::load_state(ui.ctx(), edit).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(0),
            CCursor::new(value.chars().count()),
        )));
        TextEdit::store_state(ui.ctx(), edit, state);
        hit.request_focus();
        ui.ctx().request_repaint();
    }
    false
}
pub fn steps(ui: &Ui, x: f32, y: f32, step: usize) {
    for i in 0..3 {
        let start = pos2(x + i as f32 * 20., y);
        let color = if i < step { ACCENT } else { OUTLINE };
        ui.painter().add(Shape::convex_polygon(
            [(-1., 3.), (2., -3.), (18., -3.), (15., 3.)]
                .into_iter()
                .map(|(x, y)| snap(ui, start + vec2(x, y)))
                .collect(),
            color,
            Stroke::NONE,
        ));
    }
    let text = format!("Step {step} of 3");
    label(ui, x + 68., y, text, medium(13.), SECONDARY);
}
