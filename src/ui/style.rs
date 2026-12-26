use eframe::egui::*;

pub const BASE: Color32 = Color32::from_rgb(18, 18, 18);
pub const PANEL: Color32 = Color32::from_gray(31);
pub const FG: Color32 = Color32::from_gray(244);
pub const SECONDARY: Color32 = Color32::from_gray(187);
pub const QUIET: Color32 = Color32::from_gray(152);
pub const EDGE: Color32 = Color32::from_gray(51);
pub const ACCENT: Color32 = Color32::from_rgb(255, 132, 57);
pub const W: f32 = 968.0;
pub const PAD: f32 = 38.0;
pub const COL: f32 = W - 2.0 * PAD;
pub const END: f32 = W - PAD;

pub fn style(ctx: &Context) {
    ctx.set_theme(Theme::Dark);
    ctx.options_mut(|opt| opt.zoom_with_keyboard = false);
    let mut fonts = FontDefinitions::default();
    let dir = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into()))
        .join("Fonts");
    for (family, file, data) in [
        (
            FontFamily::Proportional,
            "regular",
            include_bytes!("../../assets/fonts/Geist-Regular.ttf").as_slice(),
        ),
        (
            FontFamily::Name("semibold".into()),
            "semibold",
            include_bytes!("../../assets/fonts/Geist-SemiBold.ttf").as_slice(),
        ),
        (
            FontFamily::Name("bold".into()),
            "bold",
            include_bytes!("../../assets/fonts/Geist-Bold.ttf").as_slice(),
        ),
    ] {
        let mut fallback = fonts.families[&FontFamily::Proportional].clone();
        fonts
            .font_data
            .insert(file.into(), FontData::from_static(data).into());
        fallback.insert(0, file.into());
        fonts.families.insert(family, fallback);
    }
    let mut fallback = fonts.families[&FontFamily::Proportional].clone();
    if let Ok(data) = std::fs::read(dir.join("segmdl2.ttf")) {
        fonts
            .font_data
            .insert("symbols".into(), FontData::from_owned(data).into());
        fallback.insert(0, "symbols".into());
    }
    fonts
        .families
        .insert(FontFamily::Name("symbols".into()), fallback);
    ctx.set_fonts(fonts);
    ctx.style_mut(|s| {
        s.visuals.panel_fill = BASE;
        s.visuals.selection.bg_fill = Color32::from_gray(84);
        s.visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
        s.visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
        s.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, FG);
        s.visuals.widgets.noninteractive.fg_stroke.color = FG;
        s.visuals.extreme_bg_color = Color32::from_gray(23);
        s.visuals.window_corner_radius = 4.into();
        s.visuals.override_text_color = Some(FG);
        s.spacing.interact_size.y = 34.0;
        s.animation_time = 0.07;
    });
}
pub fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}
pub fn label(ui: &Ui, x: f32, y: f32, text: impl ToString, face: FontId, color: Color32) {
    ui.painter()
        .text(pos2(x, y), Align2::LEFT_CENTER, text, face, color);
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn paragraph(ui: &Ui, x: f32, y: f32, width: f32, text: &str, color: Color32) {
    let p = ui.painter();
    let g = p.layout(text.into(), font(14.0), color, width);
    p.galley(pos2(x, y), g, color);
}
pub fn symbol(ui: &Ui, pos: Pos2, glyph: char, size: f32, color: Color32) {
    ui.painter().text(
        pos,
        Align2::CENTER_CENTER,
        glyph,
        FontId::new(size, FontFamily::Name("symbols".into())),
        color,
    );
}
pub fn footer(ui: &Ui) {
    line(ui, 0.0, W, 470.0);
}
pub fn split(ui: &Ui) {
    ui.painter()
        .rect_filled(r(0.0, 67.0, 352.0, 403.0), 0, Color32::from_gray(24));
    ui.painter()
        .vline(352.0, 67.0..=470.0, Stroke::new(1.0_f32, EDGE));
}
pub fn line(ui: &Ui, start: f32, end: f32, y: f32) {
    ui.painter()
        .hline(start..=end, y, Stroke::new(1.0_f32, EDGE));
}
pub fn frame(ui: &Ui, rect: Rect, fill: Color32, edge: Color32) {
    ui.painter().rect(
        rect,
        5,
        fill,
        Stroke::new(1.0_f32, edge),
        StrokeKind::Inside,
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Normal,
    Text,
    Disabled,
}
pub use Kind::*;

pub fn button(ui: &mut Ui, area: Rect, text: &str, kind: Kind) -> bool {
    let resp = ui.interact(
        area,
        ui.id().with(text),
        if kind == Disabled {
            Sense::hover()
        } else {
            Sense::click()
        },
    );
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, kind != Disabled, text));
    let hot = resp.hovered() || resp.has_focus();
    let (fill, color) = match kind {
        Primary => (
            if hot {
                Color32::from_rgb(255, 159, 93)
            } else {
                ACCENT
            },
            BASE,
        ),
        Normal => (
            if hot {
                Color32::from_gray(53)
            } else {
                Color32::from_gray(40)
            },
            FG,
        ),
        Text => (
            if hot {
                Color32::from_gray(46)
            } else {
                Color32::TRANSPARENT
            },
            if hot { FG } else { SECONDARY },
        ),
        Disabled => (Color32::from_gray(42), Color32::from_gray(132)),
    };
    let border = if resp.has_focus() {
        FG
    } else if kind == Normal {
        Color32::from_gray(77)
    } else {
        Color32::TRANSPARENT
    };
    frame(ui, area, fill, border);
    ui.painter().text(
        area.center(),
        Align2::CENTER_CENTER,
        text,
        strong(14.0),
        color,
    );
    kind != Disabled && resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

pub fn icon_button(ui: &mut Ui, area: Rect, tip: &str, icon: char) -> bool {
    let resp = ui
        .interact(area, ui.id().with(tip), Sense::click())
        .on_hover_text(tip)
        .on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, tip));
    let hot = resp.hovered() || resp.has_focus();
    if hot {
        ui.painter().rect_filled(area, 4, Color32::from_gray(49));
    }
    ui.painter().text(
        area.center(),
        Align2::CENTER_CENTER,
        icon,
        FontId::new(15.0, FontFamily::Name("symbols".into())),
        if hot { FG } else { SECONDARY },
    );
    resp.clicked()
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
            .hint_text(hint)
            .char_limit(limit)
            .font(font(16.0))
            .frame(false)
            .margin(0)
            .password(secret)
            .desired_width(area.width() - 24.0),
    );
    if ui.is_enabled() && clicked.contains_pointer() && ui.input(|i| i.pointer.primary_clicked()) {
        resp.request_focus();
    }
    let border = if resp.has_focus() {
        ACCENT
    } else if clicked.hovered() {
        QUIET
    } else {
        Color32::from_gray(72)
    };
    ui.painter().set(
        bg,
        Shape::Rect(epaint::RectShape::new(
            area,
            4,
            Color32::from_gray(28),
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        )),
    );
    resp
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
        Color32::from_gray(28),
        if hot { QUIET } else { Color32::from_gray(67) },
    );
    let cy = area.center().y;
    let mut x = area.left() + 11.0;
    if value.is_empty() {
        label(ui, x, cy, "Set shortcut", font(14.0), QUIET);
    } else if let Ok(key) = value.parse::<crate::shortcut::Shortcut>() {
        for (i, key) in key.to_string().split('+').enumerate() {
            if i > 0 {
                label(ui, x + 7.0, cy - 0.5, "+", font(14.0), QUIET);
                x += 23.0;
            }
            let text = ui.painter().layout_no_wrap(key.into(), strong(13.0), FG);
            let w = (text.rect.width() + 16.0).max(28.0);
            let cap = r(x, cy - 12.0, w, 24.0);
            frame(ui, cap, Color32::from_gray(43), Color32::from_gray(74));
            ui.painter()
                .galley(cap.center() - text.rect.size() / 2.0, text, FG);
            x += w;
        }
    } else {
        label(ui, x, cy, value.as_str(), font(14.0), FG);
    }
    symbol(
        ui,
        pos2(area.right() - 21.0, cy),
        '\u{e70f}',
        14.0,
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
