mod replay;
pub use replay::ReplayMonitor;

use crate::shortcut::Shortcut;
use anyhow::{Context, Result, anyhow, ensure};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_NO_MORE_FILES, GetLastError, INVALID_HANDLE_VALUE},
    System::Diagnostics::ToolHelp::*,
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
            Self::Nvidia => "Alt+Shift+F10",
            Self::Discord => "Alt+C",
            Self::Medal => "F8",
            Self::Obs | Self::Moments | Self::Other => "",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Nvidia => {
                "Enable Instant Replay and check the save shortcut in the NVIDIA overlay. Some versions use Alt+F10."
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
            Self::Moments => "In SteelSeries GG, enable Moments and check its capture shortcut.",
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
fn mark_running(found: &mut [bool; 6], file: &[u16]) {
    for app in APPS {
        let active = &mut found[app as usize];
        if !*active {
            *active = app.executables().iter().any(|name| {
                name.len() == file.len()
                    && name.bytes().zip(file).all(|(byte, &unit)| {
                        u8::try_from(unit).is_ok_and(|b| b.eq_ignore_ascii_case(&byte))
                    })
            });
        }
    }
}

fn running() -> Result<[bool; 6]> {
    let mut found = [false; 6];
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
            mark_running(&mut found, &item.szExeFile[..end]);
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
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let programs = ["ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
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
            let save: Shortcut = self.key.parse()?;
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
        ensure!(dir.is_absolute(), "Local app data is unavailable.");
        Ok(dir.join("ClipSync").join("settings.json"))
    }

    fn read(path: &Path) -> Option<Vec<u8>> {
        // Even a corrupted settings file can only consume a few KiB during startup.
        const LIMIT: u64 = 8192;
        let mut bytes = vec![];
        std::fs::File::open(path)
            .ok()?
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        (bytes.len() <= LIMIT as usize).then_some(bytes)
    }

    fn load_from(path: &Path) -> Option<Self> {
        let mut settings: Self = serde_json::from_slice(&Self::read(path)?).ok()?;
        // Never open the lobby page with an unusable or conflicting shortcut.
        let (group, target) = settings.route().ok()?;
        settings.group = group.to_string();
        settings.key = match target {
            Target::Keys(_, key) => key.to_string(),
            Target::Obs(..) => String::new(),
        };
        if settings.player.chars().count() > 18 || settings.player.chars().any(char::is_control) {
            settings.player.clear();
        }
        if settings.clip_folder.is_none() {
            settings.prefer_auto = false;
        }
        Some(settings)
    }

    pub fn load() -> Self {
        Self::path()
            .ok()
            .and_then(|path| Self::load_from(&path))
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        self.route()?;
        // Simulated UI clicks must never modify the signed-in player's profile.
        if cfg!(test) {
            return Ok(());
        }
        self.save_to(&Self::path()?).map_err(|_| {
            anyhow!("Couldn’t save ClipSync settings. Check your local app data permissions.")
        })
    }

    fn save_to(&self, path: &Path) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(self)?;
        if Self::read(path).as_deref() == Some(bytes.as_slice()) {
            return Ok(());
        }
        let dir = path.parent().context("Missing settings directory.")?;
        std::fs::create_dir_all(dir)?;
        // Replace the previous file only after the new JSON is complete.
        let pending = path.with_extension(format!("{}.tmp", unique_suffix()));
        let mut file = std::fs::File::create_new(&pending)?;
        let written = file.write_all(&bytes);
        drop(file);
        let result = written.and_then(|_| std::fs::rename(&pending, path));
        if result.is_err() {
            let _ = std::fs::remove_file(pending);
        }
        result?;
        Ok(())
    }
}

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
    pub fn trigger(&self) -> Result<String> {
        self.trigger_while(|| true)
    }

    pub fn trigger_while(&self, active: impl Fn() -> bool) -> Result<String> {
        ensure!(
            !cfg!(test),
            "Recorder output is disabled during automated UI tests."
        );
        ensure!(active(), "Clip request cancelled.");
        match self {
            Self::Keys(app, key) => {
                // A recorder may close, or a lobby may be paused, while
                // waiting for the player to release a held modifier.
                key.send(|| {
                    if *app != Recorder::Other {
                        ensure!(
                            running()?[*app as usize],
                            "{} isn't running. No shortcut sent.",
                            app.name()
                        );
                    }
                    ensure!(active(), "Clip request cancelled.");
                    Ok(())
                })?;
                Ok(format!("{key} sent. Check {} for the clip.", app.name()))
            }
            Self::Obs(port, password) => {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()?;
                rt.block_on(obs_save(*port, password, active, Duration::from_secs(5)))
            }
        }
    }
}

async fn obs_save(
    port: u16,
    password: &str,
    active: impl Fn() -> bool,
    timeout: Duration,
) -> Result<String> {
    tokio::time::timeout(timeout, async {
        let client = replay::connect(port, password, false).await.map_err(|_| {
            anyhow!("Cannot connect to OBS. Check the WebSocket server, port and password.")
        })?;
        let replay = client.replay_buffer();
        ensure!(
            replay
                .status()
                .await
                .map_err(|_| anyhow!("Cannot check the OBS replay buffer."))?,
            "Start Replay Buffer in OBS first."
        );
        ensure!(active(), "Clip request cancelled.");
        replay.save().await.map_err(|_| {
            anyhow!("OBS did not confirm the save request. Check your recording folder.")
        })?;
        Ok("OBS accepted the save request.".into())
    })
    .await
    .context("OBS timed out. Check its local WebSocket server.")?
}

#[cfg(test)]
mod obs_tests;

#[cfg(test)]
mod tests;
