mod menu;
mod notice;

use anyhow::{Result, bail};
use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::{Foundation::POINT, UI::WindowsAndMessaging::*};

pub struct Tray {
    hwnd: isize,
    style: i32,
    icon: TrayIcon,
    tip: notice::Tip,
}

fn show(hwnd: isize, style: i32) {
    // Only the HWND supplied by eframe for this instance is touched.
    unsafe {
        SetWindowLongW(hwnd as _, GWL_EXSTYLE, style);
        if IsIconic(hwnd as _) != 0 {
            ShowWindow(hwnd as _, SW_RESTORE);
        }
        SetForegroundWindow(hwnd as _);
    }
}

impl Tray {
    pub fn new(cc: &eframe::CreationContext<'_>, icon: egui::IconData) -> Result<Self> {
        let RawWindowHandle::Win32(handle) = cc.window_handle()?.as_raw() else {
            bail!("Windows is required.")
        };
        let hwnd = handle.hwnd.get();
        let style = unsafe { GetWindowLongW(hwnd as _, GWL_EXSTYLE) };
        let icon = TrayIconBuilder::new()
            .with_tooltip("ClipSync")
            .with_icon(Icon::from_rgba(icon.rgba, icon.width, icon.height)?)
            .with_menu_on_left_click(false)
            .with_menu_on_right_click(false)
            .build()?;
        let owner = icon.window_handle() as isize;
        let ctx = cc.egui_ctx.clone();
        let tip = notice::Tip::new(ctx.clone());
        let dismiss = tip.dismisser();
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            let TrayIconEvent::Click {
                button,
                button_state: MouseButtonState::Up,
                position,
                ..
            } = event
            else {
                return;
            };
            let choice = match button {
                MouseButton::Left => Some(menu::Choice::Show),
                MouseButton::Right => menu::pick(
                    owner as _,
                    POINT {
                        x: position.x as i32,
                        y: position.y as i32,
                    },
                ),
                _ => None,
            };
            if let Some(action) = choice {
                dismiss();
                show(hwnd, style);
                if matches!(action, menu::Choice::Exit) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                ctx.request_repaint();
            }
        }));
        Ok(Self {
            hwnd,
            style,
            icon,
            tip,
        })
    }
    pub fn update(&self, tip: &str) {
        let _ = self.icon.set_tooltip(Some(tip));
    }
    pub fn hide(&self) {
        // A hidden HWND cannot consume pending WM_PAINT events. With eframe
        // that can keep the event loop polling after a scheduled repaint.
        // A minimized tool window leaves the taskbar and still drains events.
        unsafe {
            let tool = (self.style | WS_EX_TOOLWINDOW as i32) & !(WS_EX_APPWINDOW as i32);
            SetWindowLongW(self.hwnd as _, GWL_EXSTYLE, tool);
            ShowWindow(self.hwnd as _, SW_MINIMIZE);
        }
        self.tip.show();
    }
    pub fn poll(&self) {
        if self.tip.reopen() {
            show(self.hwnd, self.style);
        }
    }
}
