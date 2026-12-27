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
        mark_running(&mut active, &file.encode_utf16().collect::<Vec<_>>());
    }
    assert_eq!(active, empty);
    for app in APPS {
        for file in app.executables() {
            let mut one = empty;
            let name: Vec<_> = file.to_ascii_uppercase().encode_utf16().collect();
            mark_running(&mut one, &name);
            assert_eq!(one, APPS.map(|recorder| recorder == app));
            mark_running(&mut active, &name);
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
    let mut restored = Settings::load_from(&path).unwrap();
    assert!(restored.prefer_auto);
    assert_eq!(restored.clip_folder, profile.clip_folder);
    restored.select(Recorder::Medal);
    assert!(!restored.prefer_auto && restored.clip_folder.is_none());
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
    std::fs::write(&path, vec![b' '; 8193])?;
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
        if matches!(app, Recorder::Other | Recorder::Moments) {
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
