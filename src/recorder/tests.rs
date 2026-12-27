use super::*;

struct Fixtures(PathBuf);
impl Fixtures {
    fn new() -> Result<Self> {
        let path = std::env::temp_dir().join(format!(
            "clipsync-{:?}-{}",
            std::thread::current().id(),
            unique_suffix()
        ));
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Fixtures {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn windows_can_refresh_the_recorder_snapshot() -> Result<()> {
    for _ in 0..3 {
        assert_eq!(try_detect()?[Recorder::Other as usize], Status::Missing);
    }
    Ok(())
}

#[test]
fn recorder_status_tracks_install_launch_exit_and_relaunch() -> Result<()> {
    let fixtures = Fixtures::new()?;
    let local = fixtures.0.join("Local");
    let programs = fixtures.0.join("Programs");
    let check = |active| statuses(active, Some(&local), std::slice::from_ref(&programs));
    let empty = [false; 6];
    assert_eq!(check(empty), [Status::Missing; 6]);
    for path in [
        programs.join(r"NVIDIA Corporation\NVIDIA app\CEF\NVIDIA app.exe"),
        local.join(r"DiscordCanary\app-0.1.0\DiscordCanary.exe"),
        local.join(r"Medal\app-1\Medal.exe"),
        programs.join(r"obs-studio\bin\64bit\obs64.exe"),
        programs.join(r"SteelSeries\GG\SteelSeriesGG.exe"),
    ] {
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(path, [])?;
    }
    let installed = check(empty);
    assert_eq!(&installed[..5], &[Status::Installed; 5]);
    assert_eq!(installed[Recorder::Other as usize], Status::Missing);

    let mut active = empty;
    for file in [
        "not-obs64.exe",
        "Discord.exe.old",
        "M\u{165}dal.exe",
        "obs64.exe.bak",
    ] {
        mark_running(
            &mut active,
            &file.encode_utf16().collect::<Vec<_>>(),
            || panic!("unrelated process triggered a session query"),
        );
    }
    assert_eq!(active, empty);
    for app in APPS {
        for file in app.executables() {
            let mut one = empty;
            let name: Vec<_> = file.to_ascii_uppercase().encode_utf16().collect();
            mark_running(&mut one, &name, || false);
            assert_eq!(one, empty);
            mark_running(&mut one, &name, || true);
            assert_eq!(one, APPS.map(|recorder| recorder == app));
            mark_running(&mut active, &name, || true);
        }
    }
    assert_eq!(&check(active)[..5], &[Status::Running; 5]);
    assert_eq!(check(empty), installed);
    assert_eq!(&check(active)[..5], &[Status::Running; 5]);
    Ok(())
}

#[test]
fn automatic_sharing_is_opt_in_and_bound_to_the_recorder() -> Result<()> {
    let fixtures = Fixtures::new()?;
    let path = fixtures.0.join("settings.json");
    std::fs::write(
        &path,
        br#"{"recorder":"Discord","key":"Alt+C","group":"F9"}"#,
    )?;
    let mut profile = Settings::load_from(&path).unwrap();
    assert!(!profile.prefer_auto);
    profile.prefer_auto = true;
    profile.save_to(&path)?;
    assert!(!Settings::load_from(&path).unwrap().prefer_auto);
    profile.clip_folder = Some(fixtures.0.clone());
    profile.save_to(&path)?;
    assert!(!Settings::load_from(&path).unwrap().prefer_auto);
    // Older builds persisted an automatic preference for hotkey recorders.
    std::fs::write(&path, serde_json::to_vec(&profile)?)?;
    assert!(!Settings::load_from(&path).unwrap().prefer_auto);
    profile.select(Recorder::Obs);
    profile.prefer_auto = true;
    profile.clip_folder = Some(fixtures.0.clone());
    profile.save_to(&path)?;
    let mut restored = Settings::load_from(&path).unwrap();
    assert!(restored.prefer_auto);
    assert_eq!(restored.clip_folder, profile.clip_folder);
    restored.select(Recorder::Medal);
    assert!(!restored.prefer_auto && restored.clip_folder.is_none());
    Ok(())
}

#[test]
fn malformed_optional_fields_do_not_discard_the_recorder_or_enable_sharing() -> Result<()> {
    let fixtures = Fixtures::new()?;
    let path = fixtures.0.join("settings.json");
    let mut profile = Settings::default();
    profile.select(Recorder::Obs);
    profile.player = "player\u{202e}admin".into();
    profile.prefer_auto = true;
    for folder in [
        r"\\host\share",
        r"\\?\C:\clips",
        r"C:\",
        r"C:\folder\..\Windows",
        "relative",
        r"C:\replays:other",
        "C:\\folder\0bad",
        r"C:\NUL",
    ] {
        profile.clip_folder = Some(PathBuf::from(folder));
        std::fs::write(&path, serde_json::to_vec(&profile)?)?;
        let clean = Settings::load_from(&path).unwrap();
        assert_eq!(clean.recorder, Some(Recorder::Obs));
        assert!(clean.player.is_empty());
        assert!(
            clean.clip_folder.is_none() && !clean.prefer_auto,
            "{folder:?}"
        );
    }
    Ok(())
}

#[test]
fn a_canceled_writer_checks_lobby_liveness_after_its_turn_arrives() -> Result<()> {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    };
    let mut settings = Settings::default();
    settings.select(Recorder::Medal);
    let live = Arc::new(AtomicBool::new(true));
    let (begin, begun) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    std::thread::scope(|s| -> Result<()> {
        let first = settings.clone();
        let writer = s.spawn(move || {
            first.save_while(|| {
                begin.send(()).unwrap();
                wait.recv_timeout(Duration::from_secs(5)).is_ok()
            })
        });
        begun.recv_timeout(Duration::from_secs(5))?;
        let flag = live.clone();
        let old = settings.clone();
        let (checked, check) = mpsc::channel();
        let stale = s.spawn(move || {
            old.save_while(|| {
                let active = flag.load(Ordering::Acquire);
                checked.send(active).unwrap();
                active
            })
        });
        assert!(check.recv_timeout(Duration::from_millis(50)).is_err());
        live.store(false, Ordering::Release);
        release.send(())?;
        writer.join().unwrap()?;
        assert!(stale.join().unwrap().is_err());
        assert!(!check.recv()?);
        settings.save()
    })
}

#[test]
fn invalid_or_oversized_saves_preserve_the_previous_profile() -> Result<()> {
    let fixtures = Fixtures::new()?;
    let path = fixtures.0.join("settings.json");
    let mut profile = Settings::default();
    profile.select(Recorder::Medal);
    profile.player = "  Zoë  ".into();
    profile.key = " f8 ".into();
    profile.save_to(&path)?;
    let original = std::fs::read(&path)?;
    let restored = Settings::load_from(&path).unwrap();
    assert_eq!(restored.player, "Zoë");
    assert_eq!(restored.key, "F8");
    for player in ["\u{2060}", "too many characters!", "invalid\nnick"] {
        profile.player = player.into();
        assert!(profile.save_to(&path).is_err());
    }
    profile.player.clear();
    profile.clip_folder = Some(PathBuf::from(format!("C:\\{}", "abc\\".repeat(2100))));
    assert!(profile.save_to(&path).is_err());
    assert_eq!(std::fs::read(&path)?, original);
    assert_eq!(std::fs::read_dir(&fixtures.0)?.count(), 1);
    Ok(())
}

#[test]
fn unreadable_settings_are_not_overwritten_even_if_deletion_is_allowed() -> Result<()> {
    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_DELETE;
    let fixtures = Fixtures::new()?;
    let path = fixtures.0.join("settings.json");
    let mut profile = Settings::default();
    profile.select(Recorder::Discord);
    profile.save_to(&path)?;
    let locked = std::fs::File::options()
        .read(true)
        .share_mode(FILE_SHARE_DELETE)
        .open(&path)?;
    assert!(Settings::load_from(&path).is_none());
    profile.select(Recorder::Medal);
    assert!(profile.save_to(&path).is_err());
    drop(locked);
    assert_eq!(
        Settings::load_from(&path).unwrap().recorder,
        Some(Recorder::Discord)
    );
    Ok(())
}

#[test]
fn failed_atomic_replacement_is_cleaned_up() -> Result<()> {
    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
    let fixtures = Fixtures::new()?;
    let path = fixtures.0.join("settings.json");
    let mut profile = Settings::default();
    profile.select(Recorder::Discord);
    profile.save_to(&path)?;
    let _locked = std::fs::File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(&path)?;
    // Re-saving unchanged settings should perform no write.
    profile.save_to(&path)?;
    profile.select(Recorder::Medal);
    assert!(profile.save_to(&path).is_err());
    assert_eq!(
        Settings::load_from(&path).unwrap().recorder,
        Some(Recorder::Discord)
    );
    assert_eq!(std::fs::read_dir(&fixtures.0)?.count(), 1);
    Ok(())
}

#[test]
fn settings_survive_replacement_and_recover_from_damaged_files() -> Result<()> {
    let fixtures = Fixtures::new()?;
    let path = fixtures.0.join("ClipSync").join("settings.json");
    assert!(Settings::load_from(&path).is_none());
    let mut settings = Settings {
        player: "Sky".into(),
        ..Settings::default()
    };
    settings.select(Recorder::Discord);
    settings.save_to(&path)?;
    assert_eq!(Settings::load_from(&path).unwrap().key, "Alt+C");
    settings.select(Recorder::Obs);
    settings.password = "never-on-disk".into();
    settings.obs_port = 4456;
    settings.save_to(&path)?;
    let saved = Settings::load_from(&path).unwrap();
    assert_eq!(saved.recorder, Some(Recorder::Obs));
    assert_eq!(saved.player, "Sky");
    assert_eq!(saved.obs_port, 4456);
    assert!(saved.password.is_empty());
    assert!(!std::fs::read_to_string(&path)?.contains("never-on-disk"));
    settings.select(Recorder::Medal);
    assert!(settings.password.is_empty());
    for damaged in [
        "{",
        r#"{"recorder":"Obs","obs_port":0}"#,
        r#"{"recorder":"Medal","key":"f9","group":"F9"}"#,
        r#"{"recorder":"Other","key":"Alt+F4"}"#,
        r#"{"recorder":"Discord","key":"Alt+C","group":"F12"}"#,
    ] {
        std::fs::write(&path, damaged)?;
        assert!(Settings::load_from(&path).is_none(), "{damaged}");
    }
    std::fs::write(&path, vec![b' '; Settings::LIMIT])?;
    assert_eq!(Settings::read(&path).unwrap().len(), Settings::LIMIT);
    std::fs::write(&path, vec![b' '; Settings::LIMIT + 1])?;
    assert!(Settings::read(&path).is_none());
    settings.save_to(&path)?;
    assert_eq!(Settings::load_from(&path).unwrap().key, "F8");
    assert_eq!(std::fs::read_dir(path.parent().unwrap())?.count(), 1);
    Ok(())
}

#[test]
fn every_recorder_routes_only_to_its_local_action() {
    let mut settings = Settings::default();
    for app in APPS {
        settings.select(app);
        if matches!(app, Recorder::Nvidia | Recorder::Moments | Recorder::Other) {
            assert!(settings.route().is_err());
            settings.key = "Ctrl+Alt+9".into();
        }
        let (group, target) = settings.route().unwrap();
        assert_eq!(group.to_string(), "F9");
        match target {
            Target::Obs(port, _) => {
                assert_eq!(app, Recorder::Obs);
                assert_eq!(port, 4455);
            }
            Target::Keys(recorder, save) => {
                assert_eq!(app, recorder);
                assert_eq!(save.to_string(), settings.key);
                assert_ne!(save, group);
            }
        }
    }
}

#[test]
fn default_shortcuts_match_recorder_actions() {
    assert_eq!(Recorder::Medal.default_key(), "F8");
    assert_eq!(Recorder::Discord.default_key(), "Alt+C");
    assert!(Recorder::Moments.default_key().is_empty());
    assert!(Recorder::Nvidia.default_key().is_empty());
    assert!(Recorder::Obs.default_key().is_empty());
    assert!(Recorder::Other.default_key().is_empty());
}

#[test]
fn fresh_nvidia_profiles_require_the_save_key_and_existing_choices_survive() -> Result<()> {
    let fixtures = Fixtures::new()?;
    let path = fixtures.0.join("settings.json");
    let mut profile = Settings::default();
    profile.select(Recorder::Nvidia);
    let reason = profile.route().err().unwrap().to_string();
    assert!(reason.contains("Alt+Z") && reason.contains("Save"));
    for key in ["Alt+F10", "Alt+Shift+F10", "Ctrl+F8"] {
        profile.key = key.into();
        profile.save_to(&path)?;
        assert_eq!(Settings::load_from(&path).unwrap().key, key);
    }
    Ok(())
}

#[test]
fn simulated_actions_never_inject_or_connect() {
    for app in APPS {
        let mut profile = Settings::default();
        profile.select(app);
        if matches!(app, Recorder::Nvidia | Recorder::Moments | Recorder::Other) {
            profile.key = "Ctrl+F7".into();
        }
        let (_, target) = profile.route().unwrap();
        assert!(
            target
                .trigger_while(|| true)
                .unwrap_err()
                .to_string()
                .contains("disabled")
        );
    }
}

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
    s.key = "Ctrl+V".into();
    assert!(s.route().is_err());
    s.group = "Ctrl+V".into();
    s.key = "F8".into();
    assert!(s.route().is_ok());
}
