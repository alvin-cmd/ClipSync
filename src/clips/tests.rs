use super::*;
use std::fs;
use std::time::{Duration, Instant};

fn sample() -> Vec<u8> {
    let mut bytes = vec![5; 310_001];
    bytes[..4].copy_from_slice(&16u32.to_be_bytes());
    bytes[4..8].copy_from_slice(b"ftyp");
    bytes
}

fn peers(size: usize) -> Result<Vec<Arc<Lobby>>> {
    let rooms: Vec<_> = crate::lobby::tests::clip_rooms(size)?
        .into_iter()
        .map(Arc::new)
        .collect();
    let members = rooms[0].members();
    let end = Instant::now() + Duration::from_secs(5);
    while rooms.iter().any(|room| room.members() != members) {
        assert!(Instant::now() < end, "Roster did not converge.");
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(rooms)
}

#[test]
fn eight_simultaneous_uploads_deliver_all_fifty_six_distinct_copies() -> Result<()> {
    let rooms = peers(8)?;
    let members = rooms[0].members();
    let output = tempfile::tempdir()?;
    let mut inboxes = Vec::new();
    let mut workers = Vec::new();
    for (i, room) in rooms.iter().enumerate() {
        let folder = tempfile::tempdir()?;
        let worker = Worker::new(room, Some(folder.path().into()), &members);
        let path = output.path().join(format!("angle{i}.mp4"));
        let mut bytes = sample();
        bytes[100] = i as u8;
        fs::write(&path, bytes)?;
        worker.clips.add(path)?;
        workers.push(worker);
        inboxes.push(folder);
    }
    let start = Instant::now();
    for worker in &workers {
        let c = &worker.clips;
        c.send(&members, c.view().next.unwrap().2)?;
    }
    while workers.iter().any(|w| w.clips.view().sending) {
        assert!(start.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(10));
    }
    eprintln!(
        "Eight-way distribution including receipts took {:?}",
        start.elapsed()
    );
    for (i, worker) in workers.iter().enumerate() {
        let view = worker.clips.view();
        assert_eq!(view.last_delivery, "Delivered to 7 of 7 players.");
        assert_eq!(view.received, 7);
        let mut sources = Vec::new();
        for path in fs::read_dir(inboxes[i].path())? {
            let bytes = fs::read(path?.path())?;
            let mut expected = sample();
            expected[100] = bytes[100];
            assert!(bytes == expected);
            sources.push(usize::from(bytes[100]));
        }
        sources.sort_unstable();
        assert_eq!(sources, (0..8).filter(|&j| j != i).collect::<Vec<_>>());
    }
    Ok(())
}

#[test]
#[ignore = "Writes and verifies a 512 MiB replay on three local peers"]
fn maximum_size_forwarding_preserves_every_block() -> Result<()> {
    use std::io::{Read, Write};
    let rooms = peers(3)?;
    let members = rooms[0].members();
    let folders = [
        tempfile::tempdir()?,
        tempfile::tempdir()?,
        tempfile::tempdir()?,
    ];
    let workers =
        [0, 1, 2].map(|i| Worker::new(&rooms[i], Some(folders[i].path().into()), &members));
    let path = folders[1].path().join("limit.mp4");
    const BLOCK: usize = 1024 * 1024;
    let mut block = vec![0u8; BLOCK];
    block[..8].copy_from_slice(&sample()[..8]);
    let blocks = files::MAX_BYTES / BLOCK as u64;
    let mut out = fs::File::create_new(&path)?;
    for i in 0..blocks {
        block[8..16].copy_from_slice(&i.to_le_bytes());
        out.write_all(&block)?;
    }
    drop(out);
    let sender = &workers[1].clips;
    sender.add(path)?;
    let id = sender.view().next.unwrap().2;
    let start = Instant::now();
    sender.send(&members, id)?;
    let mut sent = 0;
    while sender.view().sending {
        assert!(start.elapsed() < Duration::from_secs(300));
        if let Some((bytes, total)) = sender.view().progress {
            assert_eq!(total, files::MAX_BYTES);
            assert!((sent..=total).contains(&bytes));
            sent = bytes;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(sender.view().last_delivery, "Delivered to 2 of 2 players.");
    eprintln!(
        "512 MiB upload + forwarding and receipts took {:?}",
        start.elapsed()
    );
    let mut received = vec![0u8; BLOCK];
    for i in [0, 2] {
        let files = fs::read_dir(folders[i].path())?.collect::<std::io::Result<Vec<_>>>()?;
        assert_eq!(files.len(), 1);
        let mut f = fs::File::open(files[0].path())?;
        for j in 0..blocks {
            block[8..16].copy_from_slice(&j.to_le_bytes());
            f.read_exact(&mut received)?;
            assert!(received == block, "wrong bytes at recipient {i}, block {j}");
        }
        assert_eq!(f.read(&mut received)?, 0);
    }
    Ok(())
}

#[test]
fn approved_transfer_only_contains_the_rendered_copy() -> Result<()> {
    let rooms = peers(2)?;
    let members = rooms[0].members();
    let dir = tempfile::tempdir()?;
    let inbox = tempfile::tempdir()?;
    let host = Worker::new(&rooms[0], Some(dir.path().into()), &members);
    let guest = Worker::new(&rooms[1], Some(inbox.path().into()), &members);
    let sender = &host.clips;
    let path = dir.path().join("original.mp4");
    let mut original = sample();
    original.extend_from_slice(b"private material");
    fs::write(&path, &original)?;
    sender.add(path.clone())?;
    let id = sender.view().next.unwrap().2;
    let source = sender.preview(id)?;
    let edited = dir.path().join("edited.mp4");
    fs::write(&edited, sample())?;
    let copy = Clip::local(edited)?;
    sender.roster(&members);
    sender.use_edit(&source, &copy);
    assert!(sender.send(&members, id).is_err());
    assert_eq!(sender.review_id(&source), None);
    assert!(!sender.view().sending);
    assert_eq!(guest.clips.view().received, 0);
    sender.send(&members, sender.review_id(&copy).unwrap())?;
    let deadline = Instant::now() + Duration::from_secs(8);
    while sender.view().sending && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(15));
    }
    assert_eq!(guest.clips.view().received, 1);
    let received = fs::read_dir(inbox.path())?.next().unwrap()?.path();
    assert_eq!(fs::read(received)?, sample());
    assert_eq!(fs::read(path)?, original);
    Ok(())
}

#[test]
fn approval_precedes_upload_and_guest_clip_reaches_the_other_two_pcs() -> Result<()> {
    let rooms = peers(3)?;
    let members = rooms[0].members();
    let folders = [
        tempfile::tempdir()?,
        tempfile::tempdir()?,
        tempfile::tempdir()?,
    ];
    let workers =
        [0, 1, 2].map(|i| Worker::new(&rooms[i], Some(folders[i].path().into()), &members));
    let clips = workers.each_ref().map(|worker| worker.clips.clone());
    let file = folders[1].path().join("private-filename.mp4");
    fs::write(&file, sample())?;
    let sender = &clips[1];
    sender.add(file.clone())?;
    assert_eq!(sender.view().queued, 1);
    assert!(!sender.view().automatic);
    let id = sender.view().next.unwrap().2;
    assert!(sender.send(&members[..2], id).is_err());
    assert!(fs::write(&file, b"swapped").is_err());
    assert_eq!(fs::read_dir(folders[0].path())?.count(), 0);
    sender.send(&members, id)?;
    let deadline = Instant::now() + Duration::from_secs(8);
    while sender.view().sending && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    let result = sender.view();
    assert_eq!(result.last_delivery, "Delivered to 2 of 2 players.");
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
        std::thread::sleep(Duration::from_millis(30));
        let mut data = sample();
        data[100] = i as u8;
        fs::write(output[i].path().join("new.mp4"), data)?;
        c.after_save(capture, true, Some(output[i].path().join("new.mp4")));
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline
        && clips
            .iter()
            .any(|c| c.view().sending || c.view().received < 2 || c.inner.lock().unwrap().watching)
    {
        std::thread::sleep(Duration::from_millis(30));
    }
    drop(workers);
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
    let players = players();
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
    let players = players();
    c.roster(&players);
    c.set_folder(Some(dir.path().into()))?;
    c.automatic(true, &players)?;
    let first = c.capture().unwrap();
    assert!(c.capture().is_none());
    c.after_save(first, true, None);
    let next = c.capture().unwrap();
    std::thread::sleep(Duration::from_millis(30));
    for name in ["one.mp4", "two.mp4"] {
        fs::write(dir.path().join(name), sample())?;
    }
    c.after_save(next, true, None);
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

fn players() -> [Member; 2] {
    [
        Member {
            slot: 1,
            name: "One".into(),
            peer: "a".into(),
        },
        Member {
            slot: 2,
            name: "Two".into(),
            peer: "b".into(),
        },
    ]
}

fn finish_watch(c: &Clips) {
    let deadline = Instant::now() + Duration::from_secs(4);
    while c.inner.lock().unwrap().watching {
        assert!(
            Instant::now() < deadline,
            "Folder watcher failed to finish."
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn keeping_a_manually_selected_replay_wins_over_pending_auto_match() -> Result<()> {
    let c = Clips::default();
    let dir = tempfile::tempdir()?;
    c.roster(&players());
    c.set_folder(Some(dir.path().into()))?;
    c.automatic(true, &players())?;
    let capture = c.capture().unwrap();
    std::thread::sleep(Duration::from_millis(30));
    let path = dir.path().join("chosen.mp4");
    fs::write(&path, sample())?;
    c.add(path.clone())?;
    c.skip(c.view().next.unwrap().2)?;
    c.after_save(capture, true, Some(path));
    finish_watch(&c);
    assert_eq!(c.view().queued, 0);
    assert!(!c.view().sending);
    assert!(c.view().automatic);
    Ok(())
}

#[test]
fn shortcuts_never_authorize_unrelated_new_files() -> Result<()> {
    let c = Clips::default();
    let folder = tempfile::tempdir()?;
    c.roster(&players());
    c.set_folder(Some(folder.path().into()))?;
    // Exercise the underlying safeguard even with automatic mode enabled.
    c.automatic(true, &players())?;
    let capture = c.capture().unwrap();
    std::thread::sleep(Duration::from_millis(30));
    let path = folder.path().join("unrelated.mp4");
    fs::write(&path, sample())?;
    c.after_save(capture, true, None);
    finish_watch(&c);
    assert!(!c.view().sending);
    assert_eq!(c.view().queued, 1);
    let (review, _, id) = c.view().next.unwrap();
    assert_eq!(review, path);
    c.skip(id)?;
    let second = c.capture().unwrap();
    c.after_save(second, true, Some(path)); // pre-existing file
    finish_watch(&c);
    assert!(!c.view().sending);
    assert_eq!(c.view().queued, 0);
    Ok(())
}

#[test]
fn confirmed_path_must_be_unique_fresh_and_inside_the_selected_folder() -> Result<()> {
    let c = Clips::default();
    let dir = tempfile::tempdir()?;
    let nested = dir.path().join("elsewhere");
    fs::create_dir(&nested)?;
    c.roster(&players());
    c.set_folder(Some(dir.path().into()))?;
    c.automatic(true, &players())?;
    for case in 0..4 {
        let capture = c.capture().unwrap();
        std::thread::sleep(Duration::from_millis(30));
        let path = dir.path().join(format!("new-{case}.mp4"));
        fs::write(&path, sample())?;
        let reported = match case {
            0 => nested.join("other.mp4"),
            1 => dir.path().join("absent.mp4"),
            2 => {
                fs::write(dir.path().join("second.mp4"), sample())?;
                path
            }
            _ => {
                fs::hard_link(&path, nested.join("same.mp4"))?;
                path
            }
        };
        c.after_save(capture, true, Some(reported));
        finish_watch(&c);
        assert!(!c.view().sending, "case {case}");
        assert_eq!(c.view().queued, 0, "case {case}");
    }
    Ok(())
}

#[test]
fn stale_actions_and_revoked_watches_do_not_authorize_another_clip() -> Result<()> {
    let c = Clips::default();
    let dir = tempfile::tempdir()?;
    c.roster(&players());
    c.set_folder(Some(dir.path().into()))?;
    for name in ["one.mp4", "two.mp4"] {
        let path = dir.path().join(name);
        fs::write(&path, sample())?;
        c.add(path)?;
    }
    let old = c.view().next.unwrap().2;
    c.skip(old)?;
    assert!(c.send(&players(), old).is_err());
    assert!(c.skip(old).is_err());
    assert!(c.preview(old).is_err());
    assert_eq!(c.view().queued, 1);
    let id = c.view().next.unwrap().2;
    c.send(&players(), id)?;
    assert!(c.view().sending);
    c.replace_folder(Some(dir.path().to_path_buf()));
    assert!(!c.view().sending);
    assert!(c.inner.lock().unwrap().outgoing.is_none());

    c.automatic(true, &players())?;
    let stale = c.capture().unwrap();
    std::thread::sleep(Duration::from_millis(30));
    let path = dir.path().join("stale.mp4");
    fs::write(&path, sample())?;
    c.automatic(false, &[])?;
    c.automatic(true, &players())?;
    c.after_save(stale, true, Some(path));
    c.roster(&players()); // a rapid leave/rejoin can restore the same roster
    assert!(!c.view().automatic);
    assert!(!c.view().sending);
    c.close();
    assert_eq!(c.view().queued, 0);
    assert!(c.add(dir.path().join("one.mp4")).is_err());
    Ok(())
}

#[test]
fn paths_containers_readers_and_queue_limits() -> Result<()> {
    for name in [
        r"\\other\share\game.mp4",
        r"\\?\C:\clips\file.mp4",
        r"X:relative.mp4",
        r"/rooted.mp4",
        r"C:\folder\..\file.mp4",
        r"C:\folder.\file.mp4",
        r"C:\folder \file.mp4",
        r"C:\clips\foo.mp4:bar.mp4",
        r"C:\clips\nul.mp4",
        r"C:\clips\lPt1.mp4",
        r"C:\clips\COM².mp4",
        "C:\\clips\\name\u{202e}exe.mp4",
        "C:\\clips\\hidden\0.mp4",
    ] {
        assert!(!local_path(std::path::Path::new(name)), "{name}");
    }
    assert!(local_path(std::path::Path::new(
        r"C:\games\冬\Съёмка 1.mp4"
    )));
    let dir = tempfile::tempdir()?;
    let mp4 = dir.path().join("review.MP4");
    let mut invalid = sample();
    invalid[..2].copy_from_slice(b"MZ");
    fs::write(&mp4, &invalid)?;
    assert!(Clip::open(mp4.clone()).is_err());
    invalid[..4].copy_from_slice(&u32::MAX.to_be_bytes());
    fs::write(&mp4, &invalid)?;
    assert!(Clip::open(mp4.clone()).is_err());
    fs::write(&mp4, sample())?;
    assert!(open(&mp4).is_err()); // generic shell action is restricted to the inbox
    let mut clip = Clip::open(mp4.clone())?;
    let elsewhere = dir.path().join("other.mp4");
    fs::write(&elsewhere, invalid)?;
    clip.path = elsewhere; // a stale display path must never be used for bytes
    use std::io::Read;
    let mut a = clip.reader()?;
    let mut b = clip.reader()?;
    let mut bytes = Vec::new();
    a.read_to_end(&mut bytes)?;
    assert_eq!(bytes, sample());
    bytes.clear();
    b.read_to_end(&mut bytes)?;
    assert_eq!(bytes, sample());

    let c = Clips::default();
    for i in 0..QUEUE_LIMIT {
        let path = dir.path().join(format!("review{i}.mp4"));
        fs::write(&path, sample())?;
        c.add(path.clone())?;
        assert!(c.add(path).is_err());
    }
    assert!(c.add(mp4).is_err());
    assert_eq!(c.view().queued, QUEUE_LIMIT);
    Ok(())
}

struct Worker {
    clips: Clips,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Worker {
    fn new(room: &Arc<Lobby>, inbox: Option<PathBuf>, members: &[Member]) -> Self {
        let clips = Clips::default();
        clips.roster(members);
        Self::start(room, inbox, clips)
    }

    fn start(room: &Arc<Lobby>, inbox: Option<PathBuf>, clips: Clips) -> Self {
        let init = clips.clone();
        let lobby = Arc::downgrade(room);
        let thread = std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(transport::serve(init, lobby, inbox));
        });
        Self {
            clips,
            thread: Some(thread),
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.clips.close();
        self.thread.take().unwrap().join().unwrap();
    }
}

fn loopback<T>(future: impl std::future::Future<Output = Result<T>>) -> Result<T> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async { tokio::time::timeout(Duration::from_secs(25), future).await? })
}

async fn offer(
    conn: &iroh::endpoint::Connection,
    data: &serde_json::Value,
) -> Result<(iroh::endpoint::SendStream, iroh::endpoint::RecvStream)> {
    let (mut out, ack) = conn.open_bi().await?;
    let header = serde_json::to_vec(data)?;
    out.write_all(&(header.len() as u16).to_be_bytes()).await?;
    out.write_all(&header).await?;
    Ok((out, ack))
}

#[test]
fn loopback_rejects_bad_offers_truncation_overruns_and_incomplete_downloads() -> Result<()> {
    use serde_json::json;
    let rooms = peers(3)?;
    let members = rooms[0].members();
    let folder = tempfile::tempdir()?;
    let worker = Worker::new(&rooms[0], Some(folder.path().into()), &members);
    let conn = rooms[1].connection(shortroom::HOST_SLOT).unwrap();
    let mut audience: Vec<_> = members.iter().map(|m| (m.slot, m.peer.clone())).collect();
    audience.sort_unstable();
    let bytes = sample();
    let valid =
        json!({"from":rooms[1].slot(), "players":audience, "size":bytes.len(), "ext":"mp4"});
    loopback(async {
        for (field, invalid) in [
            ("from", json!(rooms[2].slot())),
            ("players", json!(&audience[..2])),
            ("size", json!(files::MAX_BYTES + 1)),
            ("ext", json!("mov.exe")),
            ("filename", json!("private.mp4")),
        ] {
            let mut bad = valid.clone();
            bad[field] = invalid;
            let (_out, mut ack) = offer(&conn, &bad).await?;
            assert!(ack.read_exact(&mut [0]).await.is_err(), "{field}");
        }
        let mut extra = bytes.clone();
        extra.push(0);
        for bad in [&bytes[..bytes.len() - 1], extra.as_slice(), &[0u8; 100_000]] {
            let (mut stream, mut ack) = offer(&conn, &valid).await?;
            let mut reply = [0];
            ack.read_exact(&mut reply).await?;
            assert_eq!(reply, [1]);
            let _ = stream.write_all(bad).await;
            let _ = stream.finish();
            assert!(ack.read_exact(&mut reply).await.is_err());
        }
        for cancel in 0..3 {
            let (mut stream, mut ack) = offer(&conn, &valid).await?;
            let mut reply = [0];
            ack.read_exact(&mut reply).await?;
            assert_eq!(reply, [1]);
            stream.write_all(&bytes[..100_000]).await?;
            tokio::time::sleep(Duration::from_millis(30)).await;
            match cancel {
                0 => worker.clips.pause(true),
                1 => worker.clips.roster(&members),
                _ => worker.clips.close(),
            }
            assert!(ack.read_exact(&mut reply).await.is_err());
            if cancel == 0 {
                let (_out, mut declined) = offer(&conn, &valid).await?;
                assert!(declined.read_exact(&mut reply).await.is_err());
                worker.clips.pause(false);
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
        Ok(())
    })?;
    assert_eq!(worker.clips.view().received, 0);
    drop(worker);
    assert_eq!(fs::read_dir(folder.path())?.count(), 0);
    Ok(())
}

#[test]
fn loopback_cancellation_and_live_roster_guard_stop_waiting_uploads() -> Result<()> {
    let rooms = peers(3)?;
    let members = rooms[0].members();
    let folder = tempfile::tempdir()?;
    let worker = Worker::new(&rooms[1], None, &members);
    let guest = &worker.clips;
    let path = folder.path().join("recording.mp4");
    fs::write(&path, sample())?;
    guest.set_folder(Some(folder.path().into()))?;
    let host = rooms[0].connection(rooms[1].slot()).unwrap();
    loopback(async {
        for action in 0..4 {
            guest.automatic(true, &members)?;
            let review = if action == 0 {
                let capture = guest.capture().unwrap();
                tokio::time::sleep(Duration::from_millis(30)).await;
                let replay = folder.path().join("automatic.mp4");
                fs::write(&replay, sample())?;
                guest.after_save(capture, true, Some(replay));
                None
            } else {
                guest.add(path.clone())?;
                let id = guest.view().next.unwrap().2;
                guest.send(&members, id)?;
                Some(id)
            };
            let (mut ack, mut input) = host.accept_bi().await?;
            let mut len = [0; 2];
            input.read_exact(&mut len).await?;
            let mut header = vec![0; usize::from(u16::from_be_bytes(len))];
            input.read_exact(&mut header).await?;
            assert!(!String::from_utf8_lossy(&header).contains("recording.mp4"));
            match action {
                0 => guest.automatic(false, &[])?,
                1 => guest.replace_folder(Some(folder.path().into())),
                2 => {
                    // A manual approval survives both a mode change and a
                    // settings save reapplying an already-disabled mode.
                    guest.automatic(false, &[])?;
                    guest.automatic(false, &[])?;
                    assert!(guest.view().sending);
                    ack.write_all(&[1]).await?;
                    let bytes = input.read_to_end(sample().len()).await?;
                    assert_eq!(bytes, sample());
                    let total = bytes.len() as u64;
                    assert_eq!(guest.view().progress, Some((total, total)));
                    // Simulate a lost delivery receipt. Don't retry on our own.
                    ack.finish()?;
                    while guest.view().sending {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                    assert!(guest.view().last_delivery.contains("unconfirmed"));
                    let review = review.unwrap();
                    assert!(guest.send(&members, review).is_err());
                    let again = guest.view().next.unwrap().2;
                    assert_ne!(again, review);
                    guest.skip(again)?;
                    continue;
                }
                _ => {
                    let departing = members.iter().find(|p| p.slot == rooms[2].slot()).unwrap();
                    rooms[0].action(crate::lobby::Action::Remove(
                        departing.slot,
                        departing.peer.clone(),
                    ))?;
                    while rooms[1].members().len() == members.len() {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                    // Delay the UI roster event. The independent transport
                    // check must still fail before it queues any media.
                    ack.write_all(&[1]).await?;
                }
            }
            assert!(input.read_exact(&mut [0]).await.is_err());
            while guest.view().sending {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            assert!(guest.view().progress.is_none());
        }
        Ok(())
    })?;
    Ok(())
}

#[test]
fn recorder_folder_excludes_inbox_aliases_and_nested_directories() -> Result<()> {
    let dir = inbox()?;
    let child = dir.join("child");
    fs::create_dir(&child)?;
    assert!(check_folder(&dir).is_err());
    assert!(check_folder(&child).is_err());
    let alias = dir.with_file_name("iNbOx").join("child");
    if alias.exists() {
        assert!(check_folder(&alias).is_err());
    }
    let output = dir.parent().unwrap().join("recordings");
    fs::create_dir(&output)?;
    check_folder(&output)?;
    // Symlinks may require developer mode on Windows.
    let link = output.join("redirected");
    if std::os::windows::fs::symlink_dir(&dir, &link).is_ok() {
        assert!(check_folder(&link).is_err());
        assert!(check_folder(&link.join("child")).is_err());
    }
    Ok(())
}

#[test]
fn mov_and_ebml_signatures_need_plausible_lengths() {
    let mut head = *b"\0\0\0\x14ftypqt  ";
    assert!(files::valid_container("mov", &head, 100));
    assert!(!files::valid_container("mov", &head, 16));
    head = [
        0x1a, 0x45, 0xdf, 0xa3, 0x9f, 0x42, 0x86, 0x81, 1, 0x42, 0xf7, 0x81,
    ];
    for ext in ["mkv", "webm"] {
        assert!(files::valid_container(ext, &head, 100));
        assert!(!files::valid_container(ext, &head, 18));
    }
    head[4] = 0;
    assert!(!files::valid_container("mkv", &head, 100));
}

#[test]
fn obs_aliases_require_the_same_folder_and_file_identity() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let folder = dir.path().join("Recorder");
    fs::create_dir(&folder)?;
    let c = Clips::default();
    c.roster(&players());
    c.set_folder(Some(folder.clone()))?;
    c.automatic(true, &players())?;
    let capture = c.capture().unwrap();
    std::thread::sleep(Duration::from_millis(30));
    let actual = folder.join("Game.MP4");
    fs::write(&actual, sample())?;
    let reported = dir.path().join("RECORDER").join("game.mp4");
    // On a case-sensitive directory this alias really is a different file.
    let alias_exists = reported.exists();
    c.after_save(capture, true, Some(reported));
    finish_watch(&c);
    assert_eq!(c.view().sending, alias_exists, "{}", c.view().message);
    if alias_exists {
        let q = c.inner.lock().unwrap();
        assert_eq!(q.outgoing.as_ref().unwrap().path, actual);
    }
    c.close();
    Ok(())
}

#[test]
fn resume_discards_backlogged_offers_but_an_initial_join_does_not() -> Result<()> {
    let rooms = peers(3)?;
    let members = rooms[0].members();
    let folder = tempfile::tempdir()?;
    let conn = rooms[1].connection(shortroom::HOST_SLOT).unwrap();
    let mut audience: Vec<_> = members.iter().map(|m| (m.slot, m.peer.clone())).collect();
    audience.sort_unstable();
    let valid =
        serde_json::json!({"from":rooms[1].slot(), "players":audience, "size":1000, "ext":"mp4"});
    loopback(async {
        for paused in [true, false] {
            let clips = Clips::default();
            clips.roster(&members);
            clips.pause(paused);
            let mut replies = Vec::new();
            for _ in 0..3 {
                let (mut out, ack) = offer(&conn, &valid).await?;
                out.finish()?;
                // Ensure the transport has seen each offer before waking
                // the worker. Simulate coalesced pause/resume notifications.
                out.stopped().await?;
                replies.push(ack);
            }
            clips.pause(false);
            let worker = Worker::start(&rooms[0], Some(folder.path().into()), clips);
            for mut ack in replies {
                let mut byte = [0];
                if paused {
                    assert!(ack.read_exact(&mut byte).await.is_err());
                } else {
                    ack.read_exact(&mut byte).await?;
                    assert_eq!(byte, [1]);
                }
            }
            if paused {
                let (_out, mut ack) = offer(&conn, &valid).await?;
                let mut byte = [0];
                ack.read_exact(&mut byte).await?;
                assert_eq!(byte, [1]);
            }
            assert_eq!(worker.clips.view().received, 0);
        }
        Ok(())
    })?;
    assert_eq!(fs::read_dir(folder.path())?.count(), 0);
    Ok(())
}

#[test]
fn silent_recipient_still_yields_a_partial_receipt_that_survives_inbox_traffic() -> Result<()> {
    let rooms = peers(3)?;
    let members = rooms[0].members();
    let source = tempfile::tempdir()?;
    let inbox = tempfile::tempdir()?;
    let sender_inbox = tempfile::tempdir()?;
    let host = Worker::new(&rooms[0], Some(inbox.path().into()), &members);
    let worker = Worker::new(&rooms[1], Some(sender_inbox.path().into()), &members);
    let sender = &worker.clips;
    let silent = rooms[2].connection(shortroom::HOST_SLOT).unwrap();
    let file = source.path().join("new.mp4");
    let bytes = sample();
    fs::write(&file, &bytes)?;
    sender.add(file.clone())?;
    sender.send(&members, sender.view().next.unwrap().2)?;
    loopback(async {
        let (mut silent_ack, mut input) = silent.accept_bi().await?;
        let mut len = [0; 2];
        input.read_exact(&mut len).await?;
        let mut header = vec![0; usize::from(u16::from_be_bytes(len))];
        input.read_exact(&mut header).await?;
        silent_ack.write_all(&[1]).await?;
        assert_eq!(input.read_to_end(bytes.len()).await?, bytes);
        // Keep this stream open and withhold the final receipt. The host
        // should report its own copy before the sender times out.
        while sender.view().sending {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        drop(silent_ack);
        let result = sender.view().last_delivery;
        assert!(result.contains("1 of 2"), "{result}");
        assert_eq!(host.clips.view().received, 1);
        assert_eq!(sender.view().queued, 0);
        sender.add(file.clone())?;
        sender.skip(sender.view().next.unwrap().2)?;
        assert_eq!(sender.view().last_delivery, result);

        let from_host = rooms[0].connection(rooms[1].slot()).unwrap();
        let mut audience: Vec<_> = members.iter().map(|m| (m.slot, m.peer.clone())).collect();
        audience.sort_unstable();
        let data = serde_json::json!({"from":shortroom::HOST_SLOT, "players":audience, "size":bytes.len(), "ext":"mp4"});
        let (mut out, mut ack) = offer(&from_host, &data).await?;
        let mut reply = [0];
        ack.read_exact(&mut reply).await?;
        assert_eq!(reply, [1]);
        out.write_all(&bytes).await?;
        out.finish()?;
        assert_eq!(ack.read_to_end(1).await?, [1]);
        assert_eq!(sender.view().received, 1);
        assert_eq!(sender.view().last_delivery, result);
        sender.add(file)?;
        sender.send(&members, sender.view().next.unwrap().2)?;
        assert!(sender.view().last_delivery.is_empty());
        sender.pause(true);
        assert!(sender.view().last_delivery.contains("canceled"));
        Ok(())
    })
}
