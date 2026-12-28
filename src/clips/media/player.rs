use super::*;
use eframe::egui::{self, ColorImage};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};
use windows::{
    Foundation::TypedEventHandler,
    Graphics::{
        DirectX::DirectXPixelFormat,
        Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, SoftwareBitmap},
    },
    Media::{
        Core::MediaSource,
        Editing::VideoFramePrecision,
        Playback::{MediaPlayer, MediaPlayerFailedEventArgs},
        VideoFrame,
    },
    Storage::Streams::{Buffer, DataReader},
    core::IInspectable,
};

pub enum Command {
    Play(bool),
    Seek(i64),
    Mute(bool),
    Filmstrip,
    Visible(Span),
    Frame,
    End,
    Failed,
    Close,
}

#[derive(Default)]
pub struct Snapshot {
    pub has_audio: bool,
    pub duration: i64,
    pub position: i64,
    pub playing: bool,
    pub frame: Option<ColorImage>,
    pub thumbs: Vec<ColorImage>,
    pub thumb_range: Option<Span>,
    pub error: Option<String>,
}

pub struct Player {
    tx: mpsc::Sender<Command>,
    view: Arc<Mutex<Snapshot>>,
}

impl Player {
    pub fn new(ctx: &egui::Context, clip: Clip, cut: Option<Cut>, muted: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let view = Arc::new(Mutex::new(Snapshot::default()));
        let worker = Worker {
            ctx: ctx.clone(),
            tx: tx.clone(),
            rx,
            view: view.clone(),
        };
        if std::thread::Builder::new()
            .name("clip-player".into())
            .spawn(move || {
                if let Err(e) = worker.run(clip, cut, muted) {
                    worker.view.lock().unwrap().error =
                        Some(format!("Windows couldn’t play this clip. {e}"));
                    worker.ctx.request_repaint();
                }
            })
            .is_err()
        {
            view.lock().unwrap().error = Some("Couldn’t start the player.".into());
        }
        Self { tx, view }
    }

    pub fn send(&self, cmd: Command) {
        let _ = self.tx.send(cmd);
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut v = self.view.lock().unwrap();
        Snapshot {
            has_audio: v.has_audio,
            position: v.position,
            duration: v.duration,
            playing: v.playing,
            frame: v.frame.take(),
            thumbs: std::mem::take(&mut v.thumbs),
            thumb_range: v.thumb_range.clone(),
            error: v.error.clone(),
        }
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.send(Command::Close);
    }
}

struct Worker {
    ctx: egui::Context,
    tx: mpsc::Sender<Command>,
    rx: mpsc::Receiver<Command>,
    view: Arc<Mutex<Snapshot>>,
}

struct Decoder(MediaPlayer);
impl Drop for Decoder {
    fn drop(&mut self) {
        let _ = self.0.Close();
    }
}

fn pixels(bitmap: &SoftwareBitmap) -> Result<ColorImage> {
    let (w, h) = (
        bitmap.PixelWidth()? as usize,
        bitmap.PixelHeight()? as usize,
    );
    ensure!(w > 0 && h > 0 && w <= 1920 && h <= 1080);
    let mut bytes = vec![0; w * h * 4];
    let buffer = Buffer::Create(bytes.len() as u32)?;
    bitmap.CopyToBuffer(&buffer)?;
    DataReader::FromBuffer(&buffer)?.ReadBytes(&mut bytes)?;
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    Ok(ColorImage::from_rgba_premultiplied([w, h], &bytes))
}

fn thumbnail(movie: &MediaComposition, at: i64, size: (i32, i32)) -> Result<ColorImage> {
    let stream = movie
        .GetThumbnailAsync(
            TimeSpan { Duration: at },
            size.0,
            size.1,
            VideoFramePrecision::NearestFrame,
        )?
        .join()?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    let image = decoder
        .GetSoftwareBitmapConvertedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Ignore)?
        .join()?;
    pixels(&image)
}

/// Sample the opening without starting playback, audio or a frame server.
pub fn poster(path: &Path, requested: bool) -> Result<(ColorImage, i64)> {
    let _apartment = Apartment::enter()?;
    let clip = Clip::local(path.to_owned())?;
    let guard = clip.guard()?;
    if !requested {
        clip.check_thumbnail_source(&guard)?;
    }
    let original = MediaClip::CreateFromFileAsync(&storage(path)?)?.join()?;
    let duration = original.OriginalDuration()?.Duration;
    ensure!(duration > 0);
    let video = original.GetVideoEncodingProperties()?;
    let (w, h) = fit(video.Width()?, video.Height()?, 512, 288)?;
    let movie = composition(&original, &Cut::all(duration))?;
    let size = (w as i32, h as i32);
    // A recorder may start on a black frame. Try one more frame in that case.
    let sample = || thumbnail(&movie, duration / 10, size);
    let image = match thumbnail(&movie, 0, size) {
        Ok(first)
            if first
                .pixels
                .iter()
                .all(|p| p.r().max(p.g()).max(p.b()) < 16) =>
        {
            sample().unwrap_or(first)
        }
        Ok(first) => first,
        Err(_) => sample()?,
    };
    Ok((image, duration))
}

pub const THUMBS: usize = 12;
impl Worker {
    fn run(&self, clip: Clip, cut: Option<Cut>, muted: bool) -> Result<()> {
        let _apartment = Apartment::enter()?;
        let _guard = clip.guard()?;
        let file = storage(&clip.path)?;
        let original = MediaClip::CreateFromFileAsync(&file)?.join()?;
        self.view.lock().unwrap().has_audio = original.EmbeddedAudioTracks()?.Size()? > 0;
        let full = Cut::all(original.OriginalDuration()?.Duration);
        let cut = cut.unwrap_or_else(|| full.clone());
        let duration = cut.duration();
        ensure!(duration > 0, "No playable frames found.");
        let video = original.GetVideoEncodingProperties()?;
        let (w, h) = fit(video.Width()?, video.Height()?, 960, 540)?;
        let movie = composition(&original, &cut)?;
        let source = if cut.spans == full.spans && !cut.has_mutes() {
            MediaSource::CreateFromStorageFile(&file)?
        } else {
            let stream = movie.GeneratePreviewMediaStreamSource(w as i32, h as i32)?;
            MediaSource::CreateFromMediaStreamSource(&stream)?
        };
        let gpu = VideoFrame::CreateAsDirect3D11SurfaceBacked(
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            w as i32,
            h as i32,
        )?;
        let cpu = VideoFrame::Create(BitmapPixelFormat::Bgra8, w as i32, h as i32)?;
        let surface = gpu.Direct3DSurface()?;
        let decoder = Decoder(MediaPlayer::new()?);
        let player = &decoder.0;
        player.CommandManager()?.SetIsEnabled(false)?;
        player.SetAutoPlay(false)?;
        player.SetIsMuted(muted || cut.silent)?;
        player.SetIsVideoFrameServerEnabled(true)?;
        let tx = self.tx.clone();
        player.VideoFrameAvailable(&TypedEventHandler::<MediaPlayer, IInspectable>::new(
            move |_, _| {
                let _ = tx.send(Command::Frame);
                Ok(())
            },
        ))?;
        let tx = self.tx.clone();
        player.MediaEnded(&TypedEventHandler::<MediaPlayer, IInspectable>::new(
            move |_, _| {
                let _ = tx.send(Command::End);
                Ok(())
            },
        ))?;
        let tx = self.tx.clone();
        player.MediaFailed(
            &TypedEventHandler::<MediaPlayer, MediaPlayerFailedEventArgs>::new(move |_, _| {
                let _ = tx.send(Command::Failed);
                Ok(())
            }),
        )?;
        let session = player.PlaybackSession()?;
        player.SetSource(&source)?;
        let mut playing = false;
        let mut ready = false;
        let mut ended = false;
        let mut strip = false;
        let mut range = 0..duration;
        let mut index = 0;
        let mut frames = false;
        let began = Instant::now();
        let mut last = began;
        loop {
            let sampling = ready && strip && !playing && index < THUMBS;
            let wait = if sampling {
                Duration::ZERO
            } else if frames || !ready || playing {
                Duration::from_millis(32)
            } else {
                Duration::from_secs(60)
            };
            let mut seek = None;
            let mut changed = false;
            for cmd in self
                .rx
                .recv_timeout(wait)
                .into_iter()
                .chain(self.rx.try_iter())
            {
                match cmd {
                    Command::Close => return Ok(()),
                    Command::Failed => anyhow::bail!("Check the file and installed video codecs."),
                    Command::Play(play) => {
                        if play == playing {
                            continue;
                        }
                        if play {
                            if ended {
                                seek = Some(0);
                            }
                            player.Play()?;
                        } else {
                            player.Pause()?;
                        }
                        playing = play;
                        changed = true;
                    }
                    Command::Seek(t) => seek = Some(t.clamp(0, duration.saturating_sub(1))),
                    Command::Mute(mute) => player.SetIsMuted(mute || cut.silent)?,
                    Command::Filmstrip => strip = true,
                    Command::Visible(next) => {
                        if next.start >= 0
                            && next.end <= duration
                            && !next.is_empty()
                            && range != next
                        {
                            range = next;
                            index = 0;
                            strip = true;
                            let mut view = self.view.lock().unwrap();
                            view.thumbs.clear();
                            view.thumb_range = Some(range.clone());
                        }
                    }
                    Command::Frame => frames = true,
                    Command::End => {
                        playing = false;
                        ended = true;
                        changed = true;
                    }
                }
            }
            if let Some(position) = seek {
                session.SetPosition(TimeSpan { Duration: position })?;
                ended = false;
                changed = true;
            }
            if frames && (!ready || !playing || last.elapsed() >= Duration::from_millis(30)) {
                player.CopyFrameToVideoSurface(&surface)?;
                gpu.CopyToAsync(&cpu)?.join()?;
                let image = pixels(&cpu.SoftwareBitmap()?)?;
                self.view.lock().unwrap().frame = Some(image);
                last = Instant::now();
                ready = true;
                frames = false;
                changed = true;
            }
            ensure!(
                ready || began.elapsed() < Duration::from_secs(12),
                "No frames decoded."
            );
            if sampling && !changed {
                let t = range.start
                    + (2 * index as i64 + 1) * (range.end - range.start) / (2 * THUMBS as i64);
                match thumbnail(&movie, t, (144, 80)) {
                    Ok(image) => {
                        self.view.lock().unwrap().thumbs.push(image);
                        index += 1;
                        changed = true;
                    }
                    Err(_) => index = THUMBS,
                }
            }
            if changed || playing {
                let position = if ended {
                    duration
                } else {
                    seek.unwrap_or(session.Position()?.Duration)
                };
                let mut view = self.view.lock().unwrap();
                view.position = position.clamp(0, duration);
                view.playing = playing;
                if ready {
                    view.duration = duration;
                }
                drop(view);
                self.ctx.request_repaint();
            }
        }
    }
}
