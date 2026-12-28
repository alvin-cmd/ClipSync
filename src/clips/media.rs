//! Windows decodes local thumbnails and explicitly opened clips. Cuts use
//! 100-ns source ticks. The preview and MP4 export share the same edit list.
use super::{Clip, files};
use anyhow::{Context, Result, ensure};
use std::ops::Range;
use std::path::Path;
use windows::{
    Foundation::TimeSpan,
    Media::{
        Editing::{MediaClip, MediaComposition, MediaTrimmingPreference},
        MediaProperties::{MediaEncodingProfile, VideoEncodingQuality},
        Transcoding::TranscodeFailureReason,
    },
    Storage::StorageFile,
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::HSTRING,
};

mod audio;
pub use audio::{AudioPart, Waveform, waveform};
mod trim;
pub use trim::{Edge, Track};
mod player;
pub use player::{Command, Player, THUMBS, poster};
#[cfg(test)]
mod live;

pub const SECOND: i64 = 10_000_000;
pub const MIN: i64 = SECOND / 10;
// Some Media Foundation codecs return a couple of adjacent frames at a
// "precise" splice. Trim into the retained side too, in preview AND export.
pub const MARGIN: i64 = 150 * SECOND / 1000;
pub type Span = Range<i64>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cut {
    pub spans: Vec<Span>,
    pub silent: bool,
    pub audio: Option<Vec<AudioPart>>,
    // Keep every segment's original bounds. Only trimmed ones need an entry.
    trims: std::collections::BTreeMap<(Track, i64), Span>,
}

impl Cut {
    pub fn all(duration: i64) -> Self {
        Self {
            spans: std::iter::once(0..duration).collect(),
            ..Default::default()
        }
    }

    pub fn duration(&self) -> i64 {
        self.spans.iter().map(|s| s.end - s.start).sum()
    }

    // The filmstrip uses continuous output time. Individual pieces always
    // retain their original source times, including after several deletions.
    pub fn piece_at(&self, time: i64) -> usize {
        let mut end = 0;
        for (i, s) in self.spans.iter().enumerate() {
            end += s.end - s.start;
            if time < end {
                return i;
            }
        }
        self.spans.len().saturating_sub(1)
    }

    pub fn start(&self, index: usize) -> i64 {
        self.spans.iter().take(index).map(|s| s.end - s.start).sum()
    }

    /// Splitting is lossless. The returned index identifies the new right piece.
    pub fn split(&mut self, time: i64) -> Option<usize> {
        if self.spans.len() >= 64 {
            return None;
        }
        let index = self.piece_at(time);
        let offset = time - self.start(index);
        let edge = self.split_trim(Track::Video, index, offset)?;
        let part = &mut self.spans[index];
        let right = edge..part.end;
        part.end = edge;
        self.spans.insert(index + 1, right);
        Some(index + 1)
    }

    /// Expand a deletion into neighboring *source*
    /// frames once, even if a prior deletion already removed those frames.
    pub fn delete(&self, index: usize) -> Option<Self> {
        let removed = self.spans.get(index)?;
        let start = (removed.start - MARGIN).max(0);
        let end = removed.end.saturating_add(MARGIN);
        let spans = self
            .spans
            .iter()
            .enumerate()
            .filter_map(|(i, part)| {
                let kept = if i < index {
                    part.start..part.end.min(start)
                } else if i > index {
                    part.start.max(end)..part.end
                } else {
                    return None;
                };
                (!kept.is_empty()).then_some(kept)
            })
            .collect();
        let mut cut = Self {
            spans,
            silent: self.silent,
            audio: self.remaining_audio(start..end),
            ..Default::default()
        };
        cut.inherit_trims(self);
        (cut.output_duration() >= MIN).then_some(cut)
    }

    /// Ignore untouched split markers for playback and export. Extra decoder
    /// boundaries can introduce glitches even when the intervals touch.
    pub fn joined(&self) -> Self {
        let mut spans: Vec<Span> = Vec::new();
        for source in &self.spans {
            let part = self.rendered(Track::Video, source);
            if part.is_empty() {
                continue;
            }
            if let Some(last) = spans.last_mut()
                && last.end == part.start
            {
                last.end = part.end;
            } else {
                spans.push(part);
            }
        }
        Self {
            audio: self.joined_audio(&spans),
            spans,
            silent: self.silent,
            ..Default::default()
        }
    }
}

struct Apartment;
impl Apartment {
    fn enter() -> Result<Self> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

fn storage(path: &Path) -> Result<StorageFile> {
    // Rust accepts either separator on Windows, StorageFile requires '\'.
    let path = path
        .to_str()
        .context("Unsupported video path.")?
        .replace('/', "\\");
    Ok(StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?)
}

fn composition(original: &MediaClip, cut: &Cut) -> Result<MediaComposition> {
    let duration = original.OriginalDuration()?.Duration;
    let movie = MediaComposition::new()?;
    let clips = movie.Clips()?;
    let mut previous = 0;
    for s in &cut.spans {
        ensure!(
            s.start >= previous && s.start < s.end && s.end <= duration,
            "Invalid cut."
        );
        let part = original.Clone()?;
        part.SetTrimTimeFromStart(TimeSpan { Duration: s.start })?;
        part.SetTrimTimeFromEnd(TimeSpan {
            Duration: duration - s.end,
        })?;
        if cut.silent || cut.has_mutes() {
            part.SetVolume(0.)?;
        }
        clips.Append(&part)?;
        previous = s.end;
    }
    if cut.has_mutes() && !cut.silent {
        cut.mix_audio(original, &movie)?;
    }
    ensure!(
        previous > 0 && movie.Duration()?.Duration == cut.duration(),
        "Check your selection."
    );
    Ok(movie)
}

fn fit(w: u32, h: u32, width: u32, height: u32) -> Result<(u32, u32)> {
    ensure!(w > 0 && h > 0, "No video track found.");
    let scale = (width as f64 / w as f64)
        .min(height as f64 / h as f64)
        .min(1.);
    let even = |n| ((n as f64 * scale / 2.).round() as u32 * 2).max(2);
    Ok((even(w), even(h)))
}

pub fn export(clip: &Clip, cut: &Cut, folder: &Path) -> Result<Clip> {
    let _apartment = Apartment::enter()?;
    let _source = clip.guard()?;
    let _target = files::pin_folder(folder)?;
    let temp = tempfile::Builder::new()
        .prefix(".render-")
        .tempdir_in(folder)?;
    let path = temp.path().join("render.mp4");
    std::fs::File::create_new(&path)?;
    {
        let _dir = files::pin_folder(temp.path())?;
        let original = MediaClip::CreateFromFileAsync(&storage(&clip.path)?)?.join()?;
        let movie = composition(&original, cut)?;
        let profile = MediaEncodingProfile::CreateMp4(VideoEncodingQuality::HD1080p)?;
        let source = original.GetVideoEncodingProperties()?;
        let (w, h) = fit(source.Width()?, source.Height()?, 1920, 1080)?;
        let video = profile.Video()?;
        video.SetWidth(w)?;
        video.SetHeight(h)?;
        let rate = source.FrameRate()?;
        let (num, den) = (rate.Numerator()?, rate.Denominator()?);
        if den != 0 && num != 0 && num <= den.saturating_mul(60) {
            video.FrameRate()?.SetNumerator(num)?;
            video.FrameRate()?.SetDenominator(den)?;
        }
        video.SetBitrate((w * h * 7).clamp(1_000_000, 15_000_000))?;
        let silent = cut.silent_output() || original.EmbeddedAudioTracks()?.Size()? == 0;
        if silent {
            profile.SetAudio(None)?;
        }
        let dest = storage(&path)?;
        let result = movie
            .RenderToFileWithProfileAsync(&dest, MediaTrimmingPreference::Precise, &profile)?
            .join()?;
        ensure!(
            result == TranscodeFailureReason::None,
            "Windows couldn’t encode this selection."
        );
        // Do not hand off an incomplete file or unexpected audio track.
        let check = MediaClip::CreateFromFileAsync(&dest)?.join()?;
        ensure!(
            (check.OriginalDuration()?.Duration - cut.duration()).abs() <= SECOND / 5,
            "The rendered duration didn’t match the cut. Try a wider selection."
        );
        ensure!(
            !silent || check.EmbeddedAudioTracks()?.Size()? == 0,
            "Windows couldn’t remove the audio."
        );
        ensure!(
            silent || !cut.has_mutes() || check.EmbeddedAudioTracks()?.Size()? == 1,
            "Windows couldn't render the edited audio."
        );
    }
    let stem: String = clip
        .path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .take(64)
        .collect();
    let _dir = files::pin_folder(temp.path())?;
    // Same-volume, no-replace rename. Incomplete renders never appear in the library.
    let mut pending = tempfile::TempPath::try_from_path(path)?;
    let mut n = 1;
    let saved = loop {
        let name = if n == 1 {
            format!("{stem} - edit.mp4")
        } else {
            format!("{stem} - edit {n}.mp4")
        };
        let saved = folder.join(name);
        match pending.persist_noclobber(&saved) {
            Ok(()) => break saved,
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists && n < 10000 => {
                pending = e.path;
                n += 1;
            }
            Err(e) => return Err(e.error).context("Couldn’t save the edited copy."),
        }
    };
    drop(_dir);
    temp.close()?;
    Clip::local(saved)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn splits_are_lossless_and_deleting_a_piece_removes_both_edges() {
        let mut clip = Cut::all(4 * SECOND);
        assert!(clip.split(0).is_none());
        assert_eq!(clip.split(3 * SECOND), Some(1));
        assert_eq!(clip.split(SECOND), Some(1));
        assert_eq!(clip.piece_at(3 * SECOND), 2);
        assert_eq!(clip.start(2), 3 * SECOND);
        assert!(clip.split(SECOND).is_none());
        assert!(clip.split(SECOND + MIN - 1).is_none());
        assert_eq!(clip.joined(), Cut::all(4 * SECOND));
        let cut = clip.delete(1).unwrap();
        assert_eq!(
            cut.spans,
            [0..SECOND - MARGIN, 3 * SECOND + MARGIN..4 * SECOND]
        );
        assert_eq!(
            clip.delete(0).unwrap().joined().spans[0],
            SECOND + MARGIN..4 * SECOND
        );
        assert_eq!(
            clip.delete(2).unwrap().joined().spans[0],
            0..3 * SECOND - MARGIN
        );
        assert!(clip.delete(3).is_none());
        assert!(Cut::all(SECOND).delete(0).is_none());
    }
    #[test]
    fn multi_cut_never_restores_removed_time_or_trims_a_join_twice() {
        let mut clip = Cut::all(10 * SECOND);
        for i in [2, 4, 6] {
            clip.split(i * SECOND).unwrap();
        }
        let mut cut = clip.delete(1).unwrap();
        assert_eq!(cut.piece_at(2 * SECOND), 1);
        assert_eq!(cut.start(2), 4 * SECOND - 2 * MARGIN);
        assert_eq!(
            cut.delete(1).unwrap().spans,
            [0..2 * SECOND - MARGIN, 6 * SECOND + MARGIN..10 * SECOND]
        );
        cut.split(3 * SECOND - 2 * MARGIN).unwrap();
        assert_eq!(cut.spans[2], 5 * SECOND..6 * SECOND);
        assert_eq!(
            cut.delete(2).unwrap().joined().spans,
            [
                0..2 * SECOND - MARGIN,
                4 * SECOND + MARGIN..5 * SECOND - MARGIN,
                6 * SECOND + MARGIN..10 * SECOND
            ]
        );
    }
}
