//! A short-lived, input-transparent top-level window on the game's monitor.
//! Independent of egui: the main window can be asleep in the system tray.
use ab_glyph::{Font, FontRef, ScaleFont, point};
use anyhow::{Result, ensure};
use resvg::{tiny_skia, usvg};
use serde::{Deserialize, Serialize};
use std::ptr::{null, null_mut};
use std::sync::{OnceLock, mpsc};
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT, SIZE},
    Graphics::Gdi::*,
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::*,
    },
};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum Corner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    pub corner: Corner,
    pub inset: u16,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            corner: Corner::TopLeft,
            inset: 112,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    Saved,
    Requested,
    Failed,
    Test,
}

impl Settings {
    pub fn notify(self, notice: Notice) {
        if !self.enabled || cfg!(test) {
            return;
        }
        static WORKER: OnceLock<mpsc::SyncSender<(Settings, Notice)>> = OnceLock::new();
        let tx = WORKER.get_or_init(|| {
            let (tx, rx) = mpsc::sync_channel(1);
            let _ = std::thread::Builder::new()
                .name("clip-banner".into())
                .spawn(move || {
                    while let Ok((settings, notice)) = rx.recv() {
                        let _ = show(settings, notice);
                    }
                });
            tx
        });
        let _ = tx.try_send((self, notice));
    }
}

fn artwork(notice: Notice, scale: f32) -> Result<tiny_skia::Pixmap> {
    let (title, color) = match notice {
        Notice::Saved => ("Clip saved", "#5ec992"),
        Notice::Requested => ("Clip requested", "#ff8439"),
        Notice::Failed => ("Save failed", "#ff8874"),
        Notice::Test => ("Banner preview", "#ff8439"),
    };
    let mark = include_str!("../assets/mark.svg");
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="226" height="62">
      <rect x=".5" y=".5" width="225" height="61" rx="13" fill="#141416" fill-opacity=".98" stroke="#424246"/>
      <g transform="translate(15 16) scale(.235)">{mark}</g>
      <circle cx="204" cy="31" r="4" fill="{color}"/>
    </svg>"##
    );
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default())?;
    let mut surface =
        tiny_skia::Pixmap::new((226. * scale).round() as u32, (62. * scale).round() as u32)
            .unwrap();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut surface.as_mut(),
    );
    let font = FontRef::try_from_slice(include_bytes!("../assets/fonts/Inter-SemiBold.ttf"))?;
    let width = surface.width() as usize;
    for (text, baseline, size, ink) in [
        ("ClipSync", 23., 14., [255, 146, 78]),
        (title, 44., 20., [247, 247, 248]),
    ] {
        let font = font.as_scaled(size * scale);
        let mut x = 56. * scale;
        for c in text.chars() {
            let id = font.glyph_id(c);
            if let Some(glyph) = font
                .outline_glyph(id.with_scale_and_position(font.scale(), point(x, baseline * scale)))
            {
                let origin = glyph.px_bounds().min;
                glyph.draw(|dx, dy, a| {
                    let i = ((origin.y as u32 + dy) as usize * width
                        + (origin.x as u32 + dx) as usize)
                        * 4;
                    if let Some(pixel) = surface.data_mut().get_mut(i..i + 4) {
                        for (v, target) in pixel.iter_mut().zip([ink[0], ink[1], ink[2], 255]) {
                            *v = (*v as f32 * (1. - a) + target as f32 * a).round() as u8;
                        }
                    }
                });
            }
            x += font.h_advance(id);
        }
    }
    Ok(surface)
}

fn place(
    settings: Settings,
    area: RECT,
    size: SIZE,
    scale: f32,
    occupied: &[RECT],
) -> Option<POINT> {
    let left = matches!(settings.corner, Corner::TopLeft | Corner::BottomLeft);
    let top = matches!(settings.corner, Corner::TopLeft | Corner::TopRight);
    let margin = (16. * scale).round() as i32;
    let x = if left {
        area.left + margin
    } else {
        area.right - margin - size.cx
    };
    if x < area.left || x + size.cx > area.right {
        return None;
    }
    let offset = (settings.inset.min(320) as f32 * scale).round() as i32;
    let room = area.bottom - area.top - size.cy - 2 * margin;
    if room < 0 {
        return None;
    }
    // Reserve room for overlays drawn inside the game. Also avoid small
    // topmost desktop windows that Windows can actually enumerate.
    for i in 0..=4 {
        let dy = margin + offset.min(room) + i * (size.cy + margin);
        let y = if top {
            area.top + dy
        } else {
            area.bottom - dy - size.cy
        };
        if y < area.top || y + size.cy > area.bottom {
            break;
        }
        if !occupied.iter().any(|r| {
            r.left < x + size.cx
                && r.right > x
                && r.top < y + size.cy + margin
                && r.bottom > y - margin
        }) {
            return Some(POINT { x, y });
        }
    }
    None
}

unsafe extern "system" fn collect(hwnd: HWND, param: isize) -> i32 {
    // EnumWindows calls synchronously on this thread. No titles or process
    // information are read, and only the rectangles live past this callback.
    unsafe {
        let mut r = RECT::default();
        if IsWindowVisible(hwnd) != 0
            && IsIconic(hwnd) == 0
            && GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TOPMOST as isize != 0
            && GetWindowRect(hwnd, &mut r) != 0
            && (1..=480).contains(&(r.bottom - r.top))
        {
            (*(param as *mut Vec<RECT>)).push(r);
        }
    }
    1
}

#[derive(Default)]
struct Layer {
    hwnd: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
}
impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.is_null() {
                DestroyWindow(self.hwnd);
            }
            if !self.old.is_null() {
                SelectObject(self.dc, self.old);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
        }
    }
}

fn show(settings: Settings, notice: Notice) -> Result<()> {
    // SAFETY: all handles are owned on this thread, and the DIB memory below
    // is sized from the same dimensions as the fully initialized pixmap.
    unsafe {
        let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        ensure!(GetMonitorInfoW(monitor, &mut info) != 0);
        let (mut dpi, mut y) = (96, 96);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut y);
        let scale = (dpi as f32 / 96.).clamp(1., 4.);
        let mut pixels = artwork(notice, scale)?;
        for p in pixels.data_mut().as_chunks_mut::<4>().0 {
            p.swap(0, 2);
        }
        let size = SIZE {
            cx: pixels.width() as i32,
            cy: pixels.height() as i32,
        };
        let mut busy = Vec::<RECT>::new();
        EnumWindows(Some(collect), std::ptr::addr_of_mut!(busy) as isize);
        let Some(mut point) = place(settings, info.rcWork, size, scale, &busy) else {
            return Ok(());
        };
        let mut layer = Layer {
            hwnd: CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW,
                windows_sys::core::w!("STATIC"),
                null(),
                WS_POPUP,
                point.x,
                point.y,
                size.cx,
                size.cy,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            ),
            ..Default::default()
        };
        ensure!(!layer.hwnd.is_null());
        // Fail closed: never show an unprotected fallback window.
        ensure!(SetWindowDisplayAffinity(layer.hwnd, WDA_EXCLUDEFROMCAPTURE) != 0);
        let mut affinity = 0;
        ensure!(
            GetWindowDisplayAffinity(layer.hwnd, &mut affinity) != 0
                && affinity == WDA_EXCLUDEFROMCAPTURE
        );
        layer.dc = CreateCompatibleDC(null_mut());
        ensure!(!layer.dc.is_null());
        let header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.cx,
                biHeight: -size.cy,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        layer.bitmap =
            CreateDIBSection(layer.dc, &header, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        ensure!(!layer.bitmap.is_null() && !bits.is_null());
        std::ptr::copy_nonoverlapping(pixels.data().as_ptr(), bits.cast(), pixels.data().len());
        layer.old = SelectObject(layer.dc, layer.bitmap);
        ensure!(!layer.old.is_null());
        let end = point.x;
        let left = matches!(settings.corner, Corner::TopLeft | Corner::BottomLeft);
        let motion = crate::window::motion_enabled();
        let start = Instant::now();
        let mut visible = false;
        loop {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
            let t = start.elapsed().as_secs_f32();
            if t >= 2.45 {
                break;
            }
            if visible && (0.25..2.23).contains(&t) {
                std::thread::sleep(Duration::from_millis(32));
                continue;
            }
            let a = if !motion {
                1.
            } else if t < 0.25 {
                1. - (1. - t / 0.25).powi(3)
            } else {
                1. - ((t - 2.23).max(0.) / 0.22).powi(2)
            };
            point.x = end + ((if left { -1. } else { 1. }) * (1. - a) * size.cx as f32) as i32;
            // Keep the slide off adjacent monitors, even on a secondary display.
            let shown = if left {
                (point.x - info.rcWork.left).min(0).unsigned_abs() as i32
            } else {
                (point.x + size.cx - info.rcWork.right).max(0)
            };
            let src = POINT {
                x: if left { shown } else { 0 },
                y: 0,
            };
            let dest = POINT {
                x: point.x.max(info.rcWork.left),
                y: point.y,
            };
            let crop = SIZE {
                cx: size.cx - shown,
                cy: size.cy,
            };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: (255. * a) as u8,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            ensure!(
                UpdateLayeredWindow(
                    layer.hwnd,
                    null_mut(),
                    &dest,
                    &crop,
                    layer.dc,
                    &src,
                    0,
                    &blend,
                    ULW_ALPHA
                ) != 0
            );
            if !visible {
                ShowWindow(layer.hwnd, SW_SHOWNOACTIVATE);
                visible = true;
            }
            std::thread::sleep(Duration::from_millis(12));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn avoid_recorder_and_keep_banner_on_the_game_monitor() {
        let bounds = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        let size = SIZE { cx: 226, cy: 62 };
        let mut settings = Settings::default();
        let p = place(settings, bounds, size, 1., &[]).unwrap();
        assert_eq!((p.x, p.y), (-1904, 128));
        let other = RECT {
            left: -1920,
            top: 0,
            right: -1500,
            bottom: 165,
        };
        assert!(place(settings, bounds, size, 1., &[other]).unwrap().y > 165);
        settings.corner = Corner::BottomRight;
        let p = place(settings, bounds, size, 1., &[]).unwrap();
        assert_eq!((p.x, p.y), (-242, 890));
        for n in [
            Notice::Saved,
            Notice::Requested,
            Notice::Failed,
            Notice::Test,
        ] {
            assert_eq!(artwork(n, 1.25).unwrap().width(), 283);
        }
    }

    #[test]
    #[ignore = "Displays the test banner on an interactive Windows desktop"]
    fn native_banner() -> Result<()> {
        show(Settings::default(), Notice::Test)
    }
}
