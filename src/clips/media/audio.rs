use super::*;
use windows::{Media::Editing::BackgroundAudioTrack, Win32::Media::MediaFoundation::*};

// AAC and Media Foundation can round the audio transition to a packet.
// Guard the muted side at both boundaries, without changing video time.
const GUARD: i64 = 60 * SECOND / 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioPart {
    pub source: Span,
    pub muted: bool,
}

impl Cut {
    pub fn separate(&mut self) {
        self.audio.get_or_insert_with(|| {
            self.spans
                .iter()
                .cloned()
                .map(|source| AudioPart {
                    source,
                    muted: false,
                })
                .collect()
        });
    }

    pub fn has_mutes(&self) -> bool {
        self.audio
            .as_ref()
            .is_some_and(|track| track.iter().any(|part| part.muted))
            || self.trims.keys().any(|(track, _)| *track == Track::Audio)
    }

    pub fn silent_output(&self) -> bool {
        self.silent
            || self
                .audio
                .as_ref()
                .is_some_and(|track| track.iter().all(|part| part.muted))
    }

    pub fn audio_at(&self, time: i64) -> Option<(usize, Span)> {
        let mut start = 0;
        let track = self.audio.as_ref()?;
        for (i, p) in track.iter().enumerate() {
            let end = start + p.source.end - p.source.start;
            if time < end || i + 1 == track.len() {
                return Some((i, start..end));
            }
            start = end;
        }
        None
    }

    pub fn split_audio(&mut self, time: i64) -> Option<usize> {
        let (index, range) = self.audio_at(time)?;
        if self.audio.as_ref()?.len() >= 128 {
            return None;
        }
        let edge = self.split_trim(Track::Audio, index, time - range.start)?;
        let track = self.audio.as_mut()?;
        let part = &mut track[index];
        let right = AudioPart {
            source: edge..part.source.end,
            muted: part.muted,
        };
        part.source.end = edge;
        track.insert(index + 1, right);
        Some(index + 1)
    }

    // Audio edits never move video. A video deletion closes the exact same
    // interval on both tracks and keeps each remaining piece's mute state.
    pub(super) fn remaining_audio(&self, remove: Span) -> Option<Vec<AudioPart>> {
        let mut remaining = Vec::new();
        for part in self.audio.as_ref()? {
            let s = &part.source;
            for source in [
                s.start..s.end.min(remove.start),
                s.start.max(remove.end)..s.end,
            ] {
                if !source.is_empty() {
                    remaining.push(AudioPart {
                        source,
                        muted: part.muted,
                    });
                }
            }
        }
        Some(remaining)
    }

    pub(super) fn joined_audio(&self, spans: &[Span]) -> Option<Vec<AudioPart>> {
        if !self.has_mutes() {
            return None;
        }
        let mut track: Vec<AudioPart> = Vec::new();
        let mut append = |source: Span, muted: bool| {
            if source.is_empty() {
                return;
            }
            if let Some(last) = track.last_mut()
                && last.source.end == source.start
                && last.muted == muted
            {
                last.source.end = source.end;
            } else {
                track.push(AudioPart { source, muted });
            }
        };
        // Audio-only trims leave silence at the original time. Intersect
        // with kept video first so both tracks close video gaps identically.
        for movie in spans {
            for p in self.audio.as_ref()? {
                let a = movie.start.max(p.source.start);
                let b = movie.end.min(p.source.end);
                if a >= b {
                    continue;
                }
                let keep = self.kept(Track::Audio, &p.source);
                let left = keep.start.clamp(a, b);
                let right = keep.end.clamp(a, b);
                append(a..left, true);
                append(left..right, p.muted);
                append(right..b, true);
            }
        }
        track.iter().any(|p| p.muted).then_some(track)
    }

    // The movie's own audio is already off. Schedule only the audible
    // intervals of its embedded stream, at their positions on the edited
    // timeline. This leaves video frames and presentation times untouched.
    pub(super) fn mix_audio(&self, original: &MediaClip, movie: &MediaComposition) -> Result<()> {
        let track = self.audio.as_ref().context("Missing audio track.")?;
        let embedded = original.EmbeddedAudioTracks()?.GetAt(0)?;
        let source = BackgroundAudioTrack::CreateFromEmbeddedAudioTrack(&embedded)?;
        let duration = source.OriginalDuration()?.Duration;
        let tracks = movie.BackgroundAudioTracks()?;
        let mut offset = 0;
        for (i, piece) in track.iter().enumerate() {
            let s = &piece.source;
            ensure!(s.start >= 0 && s.start < s.end, "Invalid audio segment.");
            let lead = if i > 0 && track[i - 1].muted {
                GUARD
            } else {
                0
            };
            let tail = if track.get(i + 1).is_some_and(|p| p.muted) {
                GUARD
            } else {
                0
            };
            let start = s.start + lead;
            let end = (s.end - tail).min(duration);
            if !piece.muted && start < end {
                let part = source.Clone()?;
                part.SetTrimTimeFromStart(TimeSpan { Duration: start })?;
                part.SetTrimTimeFromEnd(TimeSpan {
                    Duration: duration - end,
                })?;
                part.SetDelay(TimeSpan {
                    Duration: offset + lead,
                })?;
                tracks.Append(&part)?;
            }
            offset += s.end - s.start;
        }
        ensure!(
            offset == self.duration(),
            "The sound and picture have different lengths."
        );
        Ok(())
    }
}

/// A bounded set of peaks in source time. Raw samples are never retained.
pub struct Waveform {
    step: i64,
    peaks: Vec<u16>,
    max: u16,
}

impl Waveform {
    fn new(duration: i64) -> Self {
        let step = (SECOND / 1000).max(duration / 500_000 + 1);
        Self {
            step,
            peaks: vec![0; (duration / step + 1) as usize],
            max: 1,
        }
    }

    pub fn peak(&self, span: Span) -> f32 {
        let left = (span.start.max(0) / self.step) as usize;
        let right = ((span.end - 1).max(0) / self.step) as usize;
        let level = self
            .peaks
            .get(left..=right.min(self.peaks.len() - 1))
            .and_then(|p| p.iter().max())
            .copied()
            .unwrap_or(0);
        (level as f32 / self.max.max(256) as f32).sqrt()
    }

    fn add(&mut self, time: i64, bytes: &[u8], rate: u32, channels: usize) {
        let stride = 2 * channels;
        for (index, frame) in bytes.chunks_exact(stride).enumerate() {
            let t = time.saturating_add(index as i64 * SECOND / i64::from(rate));
            if t < 0 {
                continue;
            }
            let bin = (t / self.step) as usize;
            let Some(peak) = self.peaks.get_mut(bin) else {
                break;
            };
            for pair in frame.as_chunks::<2>().0 {
                let a = i16::from_le_bytes(*pair).unsigned_abs();
                *peak = (*peak).max(a);
                self.max = self.max.max(a);
            }
        }
    }
}

struct Foundation;
impl Drop for Foundation {
    fn drop(&mut self) {
        // SAFETY: this guard is created only after a successful MFStartup.
        unsafe {
            let _ = MFShutdown();
        }
    }
}

/// Decode the first audio stream on a worker only when the user separates it.
pub fn waveform(clip: &Clip, duration: i64, active: impl Fn() -> bool) -> Result<Waveform> {
    let _apartment = Apartment::enter()?;
    let _guard = clip.guard()?;
    let path = HSTRING::from(
        clip.path
            .to_str()
            .context("Unsupported video path.")?
            .replace('/', "\\"),
    );
    // SAFETY: all COM objects and buffers are local to this MTA thread.
    // The source is pinned and the reader is synchronous. The slice is
    // bounded by the current buffer length, and never outlives the lock.
    unsafe {
        MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
        let _mf = Foundation;
        let reader = MFCreateSourceReaderFromURL(&path, None)?;
        let id = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        reader.SetStreamSelection(id, true)?;
        let format = MFCreateMediaType()?;
        format.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        format.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
        format.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        reader.SetCurrentMediaType(id, None, &format)?;
        let current = reader.GetCurrentMediaType(id)?;
        let rate = current.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?;
        let channels = current.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)? as usize;
        ensure!(
            rate > 0
                && (1..=64).contains(&channels)
                && current.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE)? == 16
        );
        let mut wave = Waveform::new(duration);
        loop {
            ensure!(active(), "Waveform canceled.");
            let (mut flags, mut time, mut sample) = (0, 0, None);
            reader.ReadSample(
                id,
                0,
                None,
                Some(&mut flags),
                Some(&mut time),
                Some(&mut sample),
            )?;
            ensure!(
                flags
                    & (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0)
                        as u32
                    == 0
            );
            if let Some(sample) = sample {
                let buffer = sample.ConvertToContiguousBuffer()?;
                let mut data = std::ptr::null_mut();
                let mut len = 0;
                buffer.Lock(&mut data, None, Some(&mut len))?;
                if !data.is_null() && len > 0 {
                    wave.add(
                        time,
                        std::slice::from_raw_parts(data, len as usize),
                        rate,
                        channels,
                    );
                }
                buffer.Unlock()?;
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
        }
        Ok(wave)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn muted_sections_follow_source_time_across_video_deletions() {
        let mut cut = Cut::all(8 * SECOND);
        cut.separate();
        assert_eq!(cut.split_audio(SECOND), Some(1));
        assert_eq!(cut.split_audio(6 * SECOND), Some(2));
        assert_eq!(cut.joined(), Cut::all(8 * SECOND));
        cut.audio.as_mut().unwrap()[1].muted = true;
        cut.split_audio(2 * SECOND).unwrap();
        assert_eq!(cut.joined().audio.unwrap().len(), 3);
        cut.split(3 * SECOND).unwrap();
        cut.split(5 * SECOND).unwrap();
        let kept = cut.delete(1).unwrap().joined();
        let parts = kept.audio.as_ref().unwrap();
        assert_eq!(parts.len(), 4);
        assert_eq!(parts[1].source, SECOND..3 * SECOND - MARGIN);
        assert_eq!(parts[2].source, 5 * SECOND + MARGIN..6 * SECOND);
        assert!(parts[1].muted && parts[2].muted);
        assert!(!parts[0].muted && !parts[3].muted);
        let (index, span) = kept.audio_at(kept.duration()).unwrap();
        assert_eq!(index, 3);
        assert_eq!(span, kept.duration() - 2 * SECOND..kept.duration());
    }

    #[test]
    fn waveform_uses_sample_timestamps_and_both_stereo_channels() {
        let mut wave = Waveform::new(SECOND);
        let start = SECOND / 2;
        let samples = [0_i16, i16::MIN, 8192, 0];
        let bytes: Vec<_> = samples.into_iter().flat_map(i16::to_le_bytes).collect();
        wave.add(start, &bytes, 1000, 2);
        assert_eq!(wave.peak(0..start), 0.);
        assert_eq!(wave.peak(start..start + wave.step), 1.);
        assert_eq!(wave.peak(start + wave.step..SECOND), 0.5);
        assert_eq!(wave.peak(2 * SECOND..3 * SECOND), 0.);
    }
}
