//! Windows owns the resize loop, caption drag, system menu and Snap flyout.
//! winit's undecorated HWND still has its native sizing and maximize styles.
use anyhow::{Result, bail};
use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::ScreenToClient},
    UI::{
        Controls::MARGINS,
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::*,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

pub const BAR: f32 = 52.0;
pub const BUTTON: f32 = 48.0;
pub const SETTINGS_WIDTH: f32 = 64.;
pub const PRIVACY_LEFT: f32 = 139.;
pub const PRIVACY_WIDTH: f32 = 101.;
const ID: usize = 0x4353;

// A resume can be delivered before the UI draws another frame. Invalidate
// queued input, pending connections and recorder work in the native callback.
static POWER: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy)]
pub(crate) struct PowerEpoch(usize);

impl Default for PowerEpoch {
    fn default() -> Self {
        Self(POWER.load(Ordering::Acquire))
    }
}

impl PowerEpoch {
    #[cfg(test)]
    pub(crate) fn stale() -> Self {
        Self(Self::default().0.wrapping_sub(1))
    }

    pub(crate) fn current(self) -> bool {
        self.0 == POWER.load(Ordering::Acquire)
    }
}

pub fn motion_enabled() -> bool {
    let mut enabled = 1_i32;
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut enabled as *mut i32).cast(),
            0,
        );
    }
    enabled != 0
}

#[derive(Clone, Copy, Default)]
pub struct Caption {
    pub over: bool,
    pub down: bool,
}

struct Hook {
    ctx: egui::Context,
    state: Cell<Caption>,
}

impl Hook {
    fn update(&self, over: bool, down: bool) {
        let s = Caption { over, down };
        let prev = self.state.replace(s);
        if prev.over != over || prev.down != down {
            self.ctx.data_mut(|d| d.insert_temp(egui::Id::new(ID), s));
            self.ctx.request_repaint();
        }
    }
}

pub fn caption(ctx: &egui::Context) -> Caption {
    ctx.data(|d| d.get_temp(egui::Id::new(ID)))
        .unwrap_or_default()
}

pub fn install(cc: &eframe::CreationContext<'_>) -> Result<()> {
    let RawWindowHandle::Win32(h) = cc.window_handle()?.as_raw() else {
        bail!("Windows is required.")
    };
    let hwnd = h.hwnd.get() as HWND;
    let hook = Box::into_raw(Box::new(Hook {
        ctx: cc.egui_ctx.clone(),
        state: Cell::default(),
    }));
    // The subclass and its data belong to this window's UI thread until WM_NCDESTROY.
    unsafe {
        if SetWindowSubclass(hwnd, Some(proc), ID, hook as usize) == 0 {
            drop(Box::from_raw(hook));
            bail!("Could not install the ClipSync window frame.");
        }
        let margins = MARGINS {
            cxLeftWidth: 0,
            cxRightWidth: 0,
            cyTopHeight: 1,
            cyBottomHeight: 0,
        };
        DwmExtendFrameIntoClientArea(hwnd, &margins);
        for (attr, value) in [
            (DWMWA_USE_IMMERSIVE_DARK_MODE, 1i32),
            (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND),
            (DWMWA_BORDER_COLOR, 0x00312e2b),
        ] {
            DwmSetWindowAttribute(
                hwnd,
                attr as u32,
                (&value as *const i32).cast(),
                size_of::<i32>() as u32,
            );
        }
    }
    Ok(())
}

fn hit(x: f32, y: f32, w: f32, h: f32, max: bool) -> u32 {
    if !max {
        let left = x < 6.0;
        let right = x >= w - 6.0;
        let top = y < 5.0;
        let bottom = y >= h - 6.0;
        match (left, right, top, bottom) {
            (true, _, true, _) => return HTTOPLEFT,
            (_, true, true, _) => return HTTOPRIGHT,
            (true, _, _, true) => return HTBOTTOMLEFT,
            (_, true, _, true) => return HTBOTTOMRIGHT,
            (true, ..) => return HTLEFT,
            (_, true, ..) => return HTRIGHT,
            (_, _, true, _) => return HTTOP,
            (_, _, _, true) => return HTBOTTOM,
            _ => {}
        }
    }
    if y >= BAR {
        return HTCLIENT;
    }
    if (PRIVACY_LEFT..PRIVACY_LEFT + PRIVACY_WIDTH).contains(&x) && (11. ..41.).contains(&y) {
        return HTCLIENT;
    }
    let offset = w - x;
    if offset > BUTTON && offset <= 2.0 * BUTTON {
        HTMAXBUTTON
    } else if offset <= 3.0 * BUTTON + SETTINGS_WIDTH {
        HTCLIENT
    } else {
        HTCAPTION
    }
}

fn region(hwnd: HWND, l: LPARAM, screen: bool) -> u32 {
    // Sign extension matters on displays to the left of the primary.
    let mut p = POINT {
        x: l as i16 as i32,
        y: (l >> 16) as i16 as i32,
    };
    let mut r = RECT::default();
    unsafe {
        if screen {
            ScreenToClient(hwnd, &mut p);
        }
        GetClientRect(hwnd, &mut r);
        let s = GetDpiForWindow(hwnd).max(1) as f32 / 96.0;
        hit(
            p.x as f32 / s,
            p.y as f32 / s,
            r.right as f32 / s,
            r.bottom as f32 / s,
            IsZoomed(hwnd) != 0,
        )
    }
}

unsafe extern "system" fn proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    // No exclusive borrow is held across a re-entrant Windows callback.
    unsafe {
        let hook = &*(data as *const Hook);
        let state = hook.state.get();
        match msg {
            WM_POWERBROADCAST if matches!(w as u32, PBT_APMSUSPEND | PBT_APMRESUMEAUTOMATIC) => {
                POWER.fetch_add(1, Ordering::AcqRel);
                hook.ctx.request_repaint();
            }
            WM_ENDSESSION if w != 0 => {
                POWER.fetch_add(1, Ordering::AcqRel);
            }
            WM_SETTINGCHANGE => {
                let animate = motion_enabled();
                hook.ctx
                    .style_mut(|s| s.animation_time = if animate { 0.12 } else { 0.0 });
                hook.ctx.request_repaint();
            }
            WM_NCHITTEST => return region(hwnd, l, true) as LRESULT,
            WM_NCMOUSEMOVE => {
                let over = w as u32 == HTMAXBUTTON;
                hook.update(over, state.down);
                if over && !state.over {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE | TME_NONCLIENT,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut track);
                }
                // Default handling is required for Windows 11 Snap Layouts.
            }
            WM_NCMOUSELEAVE => hook.update(false, state.down),
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if w as u32 == HTMAXBUTTON => {
                hook.update(true, true);
                SetCapture(hwnd);
                return 0;
            }
            WM_MOUSEMOVE if state.down => {
                hook.update(region(hwnd, l, false) == HTMAXBUTTON, true);
                return 0;
            }
            WM_LBUTTONUP | WM_NCLBUTTONUP if state.down => {
                let activate = region(hwnd, l, msg == WM_NCLBUTTONUP) == HTMAXBUTTON;
                hook.update(false, false);
                ReleaseCapture();
                if activate {
                    let command = if IsZoomed(hwnd) != 0 {
                        SC_RESTORE
                    } else {
                        SC_MAXIMIZE
                    };
                    PostMessageW(hwnd, WM_SYSCOMMAND, command as usize, 0);
                }
                return 0;
            }
            WM_CANCELMODE | WM_CAPTURECHANGED => hook.update(false, false),
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(proc), id);
                drop(Box::from_raw(data as *mut Hook));
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn caption_keeps_the_native_resize_and_snap_targets() {
        for (x, y, part) in [
            (1., 1., HTTOPLEFT),
            (960., 26., HTCLIENT),
            (928., 26., HTMAXBUTTON),
            (882., 26., HTCLIENT),
            (826., 26., HTCLIENT),
            (781., 26., HTCAPTION),
            (81., 22., HTCAPTION),
            (600., 50., HTCAPTION),
            (620., 100., HTCLIENT),
            (999., 650., HTRIGHT),
            (999., 659., HTBOTTOMRIGHT),
        ] {
            assert_eq!(hit(x, y, 1000., 660., false), part);
        }
        assert_eq!(hit(1., 1., 1000., 660., true), HTCAPTION);
        for width in [520., 1024., 1920.] {
            let gear = width - 3. * BUTTON - SETTINGS_WIDTH / 2.;
            for maximized in [false, true] {
                assert_eq!(
                    hit(PRIVACY_LEFT + 1., 26., width, 660., maximized),
                    HTCLIENT
                );
                assert_eq!(
                    hit(PRIVACY_LEFT + PRIVACY_WIDTH, 26., width, 660., maximized),
                    HTCAPTION
                );
                assert_eq!(hit(gear, 26., width, 660., maximized), HTCLIENT);
                assert_eq!(hit(gear - 34., 26., width, 660., maximized), HTCAPTION);
            }
        }
    }
}
