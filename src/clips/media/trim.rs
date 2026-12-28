use super::{Cut, MARGIN, MIN, Span};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Track {
    #[default]
    Video,
    Audio,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Edge {
    Left,
    Right,
}

impl Edge {
    pub fn time(self, range: &Span) -> i64 {
        match self {
            Self::Left => range.start,
            Self::Right => range.end,
        }
    }

    pub fn moved(self, track: Track, range: &Span, limit: &Span, time: i64) -> Span {
        let opposite_trim = match self {
            Self::Left => range.end != limit.end,
            Self::Right => range.start != limit.start,
        };
        let guard = if track == Track::Video {
            MARGIN * (1 + i64::from(opposite_trim))
        } else {
            0
        };
        let min = (MIN + guard).min(range.end - range.start);
        match self {
            Self::Left => time.clamp(limit.start, range.end - min)..range.end,
            Self::Right => range.start..time.clamp(range.start + min, limit.end),
        }
    }
}

impl Cut {
    fn source(&self, track: Track, index: usize) -> Option<&Span> {
        match track {
            Track::Video => self.spans.get(index),
            Track::Audio => Some(&self.audio.as_ref()?.get(index)?.source),
        }
    }

    pub fn kept(&self, track: Track, source: &Span) -> Span {
        self.trims
            .get(&(track, source.start))
            .unwrap_or(source)
            .clone()
    }

    pub fn has_trims(&self) -> bool {
        !self.trims.is_empty()
    }

    // Apply the same decoder safety margin as Delete, exactly once per
    // newly trimmed edge. The draggable markers keep their precise times.
    pub(super) fn rendered(&self, track: Track, source: &Span) -> Span {
        let mut kept = self.kept(track, source);
        if track == Track::Video {
            if kept.start > source.start {
                kept.start = (kept.start + MARGIN).min(kept.end);
            }
            if kept.end < source.end {
                kept.end = (kept.end - MARGIN).max(kept.start);
            }
        }
        kept
    }

    fn set_kept(&mut self, track: Track, source: &Span, kept: Span) {
        let key = (track, source.start);
        if &kept == source {
            self.trims.remove(&key);
        } else {
            self.trims.insert(key, kept);
        }
    }

    // The full slot stays on the ruler so the same handle can be dragged
    // back out. Its visible part can never cross an existing split.
    pub fn ranges(&self, track: Track, index: usize) -> Option<(Span, Span)> {
        let source = self.source(track, index)?;
        let start = match track {
            Track::Video => self.start(index),
            Track::Audio => self.audio.as_ref()?[..index]
                .iter()
                .map(|p| p.source.end - p.source.start)
                .sum(),
        };
        let shift = |s: &Span| (s.start - source.start + start)..(s.end - source.start + start);
        Some((shift(source), shift(&self.kept(track, source))))
    }

    pub fn trim(&mut self, track: Track, index: usize, edge: Edge, time: i64) -> Option<i64> {
        let (slot, visible) = self.ranges(track, index)?;
        let next = edge.moved(track, &visible, &slot, time);
        if next == visible {
            return None;
        }
        let source = self.source(track, index)?.clone();
        let delta = source.start - slot.start;
        self.set_kept(track, &source, next.start + delta..next.end + delta);
        Some(edge.time(&next))
    }

    pub(super) fn split_trim(&mut self, track: Track, index: usize, offset: i64) -> Option<i64> {
        let source = self.source(track, index)?.clone();
        let kept = self.kept(track, &source);
        let edge = source.start + offset;
        let output = self.rendered(track, &source);
        if edge - output.start < MIN || output.end - edge < MIN {
            return None;
        }
        self.set_kept(track, &(source.start..edge), kept.start..edge);
        self.set_kept(track, &(edge..source.end), edge..kept.end);
        Some(edge)
    }

    // A deletion can slice a trimmed segment in two or remove its start.
    // Carry only the intersection forward, never resurrect hidden material.
    pub(super) fn inherit_trims(&mut self, previous: &Self) {
        if previous.trims.is_empty() {
            return;
        }
        for track in [Track::Video, Track::Audio] {
            let mut old = 0;
            let mut i = 0;
            while let Some(source) = self.source(track, i).cloned() {
                while previous
                    .source(track, old)
                    .is_some_and(|s| s.end <= source.start)
                {
                    old += 1;
                }
                let parent = previous
                    .source(track, old)
                    .expect("deletion only shortens source ranges");
                let keep = previous.kept(track, parent);
                let bound = |t: i64| t.clamp(source.start, source.end);
                self.set_kept(track, &source, bound(keep.start)..bound(keep.end));
                i += 1;
            }
        }
    }

    // Trimmed video is shown as empty space in the editor. Playback and
    // export close these spaces, including the same time in the soundtrack.
    pub fn video_ranges(&self, playback: bool) -> impl Iterator<Item = Span> + '_ {
        let mut start = 0;
        self.spans.iter().map(move |s| {
            let kept = if playback {
                self.rendered(Track::Video, s)
            } else {
                self.kept(Track::Video, s)
            };
            let shift = start - s.start;
            start += s.end - s.start;
            kept.start + shift..kept.end + shift
        })
    }

    pub fn output_time(&self, time: i64) -> i64 {
        self.video_ranges(true)
            .map(|s| (time.min(s.end) - s.start).max(0))
            .sum()
    }

    pub fn output_duration(&self) -> i64 {
        self.output_time(self.duration())
    }

    pub fn timeline_time(&self, mut time: i64) -> i64 {
        let mut last = 0;
        for s in self.video_ranges(true).filter(|s| !s.is_empty()) {
            let length = s.end - s.start;
            if time < length {
                return s.start + time.max(0);
            }
            time -= length;
            last = s.end;
        }
        last
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clips::media::{MARGIN, SECOND};

    #[test]
    fn trims_use_the_original_segment_bounds_and_preserve_playback_time() {
        let mut cut = Cut::all(7 * SECOND);
        assert!(cut.trim(Track::Video, 0, Edge::Left, -SECOND).is_none());
        assert!(cut.trim(Track::Video, 0, Edge::Right, 9 * SECOND).is_none());
        cut.trim(Track::Video, 0, Edge::Left, SECOND).unwrap();
        cut.trim(Track::Video, 0, Edge::Right, 6 * SECOND).unwrap();
        assert_eq!(cut.timeline_time(0), SECOND + MARGIN);
        assert_eq!(cut.output_duration(), 5 * SECOND - 2 * MARGIN);
        assert_eq!(cut.output_time(SECOND), 0);
        assert_eq!(cut.timeline_time(5 * SECOND), 6 * SECOND - MARGIN);
        assert!(cut.split(SECOND / 2).is_none());
        assert!(cut.split(6 * SECOND).is_none());
        cut.split(4 * SECOND).unwrap();
        assert_eq!(cut.ranges(Track::Video, 0).unwrap().1, SECOND..4 * SECOND);
        assert_eq!(
            cut.ranges(Track::Video, 1).unwrap().1,
            4 * SECOND..6 * SECOND
        );
        assert!(cut.trim(Track::Video, 0, Edge::Right, 5 * SECOND).is_none());
        cut.trim(Track::Video, 0, Edge::Right, 3 * SECOND).unwrap();
        assert_eq!(cut.timeline_time(2 * SECOND - 2 * MARGIN), 4 * SECOND);
        assert_eq!(cut.output_duration(), 4 * SECOND - 3 * MARGIN);
        for tick in 0..=35 {
            assert_eq!(cut.output_time(cut.timeline_time(tick * MIN)), tick * MIN);
        }
        cut.trim(Track::Video, 0, Edge::Right, 8 * SECOND).unwrap();
        cut.trim(Track::Video, 0, Edge::Left, -SECOND).unwrap();
        cut.trim(Track::Video, 1, Edge::Right, 9 * SECOND).unwrap();
        assert_eq!(cut.joined(), Cut::all(7 * SECOND));
    }

    #[test]
    fn independent_audio_trims_keep_silence_and_prior_mutes_through_video_edits() {
        let mut cut = Cut::all(8 * SECOND);
        cut.separate();
        cut.trim(Track::Audio, 0, Edge::Left, SECOND).unwrap();
        cut.trim(Track::Audio, 0, Edge::Right, 7 * SECOND).unwrap();
        assert!(cut.split_audio(SECOND / 2).is_none());
        cut.split_audio(2 * SECOND).unwrap();
        cut.audio.as_mut().unwrap()[0].muted = true;
        cut.split(3 * SECOND).unwrap();
        cut.split(5 * SECOND).unwrap();
        cut.trim(Track::Video, 0, Edge::Left, SECOND / 2).unwrap();
        let deleted = cut.delete(1).unwrap();
        let joined = deleted.joined();
        let parts = joined.audio.as_ref().unwrap();
        assert_eq!(parts.len(), 4);
        assert!(parts[0].muted && parts[3].muted);
        assert_eq!(parts[0].source, SECOND / 2 + MARGIN..2 * SECOND);
        assert_eq!(parts[1].source, 2 * SECOND..3 * SECOND - MARGIN);
        assert_eq!(parts[2].source, 5 * SECOND + MARGIN..7 * SECOND);
        assert_eq!(parts[3].source, 7 * SECOND..8 * SECOND);
        assert_eq!(joined.duration(), deleted.output_duration());
        assert_eq!(joined.joined(), joined);
    }
}
