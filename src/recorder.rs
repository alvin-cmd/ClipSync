mod replay;
pub use replay::ReplayMonitor;

use crate::shortcut::Shortcut;
use anyhow::{Context, Result, anyhow, ensure};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_NO_MORE_FILES, GetLastError, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT},
    System::{Diagnostics::ToolHelp::*, RemoteDesktop::ProcessIdToSessionId},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Recorder {
    Nvidia,
    Discord,
    Medal,
    Obs,
    Moments,
    Other,
}

pub const APPS: [Recorder; 6] = [
    Recorder::Nvidia,
    Recorder::Discord,
    Recorder::Medal,
    Recorder::Obs,
    Recorder::Moments,
    Recorder::Other,
];

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    #[default]
    Missing,
    Installed,
    Running,
}

impl Recorder {
    pub fn name(self) -> &'static str {
        match self {
            Self::Nvidia => "NVIDIA ShadowPlay",
            Self::Discord => "Discord Clips",
            Self::Medal => "Medal",
            Self::Obs => "OBS Studio",
            Self::Moments => "SteelSeries Moments",
            Self::Other => "Other recorder",
        }
    }

    pub fn default_key(self) -> &'static str {
        match self {
            Self::Discord => "Alt+C",
            Self::Medal => "F8",
            // NVIDIA shortcuts vary. A guessed save key may turn replay off.
            Self::Nvidia | Self::Obs | Self::Moments | Self::Other => "",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Nvidia => {
                "Enable Instant Replay in the Alt+Z overlay. Check the Save key. The toggle key can turn replay off."
            }
            Self::Medal => {
                "Select Clips mode in Medal. Full Session mode creates a bookmark instead."
            }
            Self::Discord => {
                "Enable manual clips in Discord on Windows. The Clips feature must be available on your account."
            }
            Self::Obs => {
                "Start Replay Buffer in OBS. Under Tools → WebSocket Server Settings, enable the server and authentication."
            }
            Self::Moments => {
                "Enable Moments in SteelSeries GG. Check the clip key under Settings → Shortcuts."
            }
            Self::Other => {
                "Use a recorder with a global save shortcut. Keep it running with instant replay enabled."
            }
        }
    }

    fn executables(self) -> &'static [&'static str] {
        match self {
            Self::Nvidia => &[
                "NVIDIA app.exe",
                "NVIDIA Overlay.exe",
                "NVIDIA Share.exe",
                "NVIDIA GeForce Experience.exe",
            ],
            Self::Discord => &["Discord.exe", "DiscordPTB.exe", "DiscordCanary.exe"],
            Self::Medal => &["Medal.exe", "MedalEncoder.exe"],
            Self::Obs => &["obs64.exe", "obs32.exe"],
            Self::Moments => &[
                "SteelSeriesGG.exe",
                "SteelSeriesMoments.exe",
                "SteelSeriesGGClient.exe",
            ],
            Self::Other => &[],
        }
    }

    fn installed(self, local: Option<&Path>, programs: &[PathBuf]) -> bool {
        let known = |relative: &str| programs.iter().any(|p| p.join(relative).is_file());
        let versioned = |name: &str| {
            local.is_some_and(|p| {
                let root = p.join(name);
                let found = |p: &Path| self.executables().iter().any(|exe| p.join(exe).is_file());
                found(&root)
                    || std::fs::read_dir(root)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .any(|e| {
                            e.file_name().to_string_lossy().starts_with("app-") && found(&e.path())
                        })
            })
        };
        match self {
            Self::Nvidia => {
                known(r"NVIDIA Corporation\NVIDIA app\CEF\NVIDIA app.exe")
                    || known(
                        r"NVIDIA Corporation\NVIDIA GeForce Experience\NVIDIA GeForce Experience.exe",
                    )
            }
            Self::Obs => {
                known(r"obs-studio\bin\64bit\obs64.exe") || known(r"obs-studio\bin\32bit\obs32.exe")
            }
            Self::Discord => ["Discord", "DiscordPTB", "DiscordCanary"]
                .into_iter()
                .any(versioned),
            Self::Medal => versioned("Medal") || known(r"Medal\Medal.exe"),
            Self::Moments => known(r"SteelSeries\GG\SteelSeriesGG.exe"),
            Self::Other => false,
        }
    }
}

// All supported executables have ASCII basenames. Compare them in place,
// without allocating a String for every process or retaining process names.
fn mark_running(found: &mut [bool; 6], file: &[u16], same_session: impl FnOnce() -> bool) {
    for app in APPS {
        let active = &mut found[app as usize];
        if !*active
            && app.executables().iter().any(|name| {
                name.len() == file.len()
                    && name.bytes().zip(file).all(|(byte, &unit)| {
                        u8::try_from(unit).is_ok_and(|b| b.eq_ignore_ascii_case(&byte))
                    })
            })
        {
            // A snapshot includes other signed-in users and background services.
            // Query the session only for matching executables.
            *active = same_session();
            break;
        }
    }
}

fn session_id(pid: u32) -> Option<u32> {
    let mut id = 0;
    (unsafe { ProcessIdToSessionId(pid, &mut id) } != 0).then_some(id)
}

fn running() -> Result<[bool; 6]> {
    let mut found = [false; 6];
    let session = session_id(std::process::id()).context("Couldn’t check your Windows session.")?;
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        ensure!(
            snap != INVALID_HANDLE_VALUE,
            "Couldn’t check running apps. Try scanning again."
        );
        let mut item = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut next = Process32FirstW(snap, &mut item);
        while next != 0 {
            let end = item
                .szExeFile
                .iter()
                .position(|&x| x == 0)
                .unwrap_or(item.szExeFile.len());
            mark_running(&mut found, &item.szExeFile[..end], || {
                session_id(item.th32ProcessID) == Some(session)
            });
            next = Process32NextW(snap, &mut item);
        }
        let end = GetLastError();
        CloseHandle(snap);
        ensure!(
            end == ERROR_NO_MORE_FILES,
            "The recorder scan was interrupted. Try again."
        );
    }
    Ok(found)
}

fn statuses(active: [bool; 6], local: Option<&Path>, programs: &[PathBuf]) -> [Status; 6] {
    APPS.map(|app| {
        if active[app as usize] {
            Status::Running
        } else if app.installed(local, programs) {
            Status::Installed
        } else {
            Status::Missing
        }
    })
}

pub fn try_detect() -> Result<[Status; 6]> {
    let active = running()?;
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| crate::clips::local_path(p));
    let programs = ["ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .filter(|p| crate::clips::local_path(p))
        .collect::<Vec<_>>();
    Ok(statuses(active, local.as_deref(), &programs))
}

pub fn single(status: &[Status; 6]) -> Option<Recorder> {
    let mut found = APPS
        .into_iter()
        .filter(|&app| status[app as usize] != Status::Missing);
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub player: String,
    pub recorder: Option<Recorder>,
    pub key: String,
    pub group: String,
    pub obs_port: u16,
    pub clip_folder: Option<PathBuf>,
    pub prefer_auto: bool,
    #[serde(skip)]
    pub password: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            player: String::new(),
            recorder: None,
            key: String::new(),
            group: "F9".into(),
            obs_port: 4455,
            clip_folder: None,
            prefer_auto: false,
            password: String::new(),
        }
    }
}

impl Settings {
    const LIMIT: usize = 8192;

    pub fn select(&mut self, app: Recorder) {
        if self.recorder != Some(app) {
            self.recorder = Some(app);
            self.key = app.default_key().into();
            self.password.clear();
            self.clip_folder = None;
            self.prefer_auto = false;
        }
    }

    pub fn route(&self) -> Result<(Shortcut, Target)> {
        let app = self.recorder.context("Choose a recorder.")?;
        let group: Shortcut = self.group.parse().context("Check your group shortcut")?;
        group.check_group()?;
        let target = if app == Recorder::Obs {
            ensure!(self.obs_port > 0, "Enter a valid OBS port.");
            Target::Obs(self.obs_port, self.password.clone())
        } else {
            ensure!(
                app != Recorder::Nvidia || !self.key.trim().is_empty(),
                "Open Alt+Z and enter the shortcut listed for Save under Instant Replay."
            );
            let save: Shortcut = self.key.parse()?;
            save.check_save()?;
            ensure!(
                group != save,
                "Use different shortcuts for the group and recorder."
            );
            Target::Keys(app, save)
        };
        Ok((group, target))
    }

    fn path() -> Result<PathBuf> {
        let dir = std::env::var_os("LOCALAPPDATA").context("Local app data is unavailable.")?;
        let dir = PathBuf::from(dir);
        ensure!(Self::valid_folder(&dir), "Local app data is unavailable.");
        Ok(dir.join("ClipSync").join("settings.json"))
    }

    fn regular(info: &std::fs::Metadata) -> bool {
        info.is_file() && info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
    }

    fn read(path: &Path) -> Option<Vec<u8>> {
        if !crate::clips::local_path(path) {
            return None;
        }
        let _dir = crate::clips::pin_folder(path.parent()?).ok()?;
        Self::read_pinned(path).ok().flatten()
    }

    fn read_pinned(path: &Path) -> Result<Option<Vec<u8>>> {
        // Even a corrupted settings file can only consume a few KiB during startup.
        let file = std::fs::File::options()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        ensure!(
            Self::regular(&file.metadata()?),
            "Settings must use a regular file."
        );
        let mut bytes = Vec::new();
        file.take(Self::LIMIT as u64 + 1).read_to_end(&mut bytes)?;
        Ok((bytes.len() <= Self::LIMIT).then_some(bytes))
    }

    fn load_from(path: &Path) -> Option<Self> {
        let mut settings: Self = serde_json::from_slice(&Self::read(path)?).ok()?;
        // Recover the rest of a valid profile without using an unsafe path or
        // showing a name the lobby would reject.
        settings.player = crate::lobby::nickname(&settings.player)
            .unwrap_or_default()
            .into();
        settings.clip_folder = settings.clip_folder.filter(|p| Self::valid_folder(p));
        settings.normalized().ok()
    }

    fn valid_folder(path: &Path) -> bool {
        path.parent().is_some() && crate::clips::local_path(path)
    }

    fn normalized(mut self) -> Result<Self> {
        // Never open the lobby page with an unusable or conflicting shortcut.
        let (group, target) = self.route()?;
        self.group = group.to_string();
        self.key = match target {
            Target::Keys(_, key) => key.to_string(),
            Target::Obs(..) => String::new(),
        };
        if let Some(folder) = &self.clip_folder {
            ensure!(
                Self::valid_folder(folder),
                "Choose a local recorder folder."
            );
        }
        self.prefer_auto &= self.recorder == Some(Recorder::Obs) && self.clip_folder.is_some();
        Ok(self)
    }

    pub fn load() -> Self {
        if cfg!(test) {
            return Self::default();
        }
        Self::path()
            .ok()
            .and_then(|path| Self::load_from(&path))
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        self.save_while(|| true)
    }

    pub(crate) fn save_while(&self, active: impl FnOnce() -> bool) -> Result<()> {
        let bytes = self.serialized()?;
        // A cancelled join may still be unwinding while a newer profile is
        // saved. Serialize the entire read/compare/replace and recheck the
        // owner under that lock so an old worker can't overwrite a new save.
        static WRITER: Mutex<()> = Mutex::new(());
        let _writer = WRITER.lock().unwrap();
        ensure!(active(), "The lobby has closed.");
        // Simulated UI clicks must never modify the signed-in player's profile.
        if cfg!(test) {
            return Ok(());
        }
        Self::replace(&Self::path()?, &bytes).map_err(|_| {
            anyhow!("Couldn’t save ClipSync settings. Check your local app data permissions.")
        })
    }

    fn serialized(&self) -> Result<Vec<u8>> {
        let mut settings = self.clone().normalized()?;
        if !settings.player.is_empty() {
            settings.player = crate::lobby::nickname(&settings.player)?.into();
        }
        let bytes = serde_json::to_vec_pretty(&settings)?;
        ensure!(
            bytes.len() <= Self::LIMIT,
            "Settings are too large. Choose a shorter recorder folder path."
        );
        Ok(bytes)
    }

    #[cfg(test)]
    fn save_to(&self, path: &Path) -> Result<()> {
        Self::replace(path, &self.serialized()?)
    }

    fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
        ensure!(
            crate::clips::local_path(path),
            "Choose a local settings file."
        );
        let dir = path.parent().context("Missing settings directory.")?;
        let _dir = match crate::clips::pin_folder(dir) {
            Ok(guard) => guard,
            Err(_) => {
                let base = dir.parent().context("Missing app data directory.")?;
                let _root = crate::clips::pin_folder(base)?;
                match std::fs::create_dir(dir) {
                    Ok(()) => (),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                    Err(e) => return Err(e.into()),
                }
                crate::clips::pin_folder(dir)?
            }
        };
        match std::fs::symlink_metadata(path) {
            Ok(info) => {
                ensure!(Self::regular(&info), "Settings must use a regular file.");
                if Self::read_pinned(path)?.as_deref() == Some(bytes) {
                    return Ok(());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
        // Keep the old profile on any error, including a failed flush. The
        // temporary file stays on the same volume and is cleaned up on drop.
        let mut pending = tempfile::NamedTempFile::new_in(dir)?;
        pending.write_all(bytes)?;
        pending.as_file().sync_all()?;
        pending.persist(path)?;
        Ok(())
    }
}

#[cfg(test)]
fn unique_suffix() -> String {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{}-{ts}", std::process::id())
}

#[derive(Clone, PartialEq, Eq)]
pub enum Target {
    Keys(Recorder, Shortcut),
    Obs(u16, String),
}

impl Target {
    pub fn trigger_while(&self, active: impl Fn() -> bool) -> Result<TriggerOutcome> {
        ensure!(
            !cfg!(test),
            "Recorder output is disabled during automated UI tests."
        );
        // A setup test, a new lobby and a previous worker winding down must
        // never inject overlapping chords or consume the same OBS save event.
        static OUTPUT: Mutex<()> = Mutex::new(());
        let _guard = OUTPUT
            .try_lock()
            .map_err(|_| anyhow!("Recorder is busy. Request skipped."))?;
        ensure!(active(), "Clip request cancelled.");
        match self {
            Self::Keys(app, key) => {
                // A recorder may close, or a lobby may be paused, while
                // waiting for the player to release a held modifier.
                key.send(active, || {
                    if *app != Recorder::Other {
                        ensure!(
                            running()?[*app as usize],
                            "Couldn't verify {} in your Windows session. No shortcut sent.",
                            app.name()
                        );
                    }
                    Ok(())
                })?;
                Ok(TriggerOutcome {
                    message: format!("{key} sent. Check {} for the clip.", app.name()),
                    confirmed: None,
                })
            }
            Self::Obs(port, password) => {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()?;
                rt.block_on(replay::save(
                    *port,
                    password,
                    active,
                    Duration::from_secs(5),
                ))
            }
        }
    }
}

#[derive(Debug)]
pub struct TriggerOutcome {
    pub message: String,
    // Recorder-reported path only. Sharing separately verifies the selected
    // folder, freshness, uniqueness and file before making any use of it.
    pub confirmed: Option<PathBuf>,
}

#[cfg(test)]
mod obs_tests;

#[cfg(test)]
pub(crate) use obs_tests::{simulated_obs, simulated_trigger};

#[cfg(test)]
mod tests;
