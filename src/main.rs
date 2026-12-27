#![cfg_attr(not(test), windows_subsystem = "windows")]

mod clips;
mod lobby;
mod recorder;
mod session;
mod shortcut;
mod tray;
mod ui;
mod window;

fn main() {
    if let Err(e) = run() {
        let message: Vec<u16> = format!("{e:#}").encode_utf16().chain([0]).collect();
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::*;
            MessageBoxW(
                std::ptr::null_mut(),
                message.as_ptr(),
                windows_sys::core::w!("ClipSync"),
                MB_ICONERROR,
            );
        }
    }
}

fn run() -> anyhow::Result<()> {
    use eframe::egui;
    // Both local reads can finish while Windows creates the GL context.
    let startup = ui::Startup::begin();
    let pixels = image::load_from_memory(include_bytes!("../assets/clipsync.ico"))?.into_rgba8();
    let icon = egui::IconData {
        width: pixels.width(),
        height: pixels.height(),
        rgba: pixels.into_raw(),
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(icon.clone())
            .with_inner_size(ui::WINDOW)
            .with_decorations(false)
            .with_min_inner_size([520.0, 480.0])
            .with_resizable(true)
            .with_maximize_button(true),
        vsync: true,
        hardware_acceleration: eframe::HardwareAcceleration::Preferred,
        renderer: eframe::Renderer::Glow,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "ClipSync",
        options,
        Box::new(move |cc| Ok(Box::new(ui::ClipSync::new(cc, icon, startup)?))),
    )
    .map_err(|e| anyhow::anyhow!("Could not open ClipSync. {e}"))
}
