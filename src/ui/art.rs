//! DPI-specific textures. Every resize starts at the source SVG or source frame.
use super::style::ACCENT;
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
    Restore,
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
    Folder,
    Plus,
    Info,
    Shield,
    Clipboard,
    Play,
    Pause,
    Success,
    Unlock,
    Crown,
    More,
    Clips,
    Scissors,
    Split,
    Wave,
    Cursor,
    Trash,
    Undo,
    Redo,
    Volume,
    Muted,
    StepBack,
    StepNext,
    Save,
    Remove,
    Exit,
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
            Restore => include_str!("../../assets/icons/restore.svg"),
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
            Folder => include_str!("../../assets/icons/folder.svg"),
            Settings => include_str!("../../assets/icons/settings.svg"),
            Plus => include_str!("../../assets/icons/plus.svg"),
            Info => include_str!("../../assets/icons/info.svg"),
            Shield => include_str!("../../assets/icons/shield-check.svg"),
            Clipboard => include_str!("../../assets/icons/clipboard.svg"),
            Play => include_str!("../../assets/icons/play.svg"),
            Pause => include_str!("../../assets/icons/pause.svg"),
            Success => include_str!("../../assets/icons/circle-check.svg"),
            Unlock => include_str!("../../assets/icons/lock-keyhole-open.svg"),
            Crown => include_str!("../../assets/icons/crown.svg"),
            More => include_str!("../../assets/icons/ellipsis.svg"),
            Clips => include_str!("../../assets/icons/clips.svg"),
            Scissors => include_str!("../../assets/icons/clip.svg"),
            Split => include_str!("../../assets/icons/split.svg"),
            Wave => include_str!("../../assets/icons/wave.svg"),
            Cursor => include_str!("../../assets/icons/cursor.svg"),
            Trash => include_str!("../../assets/icons/trash.svg"),
            Undo => include_str!("../../assets/icons/undo.svg"),
            Redo => include_str!("../../assets/icons/redo.svg"),
            Volume => include_str!("../../assets/icons/volume.svg"),
            Muted => include_str!("../../assets/icons/muted.svg"),
            StepBack => include_str!("../../assets/icons/stepback.svg"),
            StepNext => include_str!("../../assets/icons/stepnext.svg"),
            Save => include_str!("../../assets/icons/save.svg"),
            Remove => include_str!("../../assets/icons/user-minus.svg"),
            Exit => include_str!("../../assets/icons/log-out.svg"),
        }
    }
}

fn vector(glyph: Glyph, width: u32) -> ColorImage {
    let stroke = match glyph {
        Close | Max | Minus | Restore => "1.55",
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

/// Seven instants of a single encounter, rendered from three linked cameras.
/// The game and its renderer are not shipped. Only one resolution of the atlas is kept on the GPU.
#[derive(Default)]
pub struct Timeline {
    ready: Option<ColorImage>,
    texture: Option<TextureHandle>,
    start: Option<f64>,
}

impl Timeline {
    fn decode(high: bool) -> ColorImage {
        let data: &[u8] = if high {
            include_bytes!("../../assets/timeline/formation.png")
        } else {
            include_bytes!("../../assets/timeline/formation-compact.png")
        };
        let pixels = image::load_from_memory(data)
            .expect("bundled replay atlas")
            .into_rgb8();
        let size = [pixels.width() as usize, pixels.height() as usize];
        ColorImage::from_rgb(size, &pixels)
    }

    pub fn preload() -> Self {
        let dpi = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForSystem() };
        Self {
            ready: Some(Self::decode(dpi > 120)),
            ..Self::default()
        }
    }

    pub fn restart(&mut self) {
        self.start = None;
    }

    pub fn draw(&mut self, ui: &Ui, area: Rect) {
        use super::style::{motion, px, r, rect, snap};
        if !ui.is_rect_visible(area) || area.width() < 220. || area.height() < 74. {
            return;
        }
        // For 100–125% desktops the smaller source is already larger than
        // every rendered thumbnail. Upgrade once if the window crosses monitors.
        let high = ui.ctx().pixels_per_point() > 1.25;
        if self
            .texture
            .as_ref()
            .is_none_or(|tex| high && tex.size()[0] < 7 * 256)
        {
            let frame = self
                .ready
                .take()
                .filter(|image| !high || image.width() >= 7 * 256)
                .unwrap_or_else(|| Self::decode(high));
            self.texture = Some(
                ui.ctx()
                    .load_texture("Hangar", frame, TextureOptions::LINEAR),
            );
        }
        let tex = self.texture.as_ref().unwrap();
        let area = rect(ui, area);
        let y = area.center().y;
        let gap = px(ui, 3.);
        let h = px(ui, ((area.height() - 2. * gap - 19.) / 3.).clamp(23., 72.));
        let w = px(ui, (h * 16. / 9.).clamp(area.width() / 6.1, 128.));
        let top = px(ui, y - 1.5 * h - gap + 2.);
        let now = ui.input(|i| i.time);
        let elapsed = (now - *self.start.get_or_insert(now)) as f32;
        let playing = motion(ui);
        // One short entrance. Once settled the playhead follows the pointer,
        // with no frame timer or video decoder left running while idle.
        let entrance = if playing {
            (elapsed / 1.45).clamp(0., 1.)
        } else {
            1.
        };
        let scrub = if playing {
            ui.input(|i| i.pointer.hover_pos())
                .filter(|p| area.contains(*p))
        } else {
            None
        };
        let pos = scrub.map(|p| ((p.x - area.left()) / area.width()).clamp(0.10, 0.94));
        let hover = super::style::tween(ui, ui.id().with("scrub"), pos.is_some());
        let last = ui.id().with("scrub-location");
        if let Some(v) = pos {
            ui.ctx().data_mut(|d| d.insert_temp(last, v));
        }
        let seek = ui.ctx().data(|d| d.get_temp::<f32>(last)).unwrap_or(0.56);
        let origin = 0.56 - 0.31 * (1. - entrance).powi(3);
        if entrance < 1. {
            ui.ctx().request_repaint();
        }
        let cursor = origin + (seek - origin) * hover;
        let rail = px(ui, area.left() + cursor * area.width());
        let middle = area.center().x + (0.56 - cursor) * 0.43 * w;
        let p = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));

        // Vertex alpha provides continuous light falloff across the joins.
        let mut mesh = Mesh::with_texture(tex.id());
        let uv_padding = vec2(0.5 / tex.size_vec2().x, 0.5 / tex.size_vec2().y);
        for row in 0..3 {
            for col in 0..7 {
                let left = px(ui, middle + (col as f32 - 3.) * (w + gap) - w / 2.);
                let y = top + row as f32 * (h + gap);
                if left + w <= area.left() || left >= area.right() {
                    continue;
                }
                let start = mesh.vertices.len() as u32;
                for i in 0..=8 {
                    let k = i as f32 / 8.;
                    let x = left + k * w;
                    let edge = ((x - area.left()).min(area.right() - x) / (area.width() * 0.22))
                        .clamp(0., 1.);
                    let a = edge * edge * (3. - 2. * edge);
                    let strength = (if row == 1 { 0.98 } else { 0.84 }) * a;
                    let u = (col as f32 + k) / 7. + uv_padding.x * (1. - k * 2.);
                    // Feather only the two outer edges. Internal film cuts stay crisp.
                    let steps = if row == 1 { 1 } else { 10 };
                    for n in 0..=steps {
                        let j = n as f32 / steps as f32;
                        let fade = match row {
                            0 => (j * 2.45).min(1.),
                            2 => ((1. - j) * 2.45).min(1.),
                            _ => 1.,
                        };
                        let alpha = strength * fade * fade * (3. - 2. * fade);
                        let k = (h / w * 16. / 9.).min(1.);
                        let v =
                            (row as f32 + 0.5 + (j - 0.5) * k) / 3. + uv_padding.y * (1. - j * 2.);
                        mesh.vertices.push(epaint::Vertex {
                            pos: pos2(x, y + h * j),
                            uv: pos2(u, v),
                            color: Color32::WHITE.gamma_multiply(alpha),
                        });
                        if i > 0 && n > 0 {
                            let stride = steps + 1;
                            let s = start + stride * i + n;
                            mesh.add_triangle(s - stride - 1, s - stride, s - 1);
                            mesh.add_triangle(s - 1, s - stride, s);
                        }
                    }
                }
            }
        }
        p.add(mesh);
        let handle = snap(ui, pos2(rail, top - 10.));
        let width = px(ui, 1.8);
        let bar = rect(
            ui,
            r(rail - width / 2., top - 3., width, h * 3. + gap * 2. + 10.),
        );
        p.rect_filled(
            bar.expand2(vec2(px(ui, 1.), 0.)),
            0,
            Color32::from_black_alpha(78),
        );
        p.rect_filled(bar, 0, ACCENT);
        p.add(Shape::convex_polygon(
            [(-6., 0.), (6., 0.), (6., 6.), (0., 12.), (-6., 6.)]
                .into_iter()
                .map(|(x, y)| handle + vec2(x, y))
                .collect(),
            ACCENT,
            Stroke::NONE,
        ));
    }
}
