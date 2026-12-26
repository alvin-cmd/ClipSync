use anyhow::{Result, bail};
use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::mpsc;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub struct Tray {
    hwnd: isize,
    style: i32,
    icon: TrayIcon,
    leave: MenuItem,
    leave_rx: mpsc::Receiver<()>,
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
        let open = MenuItem::new("Open ClipSync", true, None);
        let leave = MenuItem::new("Leave lobby", false, None);
        let quit = MenuItem::new("Quit ClipSync", true, None);
        let menu = Menu::with_items(&[&open, &leave, &PredefinedMenuItem::separator(), &quit])?;
        let icon = TrayIconBuilder::new()
            .with_tooltip("ClipSync")
            .with_icon(Icon::from_rgba(icon.rgba, icon.width, icon.height)?)
            .with_menu_on_left_click(false)
            .with_menu(Box::new(menu))
            .build()?;
        let (tx, leave_rx) = mpsc::channel();
        let (open_id, leave_id, quit_id) =
            (open.id().clone(), leave.id().clone(), quit.id().clone());
        let ctx = cc.egui_ctx.clone();
        let redraw = ctx.clone();
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            if event.id == open_id {
                show(hwnd, style);
            }
            if event.id == leave_id {
                let _ = tx.send(());
                show(hwnd, style);
            }
            if event.id == quit_id {
                show(hwnd, style);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ctx.request_repaint();
        }));
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                show(hwnd, style);
                redraw.request_repaint();
            }
        }));
        Ok(Self {
            hwnd,
            style,
            icon,
            leave,
            leave_rx,
        })
    }
    pub fn update(&self, in_room: bool, tip: &str) {
        self.leave.set_enabled(in_room);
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
    }
    pub fn leaving(&self) -> bool {
        self.leave_rx.try_recv().is_ok()
    }
}
