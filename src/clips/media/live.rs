use super::*;
use std::time::{Duration, Instant};
#[test]
#[ignore = "Requires CLIPSYNC_TEST_AUDIO with a four-second test recording and Windows codecs"]
fn native_audio_track() -> Result<()> {
    let source = Clip::local(std::env::var("CLIPSYNC_TEST_AUDIO")?.into())?;
    let dir = std::path::PathBuf::from(std::env::var("CLIPSYNC_TEST_OUTPUT")?);
    let wave = waveform(&source, 4 * SECOND, || true)?;
    let quiet = wave.peak(MIN..SECOND - MIN);
    let loud = wave.peak(SECOND + MIN..2 * SECOND);
    println!("peaks {quiet:?} {loud:?}");
    ensure!(quiet > 0.1 && loud > 0.7 && loud > quiet * 1.35);
    let mut cut = Cut::all(4 * SECOND);
    cut.separate();
    cut.split_audio(SECOND).unwrap();
    cut.split_audio(3 * SECOND).unwrap();
    cut.audio.as_mut().unwrap()[1].muted = true;
    let out = export(&source, &cut, &dir)?;
    println!("Partial mute {}", out.path.display());
    let p = Player::new(
        &eframe::egui::Context::default(),
        source.clone(),
        Some(cut.clone()),
        true,
    );
    let began = Instant::now();
    loop {
        let v = p.snapshot();
        if let Some(msg) = v.error {
            anyhow::bail!("{msg}");
        }
        if v.frame.is_some() && v.duration == 4 * SECOND && v.has_audio {
            break;
        }
        ensure!(
            began.elapsed() < Duration::from_secs(12),
            "Preview timed out."
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    cut.silent = true;
    export(&source, &cut, &dir)?;
    let mut trimmed = Cut::all(4 * SECOND);
    trimmed.separate();
    trimmed.split_audio(2 * SECOND).unwrap();
    trimmed.trim(Track::Audio, 0, Edge::Right, SECOND).unwrap();
    trimmed
        .trim(Track::Audio, 1, Edge::Left, 3 * SECOND)
        .unwrap();
    let edited = export(&source, &trimmed.joined(), &dir)?;
    println!("Audio edge trim {}", edited.path.display());
    Ok(())
}
#[test]
#[ignore = "Requires CLIPSYNC_TEST_VIDEO and Windows video codecs"]
fn native_media() -> Result<()> {
    let source = Clip::local(std::env::var("CLIPSYNC_TEST_VIDEO")?.into())?;
    let (poster_frame, length) = poster(&source.path, false)?;
    ensure!(poster_frame.pixels[0].b() > 200 && poster_frame.pixels[0].r() < 50);
    ensure!((length - 4 * SECOND).abs() <= MIN);
    let temp = tempfile::tempdir()?;
    let dir = std::env::var_os("CLIPSYNC_TEST_OUTPUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| temp.path().to_owned());
    let ctx = eframe::egui::Context::default();
    let mut cut = None;
    for _ in 0..2 {
        let p = Player::new(&ctx, source.clone(), cut.clone(), true);
        let start = Instant::now();
        p.send(Command::Filmstrip);
        let mut count = 0;
        let mut thumbs = 0;
        loop {
            let v = p.snapshot();
            if let Some(msg) = v.error {
                anyhow::bail!("{msg}");
            }
            if let Some(frame) = v.frame {
                count += 1;
                if count < 4 {
                    println!(
                        "frame {count} at {} of {} {:?} {:?}",
                        v.position, v.duration, frame.size, frame.pixels[0]
                    );
                }
                if count == 1 {
                    p.send(Command::Seek(v.duration * 3 / 4));
                }
            }
            thumbs += v.thumbs.len();
            if count >= 2 && thumbs == THUMBS && !v.playing {
                p.send(Command::Play(true));
            }
            if v.playing && count >= 5 {
                println!("{count} frames and {thumbs} thumbnails");
                if cut.is_none() {
                    let mut track = Cut::all(v.duration);
                    track.split(SECOND).unwrap();
                    track.split(3 * SECOND).unwrap();
                    cut = track.delete(1);
                }
                break;
            }
            ensure!(
                start.elapsed() < Duration::from_secs(17),
                "{count} frames, {thumbs} thumbnails"
            );
            std::thread::sleep(Duration::from_millis(12));
        }
    }
    let mut cut = cut.context("Supply a four-second test clip.")?;
    for silent in [false, true] {
        cut.silent = silent;
        let out = export(&source, &cut, &dir)?;
        ensure!(out.identity != source.identity);
        println!("Saved {}", out.path.display());
    }
    let mut trimmed = Cut::all(4 * SECOND);
    trimmed.split(2 * SECOND).unwrap();
    trimmed.trim(Track::Video, 0, Edge::Right, SECOND).unwrap();
    trimmed
        .trim(Track::Video, 1, Edge::Left, 3 * SECOND)
        .unwrap();
    let edited = export(&source, &trimmed.joined(), &dir)?;
    println!("Video edge trim {}", edited.path.display());
    Ok(())
}
