//! Windows owns the banner, notification center and do-not-disturb policy.
//! MSIX already provides an identity. Only portable builds register one.
use anyhow::{Context, Result};
use eframe::egui;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
};
use windows::{
    Data::Xml::Dom::XmlDocument,
    Foundation::TypedEventHandler,
    UI::Notifications::{
        NotificationMirroring, NotificationSetting, ToastActivatedEventArgs, ToastNotification,
        ToastNotificationManager, ToastNotifier,
    },
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::{HSTRING, IInspectable, Interface},
};

const APP_ID: &str = "ClipSync.Desktop";
const OPT_OUT: &str = "tray-tip.dismissed";

enum Command {
    Show,
    Dismiss,
    Stop,
}

pub(super) struct Tip {
    send: mpsc::Sender<Command>,
    open: mpsc::Receiver<()>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Tip {
    pub fn new(ctx: egui::Context) -> Self {
        let (send, commands) = mpsc::channel();
        let (restore, open) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("tray-notification".into())
            .spawn(move || {
                // Defer all shell work and registration until the first tray minimize.
                let mut active = None;
                let mut initialized = false;
                for cmd in commands {
                    drop(active.take());
                    match cmd {
                        Command::Stop => break,
                        Command::Dismiss => continue,
                        Command::Show => {}
                    }
                    if !initialized {
                        initialized = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
                        if !initialized {
                            continue;
                        }
                    }
                    if let Ok(dir) = crate::profile::directory() {
                        active = Banner::show(&dir, restore.clone(), ctx.clone())
                            .ok()
                            .flatten();
                    }
                }
                drop(active);
                if initialized {
                    unsafe { RoUninitialize() };
                }
            })
            .ok();
        Self { send, open, worker }
    }
    pub fn show(&self) {
        let _ = self.send.send(Command::Show);
    }
    pub fn dismisser(&self) -> impl Fn() + Send + Sync + 'static + use<> {
        let tx = self.send.clone();
        move || {
            let _ = tx.send(Command::Dismiss);
        }
    }
    pub fn reopen(&self) -> bool {
        self.open.try_recv().is_ok()
    }
}

impl Drop for Tip {
    fn drop(&mut self) {
        let _ = self.send.send(Command::Stop);
        if let Some(task) = self.worker.take() {
            // The Windows notification service can stall during logoff.
            // Give the worker time to hide the toast but don't strand Exit.
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(250);
            while !task.is_finished() && std::time::Instant::now() < deadline {
                thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    }
}

struct Banner {
    sender: ToastNotifier,
    toast: ToastNotification,
}

impl Drop for Banner {
    fn drop(&mut self) {
        let _ = self.sender.Hide(&self.toast);
    }
}

fn graphic(path: &Path, svg: &str, scale: u32) -> Result<()> {
    use resvg::{tiny_skia, usvg};
    if let Ok(info) = fs::symlink_metadata(path) {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        anyhow::ensure!(
            info.is_file() && info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "Invalid tray artwork path."
        );
        return Ok(());
    }
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default())?;
    let size = tree.size().to_int_size();
    let mut surface = tiny_skia::Pixmap::new(size.width() * scale, size.height() * scale)
        .context("Tray guide dimensions")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale as f32, scale as f32),
        &mut surface.as_mut(),
    );
    let mut pixels = image::RgbaImage::new(surface.width(), surface.height());
    for (out, p) in pixels.pixels_mut().zip(surface.pixels()) {
        let rgba = p.demultiply();
        *out = image::Rgba([rgba.red(), rgba.green(), rgba.blue(), rgba.alpha()]);
    }
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().context("Tray folder")?)?;
    pixels.write_to(temp.as_file_mut(), image::ImageFormat::Png)?;
    temp.persist_noclobber(path)?;
    Ok(())
}

fn artwork(dir: &Path) -> Result<(PathBuf, PathBuf)> {
    let icon = dir.join("mark.png");
    let guide = dir.join("tray-guide-v1.png");
    let mark = include_str!("../../assets/mark.svg");
    graphic(&icon, mark, 1)?;
    let source = include_str!("../../assets/tray-guide.svg").replace("<!-- mark -->", mark);
    graphic(&guide, &source, 3)?;
    Ok((icon, guide))
}

fn uri(path: &Path, packaged: bool) -> Result<String> {
    if packaged {
        let file = path
            .file_name()
            .and_then(|n| n.to_str())
            .context("Tray art name")?;
        anyhow::ensure!(matches!(file, "mark.png" | "tray-guide-v1.png"));
        return Ok(format!("ms-appdata:///local/ClipSync/{file}"));
    }
    let url = url::Url::from_file_path(path)
        .ok()
        .context("Tray art path")?;
    Ok(url.as_str().replace('&', "&amp;"))
}

fn xml(icon: &Path, guide: &Path, packaged: bool) -> Result<String> {
    Ok(format!(
        r#"<toast launch="open">
 <visual><binding template="ToastGeneric">
  <text>ClipSync is in the system tray</text>
  <text>Click the orange icon to reopen ClipSync. If it’s hidden, click the arrow by the clock first.</text>
  <image placement="appLogoOverride" src="{}"/>
  <image src="{}" alt="Open hidden icons, then click the ClipSync icon."/>
 </binding></visual>
 <audio silent="true"/>
 <actions>
  <action content="Hide" arguments="hide"/>
  <action content="Don’t show again" arguments="mute"/>
 </actions>
</toast>"#,
        uri(icon, packaged)?,
        uri(guide, packaged)?
    ))
}

fn activate(action: &str, dir: &Path) -> bool {
    match action {
        "open" => true,
        "mute" => {
            if let Ok(_guard) = crate::clips::pin_folder(dir) {
                // Never truncate an existing file or follow a replaced link.
                let _ = fs::File::create_new(dir.join(OPT_OUT));
            }
            false
        }
        _ => false,
    }
}

impl Banner {
    fn show(dir: &Path, restore: mpsc::Sender<()>, ctx: egui::Context) -> Result<Option<Self>> {
        let _parent = crate::clips::pin_folder(dir.parent().context("Missing app data")?)?;
        if let Err(e) = fs::create_dir(dir)
            && e.kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err(e.into());
        }
        let _dir = crate::clips::pin_folder(dir)?;
        if fs::symlink_metadata(dir.join(OPT_OUT)).is_ok() {
            return Ok(None);
        }
        let (icon, guide) = artwork(dir)?;
        let packaged = crate::profile::packaged()?;
        let sender = if packaged {
            ToastNotificationManager::CreateToastNotifier()?
        } else {
            let key = windows_registry::CURRENT_USER
                .create(format!(r"Software\Classes\AppUserModelId\{APP_ID}"))?;
            for (name, value) in [
                ("DisplayName", "ClipSync"),
                ("IconUri", icon.to_str().context("Icon path")?),
            ] {
                if key.get_string(name).as_deref().ok() != Some(value) {
                    key.set_string(name, value)?;
                }
            }
            ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?
        };
        if sender.Setting()? != NotificationSetting::Enabled {
            return Ok(None);
        }
        let doc = XmlDocument::new()?;
        doc.LoadXml(&HSTRING::from(xml(&icon, &guide, packaged)?))?;
        let toast = ToastNotification::CreateToastNotification(&doc)?;
        toast.SetTag(&HSTRING::from("tray-tip"))?;
        toast.SetNotificationMirroring(NotificationMirroring::Disabled)?;
        toast.SetExpiresOnReboot(true)?;
        let target = dir.to_owned();
        toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
            move |_, args| {
                if let Some(value) = args.as_ref()
                    && let Ok(event) = value.cast::<ToastActivatedEventArgs>()
                    && activate(&event.Arguments()?.to_string_lossy(), &target)
                {
                    let _ = restore.send(());
                    ctx.request_repaint();
                }
                Ok(())
            },
        ))?;
        sender.Show(&toast)?;
        Ok(Some(Self { sender, toast }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tray_buttons_and_guide_are_local_to_the_profile() -> Result<()> {
        let dir = tempfile::Builder::new().prefix("clips & test ").tempdir()?;
        let (icon, guide) = artwork(dir.path())?;
        let text = xml(&icon, &guide, false)?;
        let msix = xml(&icon, &guide, true)?;
        assert!(msix.contains("ms-appdata:///local/ClipSync/mark.png"));
        assert!(msix.contains("ms-appdata:///local/ClipSync/tray-guide-v1.png"));
        assert!(!msix.contains("file:"));
        assert!(text.contains("&amp;"));
        assert_eq!(image::image_dimensions(guide)?, (984, 312));
        assert!(activate("open", dir.path()));
        assert!(!activate("hide", dir.path()));
        assert!(!dir.path().join(OPT_OUT).exists());
        assert!(!activate("mute", dir.path()));
        assert!(dir.path().join(OPT_OUT).exists());
        fs::write(dir.path().join(OPT_OUT), b"existing")?;
        assert!(!activate("mute", dir.path()));
        assert_eq!(fs::read(dir.path().join(OPT_OUT))?, b"existing");
        assert!(Banner::show(dir.path(), mpsc::channel().0, egui::Context::default())?.is_none());
        Ok(())
    }
}
