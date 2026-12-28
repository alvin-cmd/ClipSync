#![cfg_attr(not(test), windows_subsystem = "windows")]

mod banner;
mod clips;
mod lobby;
mod profile;
mod recorder;
mod session;
mod shortcut;
mod tray;
mod ui;
mod window;

// One set of global shortcuts, one owner of a profile's inbox and settings.
// The kernel releases this reference even when ClipSync is force-closed.
struct Instance {
    _handle: std::os::windows::io::OwnedHandle,
}

impl Instance {
    fn acquire(profile: &std::ffi::OsStr) -> anyhow::Result<Self> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        use std::os::windows::io::FromRawHandle;
        use windows_sys::Win32::{
            Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
            System::Threading::CreateMutexW,
        };
        let mut hash = DefaultHasher::new();
        profile.to_string_lossy().to_lowercase().hash(&mut hash);
        let name: Vec<_> = format!(r"Local\ClipSync.Desktop.{:016x}", hash.finish())
            .encode_utf16()
            .chain([0])
            .collect();
        // SAFETY: name is NUL terminated. A successful call returns a new
        // handle for the caller even when the object already exists.
        let (raw, error) = unsafe {
            let raw = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            (raw, GetLastError())
        };
        anyhow::ensure!(
            !raw.is_null(),
            "Couldn’t check for another copy of ClipSync."
        );
        let handle = unsafe { std::os::windows::io::OwnedHandle::from_raw_handle(raw) };
        anyhow::ensure!(
            error != ERROR_ALREADY_EXISTS,
            "ClipSync is already running. Check the system tray to reopen it."
        );
        Ok(Self { _handle: handle })
    }
}

#[test]
fn profile_instance_guard_releases_for_restart() -> anyhow::Result<()> {
    let folder = tempfile::tempdir()?;
    let profile = folder.path().as_os_str();
    let first = Instance::acquire(profile)?;
    assert!(Instance::acquire(profile).is_err());
    drop(first);
    Instance::acquire(profile)?;
    Ok(())
}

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
    let _instance = Instance::acquire(&std::env::var_os("LOCALAPPDATA").unwrap_or_default())?;
    profile::directory()?;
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
