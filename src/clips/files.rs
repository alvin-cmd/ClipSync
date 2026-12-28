use super::Capture;
use anyhow::{Context, Result, bail, ensure};
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::windows::{
    ffi::OsStrExt,
    fs::{MetadataExt, OpenOptionsExt},
    io::{AsRawHandle, FromRawHandle},
};
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::time::{Duration, SystemTime};
use windows::Win32::{System::Com::*, UI::Shell::*};
use windows::core::w;
use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_FLAG_SEQUENTIAL_SCAN, FILE_GENERIC_READ,
        FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDriveTypeW,
        GetFileInformationByHandle, ReOpenFile,
    },
};

pub(crate) const MAX_BYTES: u64 = 512 * 1024 * 1024;
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub(super) fn profile_path() -> Result<PathBuf> {
    #[cfg(test)]
    let root = {
        thread_local! {
            static TEST_DATA: tempfile::TempDir = tempfile::tempdir().unwrap();
        }
        TEST_DATA.with(|base| base.path().join("ClipSync"))
    };
    #[cfg(not(test))]
    let root = crate::profile::directory()?;
    Ok(root)
}

fn inbox_path() -> Result<PathBuf> {
    Ok(profile_path()?.join("Inbox"))
}

pub fn inbox() -> Result<PathBuf> {
    subfolder("Inbox")
}

pub(super) fn subfolder(name: &str) -> Result<PathBuf> {
    let path = profile_path()?.join(name);
    // Check existing ancestors *before* creating either subdirectory.
    let app = path.parent().context("Missing app data directory.")?;
    let _root = pin_folder(app.parent().context("Missing app data directory.")?)?;
    let create = |p: &Path| -> Result<_> {
        match fs::create_dir(p) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e.into()),
        }
        pin_folder(p)
    };
    let _app = create(app)?;
    create(&path)?;
    Ok(path)
}

fn reserved(component: &str) -> bool {
    let stem = component.split('.').next().unwrap_or("").trim_end();
    ["AUX", "CON", "NUL", "PRN", "CONIN$", "CONOUT$"]
        .into_iter()
        .any(|name| name.eq_ignore_ascii_case(stem))
        || stem.get(..3).is_some_and(|p| {
            (p.eq_ignore_ascii_case("COM") || p.eq_ignore_ascii_case("LPT"))
                && matches!(
                    &stem[3..],
                    "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
        })
}

// Syntactic only. Check this before any filesystem call on a saved or
// recorder-supplied path, including metadata calls that could traverse UNC.
pub(crate) fn local_path(path: &Path) -> bool {
    let Some(text) = path.to_str() else {
        return false;
    };
    matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
        && path.is_absolute()
        && !text[2..].chars().any(|ch| {
            ch.is_control()
                || matches!(ch,
            ':' | '"' | '*' | '?' | '<' | '>' | '|' |
            '\u{061c}' | '\u{200b}' | '\u{200e}'..='\u{200f}' |
            '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
        })
        && text[2..]
            .split(['\\', '/'])
            .all(|part| !part.ends_with(['.', ' ']) && !reserved(part))
}

// Pin directory names while opening a file or committing a download. Inspect
// one component at a time, starting at the drive, without following links.
pub(crate) fn pin_folder(path: &Path) -> Result<Vec<File>> {
    ensure!(local_path(path), "Choose a local folder.");
    let root = [
        path.as_os_str().encode_wide().next().unwrap(),
        b':' as u16,
        b'\\' as u16,
        0,
    ];
    // DRIVE_REMOVABLE, DRIVE_FIXED, DRIVE_RAMDISK. Mapped network drives
    // also have a drive letter, but are not local storage.
    ensure!(
        matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 6),
        "Choose a local drive."
    );
    let ancestors: Vec<_> = path.ancestors().collect();
    ancestors
        .into_iter()
        .rev()
        .map(|directory| {
            let handle = File::options()
                .access_mode(FILE_READ_ATTRIBUTES)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
                .open(directory)
                .context("Check that the folder is accessible.")?;
            let info = handle.metadata()?;
            ensure!(
                info.is_dir() && info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
                "Use a local folder without links."
            );
            Ok(handle)
        })
        .collect()
}

pub(crate) fn check_folder(path: &Path) -> Result<()> {
    ensure!(path.parent().is_some(), "Choose a local recorder folder.");
    let guard = pin_folder(path)?;
    let outside = "Choose a recorder folder outside the inbox and saved edits.";
    // Compare directory identities too. Windows may spell the same folder
    // with different case or a short alias.
    for folder in ["Inbox", "Edits"] {
        let protected = profile_path()?.join(folder);
        ensure!(!path.starts_with(&protected), outside);
        if let Ok(pinned) = pin_folder(&protected) {
            let parent = file_id(pinned.last().unwrap())?;
            for dir in &guard {
                ensure!(file_id(dir)? != parent, outside);
            }
        }
    }
    Ok(())
}

pub(super) fn extension(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?;
    ["mp4", "mov", "mkv", "webm"]
        .into_iter()
        .find(|x| x.eq_ignore_ascii_case(ext))
}

// A bounded format check, not a decoder. Never open incoming files automatically.
pub(super) fn valid_container(ext: &str, head: &[u8; 12], size: u64) -> bool {
    match ext {
        "mp4" | "mov" => {
            let len = u64::from(u32::from_be_bytes(head[..4].try_into().unwrap()));
            &head[4..8] == b"ftyp" && len >= 16 && len.is_multiple_of(4) && len <= size
        }
        "webm" | "mkv" if head.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) && head[4] != 0 => {
            // The EBML header starts with a variable-length size field.
            let width = head[4].leading_zeros() as usize + 1;
            let first = u64::from(head[4]) & (0xff >> width);
            let len = head[5..4 + width]
                .iter()
                .fold(first, |n, &b| (n << 8) | u64::from(b));
            (4..=size.saturating_sub(4 + width as u64)).contains(&len)
        }
        _ => false,
    }
}

fn identity(file: &File) -> Result<BY_HANDLE_FILE_INFORMATION> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(info)
}

pub(crate) type FileId = (u32, u32, u32);
fn file_id(file: &File) -> Result<FileId> {
    let info = identity(file)?;
    Ok((
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
    ))
}

#[derive(Clone)]
pub(crate) struct Clip {
    pub id: u64,
    pub identity: FileId,
    pub path: PathBuf,
    pub size: u64,
    pub ext: &'static str,
    file: Arc<File>,
}

impl Clip {
    pub fn refresh_id(&mut self) {
        self.id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    }

    pub fn open(path: PathBuf) -> Result<Self> {
        let clip = Self::local(path)?;
        ensure!(
            clip.size <= MAX_BYTES,
            "Choose a finished video up to 512 MiB."
        );
        Ok(clip)
    }

    // The transfer limit applies at the queue boundary. A longer recording
    // can still be opened locally and cut down before sharing.
    pub fn local(path: PathBuf) -> Result<Self> {
        let ext = extension(&path).context("Choose an MP4, MOV, MKV or WebM video.")?;
        ensure!(
            local_path(&path) && !path.as_os_str().to_string_lossy().ends_with(['/', '\\']),
            "Choose a local file."
        );
        let _guard = pin_folder(path.parent().context("Missing folder.")?)?;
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
        ensure!(size >= 12, "Wait for the clip to finish saving.");
        let mut head = [0; 12];
        file.read_exact(&mut head)?;
        ensure!(
            valid_container(ext, &head, size),
            "The file doesn’t look like a supported video."
        );
        Self::pinned(path, size, ext, file)
    }

    pub fn pinned(path: PathBuf, size: u64, ext: &'static str, file: File) -> Result<Self> {
        Ok(Self {
            identity: file_id(&file)?,
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            path,
            size,
            ext,
            file: Arc::new(file),
        })
    }

    // ReOpenFile creates an independent cursor on the same object. Using the
    // displayed pathname again could select a different file after a rename.
    pub fn reader(&self) -> Result<File> {
        let handle = unsafe {
            ReOpenFile(
                self.file.as_raw_handle(),
                FILE_GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                FILE_FLAG_SEQUENTIAL_SCAN,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error().into());
        }
        // SAFETY: ReOpenFile returned a new, owned handle.
        Ok(unsafe { File::from_raw_handle(handle) })
    }

    // A linked recorder folder could also expose the Inbox via a Windows
    // short name or a hard link. Never run a decoder on such an alias.
    pub(super) fn check_thumbnail_source(&self, parent: &[File]) -> Result<()> {
        ensure!(identity(&self.file)?.nNumberOfLinks == 1);
        let inbox = pin_folder(&inbox()?)?;
        let inbox_id = file_id(inbox.last().unwrap())?;
        for dir in parent {
            ensure!(file_id(dir)? != inbox_id);
        }
        Ok(())
    }

    pub(super) fn guard(&self) -> Result<Vec<File>> {
        let guard = pin_folder(self.path.parent().context("Missing folder.")?)?;
        let actual = Self::local(self.path.clone())?;
        ensure!(
            self.identity == actual.identity,
            "The file changed. Choose it again."
        );
        Ok(guard)
    }
}

fn fresh(m: &fs::Metadata, since: SystemTime) -> Result<bool> {
    let interval = since..=SystemTime::now();
    Ok(m.is_file()
        && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
        && interval.contains(&m.created()?)
        && interval.contains(&m.modified()?))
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
        if extension(&path).is_none() || !fresh(&entry.metadata()?, since)? {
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

pub(super) fn wait_for_replay(
    capture: &Capture,
    confirmed: Option<&Path>,
    current: impl Fn() -> bool,
) -> Result<Clip> {
    let folder = &capture.folder;
    check_folder(folder)?;
    let guard = pin_folder(folder)?;
    let reported = if let Some(path) = confirmed {
        ensure!(
            local_path(path) && extension(path).is_some(),
            "OBS reported an unsupported path. Choose the clip manually."
        );
        // Windows aliases and differently capitalized paths can refer to
        // the same folder. Compare pinned directory handles, never folded
        // strings (a directory can also opt into case-sensitive names).
        let parent = pin_folder(path.parent().context("Missing OBS folder.")?)?;
        ensure!(
            file_id(guard.last().unwrap())? == file_id(parent.last().unwrap())?,
            "OBS saved outside the selected folder or in another format. Choose the clip manually."
        );
        // Pin the reported file before the first polling delay. A replacement
        // appearing under the same name must not inherit the OBS confirmation.
        let clip = Clip::open(path.to_owned())?;
        ensure!(
            fresh(&clip.file.metadata()?, capture.since)?
                && identity(&clip.file)?.nNumberOfLinks == 1,
            "OBS didn’t report a new standalone clip. Choose the clip manually."
        );
        Some(clip)
    } else {
        None
    };
    let mut last = None;
    for _ in 0..24 {
        std::thread::sleep(Duration::from_millis(500));
        ensure!(current(), "Capture canceled.");
        let Some(path) = candidate(folder, capture.since)? else {
            last = None;
            continue;
        };
        let m = fs::symlink_metadata(&path)?;
        let signature = (path.clone(), m.len(), m.modified()?);
        if last.as_ref() == Some(&signature)
            && let Ok(clip) = Clip::open(path)
        {
            if let Some(expected) = &reported {
                ensure!(
                    expected.ext == clip.ext && expected.identity == clip.identity,
                    "The new file didn’t match OBS. Choose the clip manually."
                );
            }
            let m = clip.file.metadata()?;
            ensure!(
                fresh(&m, capture.since)?
                    && m.len() == signature.1
                    && m.modified()? == signature.2
                    && identity(&clip.file)?.nNumberOfLinks == 1,
                "The clip changed. Choose the correct file manually."
            );
            return Ok(clip);
        }
        last = Some(signature);
    }
    bail!("No finished video found. Export the clip or choose it manually.")
}

// Only an explicit user action can launch Explorer or the selected video.
pub fn open(path: &Path) -> Result<()> {
    ensure!(
        path == inbox_path()? || path == profile_path()?.join("Edits"),
        "Unsupported folder."
    );
    let _guard = pin_folder(path)?;
    shell_open(path)
}

fn shell_open(path: &Path) -> Result<()> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    ensure!(!cfg!(test), "Launching a viewer is disabled in tests.");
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
    ensure!(result as isize > 32, "Windows couldn’t open this item.");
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
