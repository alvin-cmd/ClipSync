use super::*;
mod paint;
mod scale;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Track {
    #[default]
    Video,
    Audio,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Tool {
    #[default]
    Pointer,
    Scissors(Option<i64>),
}

#[derive(Clone, Copy)]
enum Action {
    Split(i64),
    Delete,
    Separate,
    MutePiece,
    Audio,
    Undo,
    Redo,
}

#[derive(Clone)]
struct Version {
    cut: Cut,
    selection: Option<usize>,
    position: i64,
    track: Track,
}

#[derive(Default)]
pub(super) struct Editor {
    tool: Tool,
    selected: Option<usize>,
    track: Track,
    zoom: scale::Scale,
    undo: Vec<Version>,
    redo: Vec<Version>,
    context_time: i64,
    pub dragging: bool,
}

pub(super) fn at(bar: Rect, x: f32, duration: i64) -> i64 {
    (((x - bar.left()) / bar.width()).clamp(0., 1.) as f64 * duration as f64).round() as i64
}

pub(super) fn x(bar: Rect, t: i64, duration: i64) -> f32 {
    bar.left() + bar.width() * (t as f64 / duration.max(1) as f64).clamp(0., 1.) as f32
}

impl Editor {
    #[cfg(test)]
    pub fn magnification(&self) -> f64 {
        self.zoom.factor
    }

    pub fn reset_samples(&mut self) {
        self.zoom.samples = None;
        self.zoom.requested = None;
    }

    fn activate(&mut self, track: Track) {
        if self.track != track {
            self.track = track;
            self.selected = None;
            if self.tool != Tool::Pointer {
                self.tool = Tool::Scissors(None);
            }
        }
    }

    fn selected_audio(&self, cut: &Cut) -> Option<bool> {
        if self.track != Track::Audio {
            return None;
        }
        Some(cut.audio.as_ref()?.get(self.selected?)?.muted)
    }

    fn split(&self, cut: &mut Cut, time: i64) -> Option<usize> {
        match self.track {
            Track::Audio => cut.split_audio(time),
            Track::Video => cut.split(time),
        }
    }

    fn piece(&self, cut: &Cut, t: i64) -> Option<(usize, Span)> {
        if self.track == Track::Audio {
            return cut.audio_at(t);
        }
        let i = cut.piece_at(t);
        Some((i, cut.start(i)..cut.start(i + 1)))
    }

    pub fn cancel_tool(&mut self) -> bool {
        std::mem::take(&mut self.tool) != Tool::Pointer
    }

    fn can_delete(&self, cut: &Cut) -> bool {
        if self.track == Track::Audio {
            return false;
        }
        self.selected.and_then(|i| cut.delete(i)).is_some()
    }

    fn range(&self, cut: &Cut) -> Option<Span> {
        let i = self.selected?;
        if self.track == Track::Audio {
            let parts = cut.audio.as_ref()?;
            let part = &parts.get(i)?.source;
            let start: i64 = parts[..i]
                .iter()
                .map(|p| p.source.end - p.source.start)
                .sum();
            return Some(start..start + part.end - part.start);
        }
        cut.spans.get(i)?;
        Some(cut.start(i)..cut.start(i + 1))
    }

    fn apply(&mut self, action: Action, cut: &mut Cut, position: i64) -> Option<i64> {
        let old = Version {
            cut: cut.clone(),
            position,
            selection: self.selected,
            track: self.track,
        };
        let next = match action {
            Action::Undo | Action::Redo => {
                let (from, to) = if matches!(action, Action::Undo) {
                    (&mut self.undo, &mut self.redo)
                } else {
                    (&mut self.redo, &mut self.undo)
                };
                let version = from.pop()?;
                to.push(old);
                *cut = version.cut;
                self.selected = version.selection;
                self.track = version.track;
                self.tool = Tool::Pointer;
                return Some(version.position);
            }
            Action::Split(time) => {
                self.split(cut, time)?;
                self.selected = None;
                if let Tool::Scissors(first) = self.tool {
                    if let Some(first) = first {
                        let (piece, span) = self.piece(cut, first.min(time))?;
                        if span.end == first.max(time) {
                            self.selected = Some(piece);
                        }
                        self.tool = Tool::Pointer;
                    } else {
                        self.tool = Tool::Scissors(Some(time));
                    }
                }
                time
            }
            Action::Separate => {
                if cut.audio.is_some() {
                    return None;
                }
                cut.separate();
                self.activate(Track::Audio);
                self.tool = Tool::Pointer;
                position
            }
            Action::MutePiece | Action::Delete if self.track == Track::Audio => {
                let part = cut.audio.as_mut()?.get_mut(self.selected?)?;
                if cut.silent || (matches!(action, Action::Delete) && part.muted) {
                    return None;
                }
                part.muted = !part.muted;
                self.tool = Tool::Pointer;
                self.range(cut)?.start.saturating_sub(SECOND / 4).max(0)
            }
            Action::MutePiece => return None,
            Action::Delete => {
                let index = self.selected?;
                let before = cut.start(index);
                *cut = cut.delete(index)?;
                self.selected = None;
                self.tool = Tool::Pointer;
                // Land just before the new join for an immediate playback check.
                (before - SECOND / 2).clamp(0, (cut.duration() - SECOND / 2).max(0))
            }
            Action::Audio => {
                cut.silent = !cut.silent;
                position
            }
        };
        if self.undo.len() == 64 {
            self.undo.remove(0);
        }
        self.undo.push(old);
        self.redo.clear();
        Some(next)
    }

    fn keyboard(&mut self, ui: &Ui, time: i64, sound: bool, silent: bool) -> Option<Action> {
        if !ui.is_enabled() || egui::Popup::is_any_open(ui.ctx()) {
            return None;
        }
        use egui::Modifiers as M;
        ui.input_mut(|i| {
            if i.consume_key(M::CTRL | M::SHIFT, Key::Z) || i.consume_key(M::CTRL, Key::Y) {
                Some(Action::Redo)
            } else if i.consume_key(M::CTRL, Key::Z) {
                Some(Action::Undo)
            } else if i.consume_key(M::NONE, Key::Delete) || i.consume_key(M::NONE, Key::Backspace)
            {
                Some(Action::Delete)
            } else if i.consume_key(M::NONE, Key::S) || i.consume_key(M::CTRL, Key::B) {
                Some(Action::Split(time))
            } else if sound && i.consume_key(M::NONE, Key::M) {
                Some(
                    if !silent && self.track == Track::Audio && self.selected.is_some() {
                        Action::MutePiece
                    } else {
                        Action::Audio
                    },
                )
            } else {
                if i.consume_key(M::NONE, Key::V) {
                    self.tool = Tool::Pointer;
                }
                if i.consume_key(M::NONE, Key::C) {
                    self.tool = Tool::Scissors(None);
                }
                None
            }
        })
    }

    fn toolbar(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        cut: &Cut,
        position: i64,
        sound: bool,
    ) -> Option<Action> {
        let mut action = None;
        let y = area.top();
        let tile = |dx| r(area.left() + dx, y, 36., 34.);
        let pointer = self.tool == Tool::Pointer;
        if paint::tool(ui, tile(0.), "Select (V)", Glyph::Cursor, pointer, true) {
            self.tool = Tool::Pointer;
        }
        if paint::tool(
            ui,
            tile(40.),
            "Scissors (C)\nClick on a track to split there.",
            Glyph::Scissors,
            !pointer,
            true,
        ) {
            self.tool = if pointer {
                Tool::Scissors(None)
            } else {
                Tool::Pointer
            };
        }
        let split = self.split(&mut cut.clone(), position).is_some();
        if paint::tool(
            ui,
            tile(80.),
            "Split at playhead (S)",
            Glyph::Split,
            false,
            split,
        ) {
            action = Some(Action::Split(position));
        }
        let can_delete = self.can_delete(cut);
        let audio = self.selected_audio(cut);
        if paint::tool(
            ui,
            tile(120.),
            if self.track == Track::Audio {
                "Silence segment (Del)"
            } else {
                "Delete segment (Del)"
            },
            Glyph::Trash,
            false,
            can_delete || audio == Some(false),
        ) {
            action = Some(Action::Delete);
        }
        ui.painter().vline(
            area.left() + 166.,
            y + 6. ..=y + 28.,
            Stroke::new(hair(ui), OUTLINE),
        );
        if paint::tool(
            ui,
            tile(177.),
            "Undo (Ctrl+Z)",
            Glyph::Undo,
            false,
            !self.undo.is_empty(),
        ) {
            action = Some(Action::Undo);
        }
        if paint::tool(
            ui,
            tile(217.),
            "Redo (Ctrl+Y)",
            Glyph::Redo,
            false,
            !self.redo.is_empty(),
        ) {
            action = Some(Action::Redo);
        }
        let compact = area.width() < 550.;
        let width = if compact { 36. } else { 154. };
        let audio_button = r(area.right() - width, y, width, 34.);
        self.zoom.controls(
            ui,
            r(area.right() - width - 128., y, 112., 34.),
            position,
            cut.duration(),
        );
        let (title, glyph, next) = if !sound {
            ("No audio", Glyph::Muted, None)
        } else if cut.audio.is_none() {
            ("Separate audio", Glyph::Wave, Some(Action::Separate))
        } else if cut.silent {
            ("Unmute track", Glyph::Muted, Some(Action::Audio))
        } else if let Some(muted) = audio {
            (
                if muted {
                    "Unmute segment"
                } else {
                    "Mute segment"
                },
                if muted { Glyph::Volume } else { Glyph::Muted },
                Some(Action::MutePiece),
            )
        } else {
            ("Mute track", Glyph::Muted, Some(Action::Audio))
        };
        let clicked = if compact {
            paint::tool(ui, audio_button, title, glyph, false, next.is_some())
        } else {
            style::action(
                ui,
                audio_button,
                title,
                if next.is_some() { Text } else { Disabled },
                Some(glyph),
            )
        };
        if clicked {
            action = next;
        }
        action
    }

    fn hint(&self, ui: &Ui, area: Rect, cut: &Cut, wave_error: bool) {
        let range = self.range(cut);
        let short = area.width() < 605.;
        let audio = self.track == Track::Audio;
        let text = if cut.silent && cut.audio.is_some() {
            "Track muted. Click the speaker to restore sound."
        } else if wave_error {
            "Waveform unavailable. Audio edits still work."
        } else if (!audio && cut.spans.len() >= 64)
            || (audio && cut.audio.as_ref().is_some_and(|p| p.len() >= 128))
        {
            "Segment limit reached. Undo a split to continue."
        } else if let Tool::Scissors(first) = self.tool {
            if first.is_none() {
                "Click a track to split it at the cursor."
            } else {
                "Click again to select the section between cuts."
            }
        } else if let Some(muted) = self.selected_audio(cut) {
            if muted {
                "Press M to unmute this segment."
            } else {
                "Press M to mute this segment."
            }
        } else if range.is_some() {
            if self.can_delete(cut) {
                if short {
                    "Press Delete to remove."
                } else {
                    "Press Delete or right-click the selected segment."
                }
            } else {
                "Keep at least 0.1 seconds of video."
            }
        } else if audio {
            "Split the waveform and press M to mute a segment."
        } else if cut.spans.len() > 1 {
            "Click a segment to select it, then press Delete."
        } else {
            "Scissors cut at the cursor. S splits at the playhead."
        };
        let cy = area.center().y;
        label(
            ui,
            area.left(),
            cy,
            text,
            font(if short { 12. } else { 13. }),
            SECONDARY,
        );
        if short {
            return;
        }
        let (tail, color) = if let Some(range) = range
            && self.tool == Tool::Pointer
        {
            (
                format!("{} – {}", clock(range.start), clock(range.end)),
                if audio { paint::TEAL } else { ACCENT },
            )
        } else if self.zoom.factor > 1. {
            ("Drag the bar to pan".into(), QUIET)
        } else {
            ("Ctrl + scroll to zoom".into(), QUIET)
        };
        let width = ui
            .painter()
            .layout_no_wrap(tail.clone(), medium(12.), color)
            .size()
            .x;
        label(ui, area.right() - width, cy, tail, medium(12.), color);
    }

    fn context(&mut self, ui: &mut Ui, cut: &Cut, sound: bool) -> Option<Action> {
        ui.set_width(164.);
        let time = self.context_time;
        let split = self.split(&mut cut.clone(), time).is_some();
        let mut action = None;
        if paint::menu(ui, "Split", "S", Glyph::Scissors, split) {
            action = Some(Action::Split(time));
        }
        if self.track == Track::Video {
            if cut.audio.is_none() && paint::menu(ui, "Separate audio", "", Glyph::Wave, sound) {
                action = Some(Action::Separate);
            }
            if paint::menu(ui, "Delete", "Del", Glyph::Trash, self.can_delete(cut)) {
                action = Some(Action::Delete);
            }
        } else if let Some(muted) = self.selected_audio(cut) {
            if paint::menu(
                ui,
                if muted { "Unmute" } else { "Mute" },
                "M",
                if muted { Glyph::Volume } else { Glyph::Muted },
                !cut.silent,
            ) {
                action = Some(Action::MutePiece);
            }
            if paint::menu(
                ui,
                if cut.silent {
                    "Unmute track"
                } else {
                    "Mute track"
                },
                "",
                Glyph::Wave,
                true,
            ) {
                action = Some(Action::Audio);
            }
        }
        if action.is_some() {
            ui.close();
        }
        action
    }
}

impl Viewer {
    fn apply_edit(&mut self, ctx: &Context, action: Action) {
        let old = self.cut.joined();
        if let Some(time) = self.editor.apply(action, &mut self.cut, self.position) {
            self.pause();
            let new = self.cut.joined();
            if old.spans != new.spans || old.audio != new.audio {
                if old.spans != new.spans {
                    self.thumbs.clear();
                }
                self.restart(ctx, time);
            } else {
                if old.silent != new.silent {
                    self.player.send(Command::Mute(self.muted || new.silent));
                }
                self.seek(time);
            }
            self.editor.zoom.follow(time, self.cut.duration());
            ctx.request_repaint();
        }
    }

    pub(super) fn edit_tools(&mut self, ui: &mut Ui, b: Rect) {
        let (left, y, w) = (b.left(), b.top(), b.width());
        let duration = self.cut.duration();
        let mut action = self
            .editor
            .keyboard(ui, self.position, self.has_audio, self.cut.silent);
        line(ui, left, b.right(), y);
        action = action.or(self.editor.toolbar(
            ui,
            r(left, y + 6., w, 34.),
            &self.cut,
            self.position,
            self.has_audio,
        ));
        let separate = self.cut.audio.is_some();
        let gutter = if separate { 46. } else { 6. };
        let strip = r(
            left + gutter,
            y + 78.,
            w - gutter - 6.,
            if separate { 52. } else { 60. },
        );
        let audio = r(strip.left(), strip.bottom() + 6., strip.width(), 50.);
        let bottom = if separate {
            audio.bottom()
        } else {
            strip.bottom()
        };
        let ruler = r(strip.left(), strip.top() - 35., strip.width(), 34.);
        let tracks = r(
            strip.left(),
            ruler.top(),
            strip.width(),
            bottom - ruler.top() + 14.,
        );
        if separate {
            let video_header = r(left, strip.top(), 38., strip.height());
            if paint::tool(
                ui,
                video_header,
                "Select video track",
                Glyph::Clips,
                self.editor.track == Track::Video,
                true,
            ) {
                self.editor.activate(Track::Video);
            }
            let speaker = r(left, audio.top(), 38., audio.height());
            let hit = ui
                .interact(speaker, ui.id().with("track-mute"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(if self.cut.silent {
                    "Unmute audio track"
                } else {
                    "Mute entire audio track"
                });
            hit.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Button,
                    true,
                    self.cut.silent,
                    "Mute audio track",
                )
            });
            ui.painter().rect_filled(
                speaker,
                6,
                if hit.hovered() {
                    HOVER
                } else if self.cut.silent {
                    WARM
                } else if self.editor.track == Track::Audio {
                    paint::SEA
                } else {
                    PANEL
                },
            );
            icon(
                ui,
                if self.cut.silent {
                    Glyph::Muted
                } else {
                    Glyph::Volume
                },
                speaker.center(),
                19.,
                if self.cut.silent { ACCENT } else { paint::TEAL },
            );
            focus(ui, speaker, hit.has_focus());
            if hit.clicked() {
                action = Some(Action::Audio);
            }
        }
        let zoom = &mut self.editor.zoom;
        zoom.wheel(ui, tracks, duration);
        if self.playing {
            zoom.follow(self.position, duration);
        }
        zoom.scrollbar(
            ui,
            r(strip.left(), bottom + 1., strip.width(), 14.),
            duration,
        );
        let view = zoom.window(duration);
        zoom.update_samples(ui.ctx(), &view, &self.player, duration);
        let time_at = |px| view.start + at(strip, px, view.end - view.start);
        let grab = ui
            .interact(
                ruler.expand2(vec2(5., 0.)),
                ui.id().with("ruler"),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::ResizeHorizontal);
        grab.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Slider, true, "Scrub timeline")
        });
        self.editor.dragging = false;
        if ui.is_enabled()
            && let Some(p) = grab.interact_pointer_pos().filter(|_| {
                grab.is_pointer_button_down_on()
                    || grab.clicked()
                    || grab.dragged()
                    || grab.drag_stopped()
            })
        {
            self.pause();
            self.seek(time_at(p.x));
            self.editor.dragging = ui.input(|i| i.pointer.primary_down());
        }
        let mut hover = None;
        for (track, row) in [(Track::Video, strip), (Track::Audio, audio)] {
            if track == Track::Audio && !separate {
                break;
            }
            let hit = ui.interact(
                row,
                ui.id().with(("segments", track)),
                Sense::click_and_drag(),
            );
            hit.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    true,
                    if track == Track::Video {
                        "Video segments"
                    } else {
                        "Audio segments"
                    },
                )
            });
            if !ui.is_enabled() {
                continue;
            }
            let pointer = self.editor.tool == Tool::Pointer;
            if !egui::Popup::is_any_open(ui.ctx())
                && let Some(p) = hit.hover_pos()
            {
                ui.ctx().set_cursor_icon(if pointer {
                    CursorIcon::PointingHand
                } else {
                    CursorIcon::Crosshair
                });
                hover = Some((track, time_at(p.x)));
            }
            if let Some(p) = hit
                .interact_pointer_pos()
                .filter(|_| hit.dragged() || hit.drag_stopped())
            {
                self.editor.activate(track);
                self.pause();
                self.seek(time_at(p.x));
                self.editor.dragging = ui.input(|i| i.pointer.primary_down());
                hover = None;
            } else if (hit.clicked() || hit.secondary_clicked())
                && let Some(p) = hit.interact_pointer_pos()
            {
                let time = time_at(p.x);
                self.pause();
                self.editor.activate(track);
                if hit.secondary_clicked() {
                    self.editor.context_time = time;
                }
                if hit.secondary_clicked() || pointer {
                    self.editor.tool = Tool::Pointer;
                    self.editor.selected = if track == Track::Video && self.cut.spans.len() == 1 {
                        None
                    } else {
                        self.editor.piece(&self.cut, time).map(|p| p.0)
                    };
                    self.seek(time);
                } else {
                    action = Some(Action::Split(time));
                }
            }
            hit.context_menu(|ui| {
                if let Some(choice) = self.editor.context(ui, &self.cut, self.has_audio) {
                    action = Some(choice);
                }
            });
        }
        paint::timeline(ui, strip, audio, self, &view, hover);
        let lift = if self.editor.zoom.factor > 1. { 9. } else { 0. };
        self.editor.hint(
            ui,
            r(left, bottom + 5. + lift, w, 26.),
            &self.cut,
            self.peaks.failed,
        );
        ui.expand_to_include_rect(b);
        if let Some(action) = action {
            self.apply_edit(ui.ctx(), action);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pair_of_splits_selects_inside_in_either_direction() {
        let bar = r(20., 100., 400., 12.);
        for (first, second) in [(1, 3), (3, 1)] {
            let mut editor = Editor {
                tool: Tool::Scissors(None),
                ..Default::default()
            };
            let mut cut = Cut::all(4 * SECOND);
            for point in [first, second] {
                let px = x(bar, point * SECOND, cut.duration());
                assert_eq!(
                    editor.apply(Action::Split(at(bar, px, cut.duration())), &mut cut, 0),
                    Some(point * SECOND)
                );
            }
            assert!(editor.tool == Tool::Pointer);
            assert_eq!(editor.range(&cut), Some(SECOND..3 * SECOND));
            assert_eq!(cut.joined(), Cut::all(4 * SECOND));
            editor.apply(Action::Delete, &mut cut, 2 * SECOND).unwrap();
            assert_eq!(editor.selected, None);
            let shortened = cut.clone();
            assert_eq!(editor.apply(Action::Undo, &mut cut, 0), Some(2 * SECOND));
            assert_eq!(editor.range(&cut), Some(SECOND..3 * SECOND));
            editor.apply(Action::Redo, &mut cut, 0).unwrap();
            assert_eq!(cut, shortened);
        }
    }

    #[test]
    fn splitting_or_muting_does_not_remove_video_and_a_new_action_clears_redo() {
        let mut editor = Editor::default();
        let mut cut = Cut::all(10 * SECOND);
        assert!(editor.apply(Action::Delete, &mut cut, 0).is_none());
        assert!(editor.apply(Action::Split(0), &mut cut, 0).is_none());
        assert!(editor.undo.is_empty());
        editor
            .apply(Action::Split(2 * SECOND), &mut cut, 0)
            .unwrap();
        editor.selected = Some(0);
        editor.apply(Action::Audio, &mut cut, 0).unwrap();
        assert_eq!(cut.duration(), 10 * SECOND);
        assert!(cut.silent);
        assert_eq!(editor.range(&cut), Some(0..2 * SECOND));
        editor.apply(Action::Undo, &mut cut, 0).unwrap();
        assert!(!cut.silent);
        editor.apply(Action::Delete, &mut cut, 0).unwrap();
        assert!(editor.apply(Action::Redo, &mut cut, 0).is_none());
        assert_eq!(cut.spans[0], 2 * SECOND + media::MARGIN..10 * SECOND);
    }
}
