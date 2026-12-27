use super::Capture;
use anyhow::{Context, Result, bail, ensure};
use std::fs::{self, File};
use std::os::windows::{
    ffi::OsStrExt,
    fs::{MetadataExt, OpenOptionsExt},
};
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::{Duration, SystemTime};
use windows::Win32::{System::Com::*, UI::Shell::*};
use windows::core::w;
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
};

pub(super) const MAX_BYTES: u64 = 512 * 1024 * 1024;

fn inbox_path() -> Result<PathBuf> {
    let path =
        PathBuf::from(std::env::var_os("LOCALAPPDATA").context("Local app data is unavailable.")?)
            .join("ClipSync")
            .join("Inbox");
    Ok(path)
}

pub fn inbox() -> Result<PathBuf> {
    let path = inbox_path()?;
    fs::create_dir_all(&path)?;
    Ok(path)
}

fn local(path: &Path) -> bool {
    matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
        && path.is_absolute()
        && !path.as_os_str().to_string_lossy()[2..].contains(':')
}

pub(super) fn check_folder(path: &Path) -> Result<()> {
    ensure!(
        local(path) && path.parent().is_some(),
        "Choose a local recorder folder."
    );
    ensure!(
        path.ancestors().all(|p| fs::symlink_metadata(p)
            .is_ok_and(|m| m.is_dir() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)),
        "Use a local folder without links."
    );
    ensure!(
        !path.starts_with(inbox_path()?),
        "Choose the recorder’s output folder, outside the inbox."
    );
    Ok(())
}

fn extension(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?;
    ["mp4", "mov", "mkv", "webm"]
        .into_iter()
        .find(|x| x.eq_ignore_ascii_case(ext))
}

pub(super) fn valid_container(ext: &str, head: &[u8; 12]) -> bool {
    match ext {
        "mp4" | "mov" => &head[4..8] == b"ftyp",
        "webm" | "mkv" => head.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]),
        _ => false,
    }
}

pub(super) struct Clip {
    pub path: PathBuf,
    pub size: u64,
    pub ext: &'static str,
    // Keep the reviewed file read-only until approval. A path alone could
    // be replaced between showing the review and opening the transfer.
    _guard: File,
}

impl Clip {
    pub fn open(path: PathBuf) -> Result<Self> {
        use std::io::Read;
        let ext = extension(&path).context("Choose an MP4, MOV, MKV or WebM video.")?;
        ensure!(local(&path), "Choose a local file.");
        let mut file = File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&path)
            .context("Close the editor or wait for the clip to finish saving.")?;
        let info = file.metadata()?;
        ensure!(
            info.is_file() && info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "Choose a video file, not a shortcut."
        );
        let size = info.len();
        ensure!(
            (12..=MAX_BYTES).contains(&size),
            "Choose a finished video up to 512 MB."
        );
        let mut head = [0; 12];
        file.read_exact(&mut head)?;
        ensure!(
            valid_container(ext, &head),
            "The file doesn’t look like a supported video."
        );
        Ok(Self {
            path,
            size,
            ext,
            _guard: file,
        })
    }
}

fn candidate(folder: &Path, since: SystemTime) -> Result<Option<PathBuf>> {
    let mut found = None;
    for (i, entry) in fs::read_dir(folder)?.enumerate() {
        ensure!(
            i < 4096,
            "Use a smaller folder or choose the clip manually."
        );
        let entry = entry?;
        let path = entry.path();
        if extension(&path).is_none() {
            continue;
        }
        let m = entry.metadata()?;
        if !m.is_file()
            || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
            || m.created()? < since
            || m.modified()? < since
        {
            continue;
        }
        ensure!(
            found.is_none(),
            "Several videos appeared. Choose the correct clip manually."
        );
        found = Some(path);
    }
    Ok(found)
}

pub(super) fn wait_for_replay(capture: &Capture, current: impl Fn() -> bool) -> Result<Clip> {
    let mut last = None;
    for _ in 0..24 {
        std::thread::sleep(Duration::from_millis(500));
        ensure!(current(), "Capture canceled.");
        check_folder(&capture.folder)?;
        let Some(path) = candidate(&capture.folder, capture.since)? else {
            continue;
        };
        let size = fs::metadata(&path)?.len();
        if last
            .as_ref()
            .is_some_and(|(previous, len)| &path == previous && size == *len)
            && let Ok(clip) = Clip::open(path.clone())
        {
            return Ok(clip);
        }
        last = Some((path, size));
    }
    bail!("No finished video found. Export the clip or choose it manually.")
}

// Called only from the user's Preview and Open inbox buttons.
pub fn open(path: &Path) -> Result<()> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    ensure!(
        local(path) && (path == inbox()? || extension(path).is_some()),
        "Unsupported path."
    );
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            windows_sys::core::w!("open"),
            wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
    ensure!(result as usize > 32, "Windows couldn’t open this item.");
    Ok(())
}

// The picker runs on a dedicated STA. The lobby and global shortcut keep
// working while the native dialog is open.
pub fn choose(folder: bool) -> Result<Option<PathBuf>> {
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _apartment = Apartment;
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let flags = FOS_FORCEFILESYSTEM
            | FOS_DONTADDTORECENT
            | FOS_PATHMUSTEXIST
            | FOS_NOCHANGEDIR
            | FOS_NODEREFERENCELINKS;
        if folder {
            dialog.SetTitle(w!("Choose your recorder’s clips folder"))?;
            dialog.SetOptions(flags | FOS_PICKFOLDERS)?;
        } else {
            dialog.SetTitle(w!("Choose a clip to review"))?;
            dialog.SetOptions(flags | FOS_FILEMUSTEXIST)?;
            dialog.SetFileTypes(&[Common::COMDLG_FILTERSPEC {
                pszName: w!("Videos"),
                pszSpec: w!("*.mp4;*.mov;*.mkv;*.webm"),
            }])?;
        }
        if let Err(e) = dialog.Show(None) {
            if e.code() == windows::core::HRESULT::from_win32(1223) {
                return Ok(None);
            }
            return Err(e.into());
        }
        let raw = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        use std::os::windows::ffi::OsStringExt;
        let path = PathBuf::from(std::ffi::OsString::from_wide(raw.as_wide()));
        CoTaskMemFree(Some(raw.0.cast()));
        Ok(Some(path))
    }
}
