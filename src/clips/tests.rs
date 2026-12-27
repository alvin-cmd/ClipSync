use super::*;
use std::fs;
use std::time::{Duration, Instant};

fn sample() -> Vec<u8> {
    let mut bytes = vec![5; 310_001];
    bytes[4..8].copy_from_slice(b"ftyp");
    bytes
}

#[test]
fn approval_precedes_upload_and_guest_clip_reaches_the_other_two_pcs() -> Result<()> {
    let rooms = crate::lobby::tests::clip_rooms()?.map(Arc::new);
    let members = rooms[0].members();
    let clips = [Clips::default(), Clips::default(), Clips::default()];
    let folders = [
        tempfile::tempdir()?,
        tempfile::tempdir()?,
        tempfile::tempdir()?,
    ];
    let mut workers = Vec::new();
    for i in 0..3 {
        let c = clips[i].clone();
        let lobby = Arc::downgrade(&rooms[i]);
        let dir = folders[i].path().to_path_buf();
        workers.push(std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(transport::serve(c, lobby, dir));
        }));
        clips[i].roster(&members);
    }
    let file = folders[1].path().join("private-filename.mp4");
    fs::write(&file, sample())?;
    let sender = &clips[1];
    sender.add(file.clone())?;
    assert_eq!(sender.view().queued, 1);
    assert!(!sender.view().automatic);
    assert!(sender.send(&members[..2]).is_err());
    assert!(fs::write(&file, b"swapped").is_err());
    assert_eq!(fs::read_dir(folders[0].path())?.count(), 0);
    sender.send(&members)?;
    let deadline = Instant::now() + Duration::from_secs(8);
    while sender.view().sending && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    let result = sender.view();
    assert_eq!(result.message, "Delivered to 2 of 2 players.");
    for i in [0, 2] {
        assert_eq!(clips[i].view().received, 1);
        let files = fs::read_dir(folders[i].path())?.collect::<std::io::Result<Vec<_>>>()?;
        assert_eq!(files.len(), 1);
        let path = files[0].path();
        assert_ne!(path.file_name(), file.file_name());
        assert_eq!(fs::read(path)?, sample());
    }
    assert_eq!(sender.view().received, 0);

    // Every recorder produces a new perspective of the next play. Old files
    // and previous inbox contents must never become outgoing attachments.
    let output = [
        tempfile::tempdir()?,
        tempfile::tempdir()?,
        tempfile::tempdir()?,
    ];
    for (i, c) in clips.iter().enumerate() {
        let path = output[i].path();
        fs::write(path.join("old.mp4"), sample())?;
        c.set_folder(Some(path.to_path_buf()))?;
        c.automatic(true, &members)?;
    }
    std::thread::sleep(Duration::from_millis(50));
    for (i, c) in clips.iter().enumerate() {
        let capture = c.capture().unwrap();
        std::thread::sleep(Duration::from_millis(15));
        let mut data = sample();
        data[100] = i as u8;
        fs::write(output[i].path().join("new.mp4"), data)?;
        c.after_save(capture, true);
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline
        && clips
            .iter()
            .any(|c| c.view().sending || c.view().received < 2 || c.inner.lock().unwrap().watching)
    {
        std::thread::sleep(Duration::from_millis(30));
    }
    for c in &clips {
        c.close();
    }
    for worker in workers {
        worker.join().unwrap();
    }
    for (i, c) in clips.iter().enumerate() {
        let mut angles = Vec::new();
        for entry in fs::read_dir(folders[i].path())? {
            let path = entry?.path();
            assert_eq!(path.extension().unwrap(), "mp4");
            let id = fs::read(path)?[100];
            if id < 3 {
                angles.push(id);
            }
        }
        angles.sort_unstable();
        assert_eq!(
            angles,
            (0..3u8).filter(|id| *id != i as u8).collect::<Vec<_>>(),
            "{}",
            c.view().message
        );
    }
    Ok(())
}

#[test]
fn pausing_or_changing_players_revokes_auto_share() -> Result<()> {
    let c = Clips::default();
    let players = [
        Member {
            slot: 1,
            name: "A".into(),
            peer: "a".into(),
        },
        Member {
            slot: 2,
            name: "B".into(),
            peer: "b".into(),
        },
    ];
    c.roster(&players);
    assert!(c.automatic(true, &players).is_err());
    c.inner.lock().unwrap().view.folder = Some("test".into());
    c.automatic(true, &players)?;
    c.pause(true);
    assert!(!c.view().automatic);
    assert!(c.capture().is_none());
    c.pause(false);
    c.automatic(true, &players)?;
    let mut changed = players.clone();
    changed[1].peer = "different peer".into();
    c.roster(&changed);
    assert!(!c.view().automatic);
    assert!(c.automatic(true, &players).is_err());
    Ok(())
}

#[test]
fn invalid_videos_cannot_enter_review() -> Result<()> {
    let c = Clips::default();
    let dir = tempfile::tempdir()?;
    for (name, data) in [
        ("bad.mp4", vec![0u8; 100]),
        ("bad.mp4.exe", sample()),
        ("x.mkv", sample()),
    ] {
        let path = dir.path().join(name);
        fs::write(&path, data)?;
        assert!(c.add(path).is_err());
    }
    assert_eq!(c.view().queued, 0);
    Ok(())
}

#[test]
fn ambiguous_saves_and_overlapping_requests_stay_local() -> Result<()> {
    let c = Clips::default();
    let dir = tempfile::tempdir()?;
    let players = [
        Member {
            slot: 1,
            name: "A".into(),
            peer: "a".into(),
        },
        Member {
            slot: 2,
            name: "B".into(),
            peer: "b".into(),
        },
    ];
    c.roster(&players);
    c.set_folder(Some(dir.path().into()))?;
    c.automatic(true, &players)?;
    let first = c.capture().unwrap();
    assert!(c.capture().is_none());
    c.after_save(first, true);
    let next = c.capture().unwrap();
    std::thread::sleep(Duration::from_millis(30));
    for name in ["one.mp4", "two.mp4"] {
        fs::write(dir.path().join(name), sample())?;
    }
    c.after_save(next, true);
    let end = Instant::now() + Duration::from_secs(3);
    while c.inner.lock().unwrap().watching && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        c.view().message.contains("Several videos"),
        "{}",
        c.view().message
    );
    assert!(!c.view().sending);
    assert_eq!(c.view().queued, 0);
    Ok(())
}
