use crate::shortcut::Shortcut;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;
use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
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

    fn installed(self) -> bool {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let programs = std::env::var_os("ProgramFiles").map(PathBuf::from);
        let known = |relative: &str| {
            programs
                .as_ref()
                .is_some_and(|p| p.join(relative).is_file())
        };
        let versioned = |name: &str| {
            local.as_ref().is_some_and(|p| {
                let root = p.join(name);
                let found = |p: PathBuf| self.executables().iter().any(|exe| p.join(exe).is_file());
                found(root.clone())
                    || std::fs::read_dir(root)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .any(|e| {
                            e.file_name().to_string_lossy().starts_with("app-") && found(e.path())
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
            Self::Obs => known(r"obs-studio\bin\64bit\obs64.exe"),
            Self::Discord => ["Discord", "DiscordPTB", "DiscordCanary"]
                .into_iter()
                .any(versioned),
            Self::Medal => versioned("Medal") || known(r"Medal\Medal.exe"),
            Self::Moments => known(r"SteelSeries\GG\SteelSeriesGG.exe"),
            Self::Other => false,
        }
    }
}

fn running() -> [bool; 6] {
    let mut found = [false; 6];
    // Match executable basenames only. No command lines or paths are collected.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return found;
        }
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
            let file = String::from_utf16_lossy(&item.szExeFile[..end]);
            for app in APPS {
                if app
                    .executables()
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(&file))
                {
                    found[app as usize] = true;
                }
            }
            next = Process32NextW(snap, &mut item);
        }
        CloseHandle(snap);
    }
    found
}

pub fn detect() -> [Status; 6] {
    let active = running();
    APPS.map(|app| {
        if active[app as usize] {
            Status::Running
        } else if app.installed() {
            Status::Installed
        } else {
            Status::Missing
        }
    })
}

pub fn single(status: &[Status; 6]) -> Option<Recorder> {
    let mut found = APPS
        .into_iter()
        .filter(|&app| status[app as usize] != Status::Missing);
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub player: String,
    pub recorder: Option<Recorder>,
    pub key: String,
    pub group: String,
    pub obs_port: u16,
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
        Ok(PathBuf::from(dir).join("ClipSync").join("settings.json"))
    }
    pub fn load() -> Self {
        Self::path()
            .ok()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        self.route()?;
        // Simulated UI clicks must never modify the signed-in player's profile.
        if cfg!(test) {
            return Ok(());
        }
        let path = Self::path()?;
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(path, serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }
}

#[derive(Clone)]
pub enum Target {
    Keys(Recorder, Shortcut),
    Obs(u16, String),
}

impl Target {
    pub fn trigger(&self) -> Result<String> {
        ensure!(
            !cfg!(test),
            "Recorder output is disabled during automated UI tests."
        );
        match self {
            Self::Keys(app, key) => {
                ensure!(
                    *app == Recorder::Other || running()[*app as usize],
                    "{} isn't running. No shortcut sent.",
                    app.name()
                );
                key.send()?;
                Ok(format!("{key} sent. Check {} for the clip.", app.name()))
            }
            Self::Obs(port, password) => {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()?;
                rt.block_on(async {
                    tokio::time::timeout(Duration::from_secs(5), obs_save(*port, password))
                        .await
                        .context("OBS timed out. Check its local WebSocket server.")?
                })
            }
        }
    }
}

async fn obs_save(port: u16, password: &str) -> Result<String> {
    let client = obws::Client::connect(
        "127.0.0.1",
        port,
        (!password.is_empty()).then_some(password),
    )
    .await
    .context("Cannot connect to OBS. Check the WebSocket server, port and password.")?;
    let replay = client.replay_buffer();
    ensure!(
        replay
            .status()
            .await
            .context("Cannot check the OBS replay buffer.")?,
        "Start Replay Buffer in OBS first."
    );
    replay
        .save()
        .await
        .context("OBS declined the replay request.")?;
    Ok("OBS accepted the save request.".into())
}

#[cfg(test)]
mod obs_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_single_recorder_is_preselected() {
        let mut found = [Status::Missing; 6];
        assert_eq!(single(&found), None);
        found[Recorder::Discord as usize] = Status::Running;
        assert_eq!(single(&found), Some(Recorder::Discord));
        found[Recorder::Nvidia as usize] = Status::Installed;
        assert_eq!(single(&found), None);
    }
    #[test]
    fn settings_never_persist_obs_password() {
        let mut settings = Settings::default();
        settings.select(Recorder::Obs);
        settings.password = "test-only-secret".into();
        let data = serde_json::to_string(&settings).unwrap();
        assert!(!data.contains("secret") && !data.contains("password"));
        let read: Settings = serde_json::from_str(&data).unwrap();
        assert!(read.password.is_empty());
    }
    #[test]
    fn guard_against_self_trigger_and_missing_key() {
        let mut s = Settings::default();
        s.select(Recorder::Medal);
        s.group = "f8".into();
        assert!(s.route().is_err());
        s.select(Recorder::Other);
        assert!(s.route().is_err());
        s.key = "ctrl+f8".into();
        assert!(s.route().is_ok());
    }
}
