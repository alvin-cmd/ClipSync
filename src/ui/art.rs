use super::style::{BASE, W};
use crate::recorder::Recorder;
use eframe::egui::{
    self, ColorImage, Context, Pos2, Rect, TextureHandle, TextureOptions, Ui, pos2,
};
use image::imageops::{self, FilterType};

// Render one texture texel per physical pixel. A bilinear GPU sample alone loses
// most of the logo when shrinking a 256 px original into a 50 px button.
pub struct Art {
    pub scale: f32,
    mark: TextureHandle,
    logos: Vec<TextureHandle>,
    backdrop: Option<TextureHandle>,
}

fn upload(ctx: &Context, name: &str, mut rgba: image::RgbaImage, width: f32) -> TextureHandle {
    let px = (width * ctx.pixels_per_point()).round().max(1.0) as u32;
    let height = (px as f32 * rgba.height() as f32 / rgba.width() as f32).round() as u32;
    // Filter in premultiplied alpha so edges remain clean on dark surfaces.
    for p in rgba.pixels_mut() {
        let alpha = u16::from(p[3]);
        for v in &mut p.0[..3] {
            *v = ((u16::from(*v) * alpha + 127) / 255) as u8;
        }
    }
    let pixels = imageops::resize(&rgba, px, height, FilterType::Lanczos3);
    ctx.load_texture(
        name,
        ColorImage::from_rgba_premultiplied([px as usize, height as usize], &pixels),
        TextureOptions::LINEAR,
    )
}

fn texture(ui: &Ui, tex: &TextureHandle, center: Pos2) {
    let scale = ui.ctx().pixels_per_point();
    let top_left = ((center.to_vec2() * scale - tex.size_vec2() * 0.5).round() / scale).to_pos2();
    let rect = Rect::from_min_size(top_left, tex.size_vec2() / scale);
    ui.painter().image(
        tex.id(),
        rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
}

impl Art {
    pub fn new(ctx: &Context) -> Self {
        let scale = ctx.pixels_per_point();
        let mark = upload(
            ctx,
            "ClipSync",
            image::load_from_memory(include_bytes!("../../assets/clipsync.ico"))
                .expect("app icon")
                .into_rgba8(),
            35.0,
        );
        let logos = [
            (
                include_bytes!("../../assets/recorders/nvidia.png").as_slice(),
                57.0,
            ),
            (
                include_bytes!("../../assets/recorders/discord.png").as_slice(),
                50.0,
            ),
            (
                include_bytes!("../../assets/recorders/medal.png").as_slice(),
                60.0,
            ),
            (
                include_bytes!("../../assets/recorders/obs.png").as_slice(),
                48.0,
            ),
            (
                include_bytes!("../../assets/recorders/steelseries.png").as_slice(),
                45.0,
            ),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (bytes, width))| {
            upload(
                ctx,
                &format!("recorder-{i}"),
                image::load_from_memory(bytes)
                    .expect("bundled logo")
                    .into_rgba8(),
                width,
            )
        })
        .collect();
        Self {
            scale,
            mark,
            logos,
            backdrop: None,
        }
    }

    pub fn brand(&self, ui: &Ui, center: Pos2) {
        texture(ui, &self.mark, center);
    }

    pub fn logo(&self, ui: &Ui, app: Recorder, center: Pos2) {
        texture(ui, &self.logos[app as usize], center);
    }

    pub fn backdrop(&mut self, ui: &Ui) {
        const WIDTH: f32 = 717.0;
        let tex = self.backdrop.get_or_insert_with(|| {
            let original = image::load_from_memory(include_bytes!("../../assets/replay.png"))
                .expect("bundled artwork")
                .into_rgb8();
            let w = (WIDTH * self.scale).round() as u32;
            let h = (w as f32 * original.height() as f32 / original.width() as f32).round() as u32;
            let mut background = imageops::resize(&original, w, h, FilterType::CatmullRom);
            // Feather only the seam with the solid window background.
            for (x, y, c) in background.enumerate_pixels_mut() {
                let blend = |a: f32| {
                    let a = a.clamp(0.0, 1.0);
                    a * a * (3.0 - 2.0 * a)
                };
                let opacity =
                    blend(x as f32 / (w as f32 * 0.39)) * blend((h - y) as f32 / (h as f32 * 0.37));
                for value in &mut c.0 {
                    *value =
                        (*value as f32 * opacity + BASE.r() as f32 * (1.0 - opacity)).round() as u8;
                }
            }
            ui.ctx().load_texture(
                "Replay",
                ColorImage::from_rgb([w as usize, h as usize], &background),
                TextureOptions::LINEAR,
            )
        });
        let size = tex.size_vec2() / self.scale;
        texture(ui, tex, pos2(W - size.x * 0.5, size.y * 0.5 - 12.0));
    }
}
