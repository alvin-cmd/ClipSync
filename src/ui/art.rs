//! DPI-specific textures. Every resize starts at the source SVG or source frame.
use super::style::{ACCENT, BASE};
use crate::recorder::Recorder;
use eframe::egui::*;
use image::imageops::{FilterType, resize};
use resvg::{tiny_skia, usvg};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Glyph {
    Mark,
    Nvidia,
    Discord,
    Medal,
    Obs,
    Steel,
    Minus,
    Max,
    Copy,
    Close,
    Refresh,
    Check,
    Lock,
    Right,
    Left,
    Keyboard,
    Edit,
    Users,
    Settings,
    Plus,
    Info,
    Shield,
    Clipboard,
    Play,
    Pause,
    Success,
    Unlock,
    Remove,
    Exit,
    Tray,
}
use Glyph::*;
impl Glyph {
    fn source(self) -> &'static str {
        match self {
            Mark => include_str!("../../assets/mark.svg"),
            Nvidia => include_str!("../../assets/recorders/nvidia.svg"),
            Discord => include_str!("../../assets/recorders/discord.svg"),
            Medal => include_str!("../../assets/recorders/medal.svg"),
            Obs => include_str!("../../assets/recorders/obs.svg"),
            Steel => include_str!("../../assets/recorders/steelseries.svg"),
            Minus => include_str!("../../assets/icons/minus.svg"),
            Max => include_str!("../../assets/icons/square.svg"),
            Copy => include_str!("../../assets/icons/copy.svg"),
            Close => include_str!("../../assets/icons/x.svg"),
            Refresh => include_str!("../../assets/icons/refresh-cw.svg"),
            Check => include_str!("../../assets/icons/check.svg"),
            Lock => include_str!("../../assets/icons/lock-keyhole.svg"),
            Right => include_str!("../../assets/icons/arrow-right.svg"),
            Left => include_str!("../../assets/icons/arrow-left.svg"),
            Keyboard => include_str!("../../assets/icons/keyboard.svg"),
            Edit => include_str!("../../assets/icons/pencil.svg"),
            Users => include_str!("../../assets/icons/users.svg"),
            Settings => include_str!("../../assets/icons/settings-2.svg"),
            Plus => include_str!("../../assets/icons/plus.svg"),
            Info => include_str!("../../assets/icons/info.svg"),
            Shield => include_str!("../../assets/icons/shield-check.svg"),
            Clipboard => include_str!("../../assets/icons/clipboard.svg"),
            Play => include_str!("../../assets/icons/play.svg"),
            Pause => include_str!("../../assets/icons/pause.svg"),
            Success => include_str!("../../assets/icons/circle-check.svg"),
            Unlock => include_str!("../../assets/icons/lock-keyhole-open.svg"),
            Remove => include_str!("../../assets/icons/user-minus.svg"),
            Exit => include_str!("../../assets/icons/log-out.svg"),
            Tray => include_str!("../../assets/icons/arrow-down-to-line.svg"),
        }
    }
}

fn vector(glyph: Glyph, width: u32) -> ColorImage {
    let stroke = match glyph {
        Close | Max | Minus | Copy => "1.55",
        _ => "1.8",
    };
    let src = glyph
        .source()
        .replace("currentColor", "white")
        .replace("stroke-width=\"2\"", &format!("stroke-width=\"{stroke}\""));
    let tree = usvg::Tree::from_str(&src, &usvg::Options::default()).expect("bundled SVG");
    let size = tree.size();
    let height = (width as f32 * size.height() / size.width())
        .round()
        .max(1.0) as u32;
    // Tiny Skia supplies premultiplied samples. Integrating a 4x raster avoids
    // jagged diagonals on thin strokes without scaling a cached bitmap.
    let mut surface = tiny_skia::Pixmap::new(width * 4, height * 4).unwrap();
    let k = width as f32 * 4. / size.width();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(k, k),
        &mut surface.as_mut(),
    );
    let rgba = image::RgbaImage::from_raw(width * 4, height * 4, surface.take()).unwrap();
    let filtered = resize(&rgba, width, height, FilterType::CatmullRom);
    ColorImage::from_rgba_premultiplied([width as usize, height as usize], &filtered)
}

fn paint(ui: &Ui, tex: &TextureHandle, center: Pos2, color: Color32) {
    let dpi = ui.ctx().pixels_per_point();
    let size = tex.size_vec2();
    let min = ((center.to_vec2() * dpi - size / 2.).round() / dpi).to_pos2();
    ui.painter().image(
        tex.id(),
        Rect::from_min_size(min, size / dpi),
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        color,
    );
}

pub fn icon(ui: &Ui, glyph: Glyph, center: Pos2, width: f32, color: Color32) {
    let px = (width * ui.ctx().pixels_per_point()).round().max(1.) as u32;
    let key = Id::new(("clipsync-icons", glyph, px));
    let cached = ui.ctx().data(|d| d.get_temp::<TextureHandle>(key));
    let tex = cached.unwrap_or_else(|| {
        let tex = ui.ctx().load_texture(
            format!("{glyph:?}-{px}"),
            vector(glyph, px),
            TextureOptions::LINEAR,
        );
        ui.ctx().data_mut(|d| {
            d.insert_temp(key, tex.clone());
        });
        tex
    });
    paint(ui, &tex, center, color);
}

pub fn logo(ui: &Ui, app: Recorder, pos: Pos2, size: f32) {
    let (symbol, ratio) = match app {
        Recorder::Nvidia => (Nvidia, 1.20),
        Recorder::Discord => (Discord, 1.07),
        Recorder::Medal => (Medal, 1.24),
        Recorder::Obs => (Obs, 1.0),
        Recorder::Moments => (Steel, 0.96),
        Recorder::Other => (Keyboard, 1.02),
    };
    icon(
        ui,
        symbol,
        pos,
        size * ratio,
        if app == Recorder::Other {
            Color32::from_gray(200)
        } else {
            Color32::WHITE
        },
    );
}

const STILLS: [&[u8]; 15] = [
    include_bytes!("../../assets/timeline/v0-0.png"),
    include_bytes!("../../assets/timeline/v0-1.png"),
    include_bytes!("../../assets/timeline/v0-2.png"),
    include_bytes!("../../assets/timeline/v0-3.png"),
    include_bytes!("../../assets/timeline/v0-4.png"),
    include_bytes!("../../assets/timeline/v1-0.png"),
    include_bytes!("../../assets/timeline/v1-1.png"),
    include_bytes!("../../assets/timeline/v1-2.png"),
    include_bytes!("../../assets/timeline/v1-3.png"),
    include_bytes!("../../assets/timeline/v1-4.png"),
    include_bytes!("../../assets/timeline/v2-0.png"),
    include_bytes!("../../assets/timeline/v2-1.png"),
    include_bytes!("../../assets/timeline/v2-2.png"),
    include_bytes!("../../assets/timeline/v2-3.png"),
    include_bytes!("../../assets/timeline/v2-4.png"),
];

#[derive(Default)]
pub struct Timeline {
    width: u32,
    texture: Option<TextureHandle>,
}
impl Timeline {
    fn build(ctx: &Context, width: u32, height: u32, gap: u32) -> TextureHandle {
        let w = width * 5 + 4 * gap;
        let h = height * 3 + 2 * gap;
        let mut strip = ColorImage::filled([w as usize, h as usize], Color32::TRANSPARENT);
        for (i, src) in STILLS.into_iter().enumerate() {
            let frame = image::load_from_memory(src)
                .expect("race frame")
                .into_rgb8();
            let tile = resize(&frame, width, height, FilterType::Lanczos3);
            let col = (i as u32 % 5) * (width + gap);
            let row = (i as u32 / 5) * (height + gap);
            for (x, y, p) in tile.enumerate_pixels() {
                let u = col + x;
                let t = (u.min(w - 1 - u) as f32 / (w as f32 * 0.24)).clamp(0., 1.);
                let alpha = t * t * (3. - 2. * t) * 0.90;
                let gray = (p[0] as f32 * 0.25 + p[1] as f32 * 0.63 + p[2] as f32 * 0.12) * 0.23;
                let channel = |v: u8, b: u8| {
                    (b as f32 * (1. - alpha) + (v as f32 * 0.77 + gray) * alpha) as u8
                };
                strip[(u as usize, (row + y) as usize)] = Color32::from_rgb(
                    channel(p[0], BASE.r()),
                    channel(p[1], BASE.g()),
                    channel(p[2], BASE.b()),
                );
            }
        }
        ctx.load_texture("synced replays", strip, TextureOptions::LINEAR)
    }

    pub fn draw(&mut self, ui: &Ui, area: Rect) {
        let dpi = ui.ctx().pixels_per_point();
        // Quantize the width in logical pixels to avoid recreating textures
        // continuously during a native resize.
        let units = ((area.width() / 5. - 3.) / 8.).floor() * 8.;
        if units < 48. {
            return;
        }
        let width = (units * dpi).round().min(420.) as u32;
        let height = (width as f32 * 232. / 420.).round() as u32;
        let gap = (3. * dpi).round() as u32;
        if width != self.width || self.texture.is_none() {
            self.texture = Some(Self::build(ui.ctx(), width, height, gap));
            self.width = width;
        }
        let Some(tex) = &self.texture else {
            return;
        };
        let pos = area.center();
        paint(ui, tex, pos, Color32::WHITE);
        let x = (pos.x * dpi).round() / dpi;
        let half = tex.size_vec2().y / dpi / 2.;
        let y = pos.y - half - 9.;
        let bar = (1.65 * dpi).round() / dpi;
        let p = ui.painter();
        p.rect_filled(
            Rect::from_min_size(pos2(x - bar / 2., y + 4.), vec2(bar, half * 2. + 10.)),
            0,
            ACCENT,
        );
        p.add(Shape::convex_polygon(
            vec![
                pos2(x - 5., y),
                pos2(x + 5., y),
                pos2(x + 5., y + 5.),
                pos2(x, y + 10.),
                pos2(x - 5., y + 5.),
            ],
            ACCENT,
            Stroke::NONE,
        ));
    }
}
