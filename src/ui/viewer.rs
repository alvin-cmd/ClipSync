use super::*;
use crate::clips::{
    self, Clip, library,
    media::{self, Command, Cut, MIN, Player, SECOND, Span, THUMBS},
};
use egui::{CursorIcon, Key, TextureHandle, TextureOptions};
mod timeline;

#[derive(Default)]
struct Peaks {
    wave: Option<media::Waveform>,
    task: Option<mpsc::Receiver<Result<media::Waveform>>>,
    alive: Option<Arc<()>>,
    failed: bool,
}

impl Peaks {
    fn poll(&mut self, ctx: &Context, clip: &Clip, duration: i64) {
        if self.wave.is_some() || self.failed {
            return;
        }
        if let Some(task) = &self.task {
            match task.try_recv() {
                Ok(Ok(wave)) => self.wave = Some(wave),
                Err(mpsc::TryRecvError::Empty) => return,
                _ => self.failed = true,
            }
            self.task = None;
            self.alive = None;
        } else {
            let source = clip.clone();
            let owner = Arc::new(());
            let token = Arc::downgrade(&owner);
            self.alive = Some(owner);
            self.task = Some(background::background(ctx, move || {
                media::waveform(&source, duration, || token.strong_count() > 0)
            }));
        }
    }
}

pub(super) struct Viewer {
    pub from: Page,
    pub editing: bool,
    clip: Clip,
    player: Player,
    frame: Option<TextureHandle>,
    thumbs: Vec<TextureHandle>,
    detail: Vec<TextureHandle>,
    detail_range: Option<Span>,
    peaks: Peaks,
    has_audio: bool,
    playing: bool,
    hold_position: bool,
    muted: bool,
    position: i64,
    duration: i64,
    cut: Cut,
    editor: timeline::Editor,
    seek_on_open: Option<i64>,
    error: Option<String>,
    saved: bool,
    saving: Option<mpsc::Receiver<Result<Clip>>>,
    discard: bool,
}

impl Viewer {
    fn new(ctx: &Context, clip: Clip, from: Page, editing: bool) -> Self {
        let player = Player::new(ctx, clip.clone(), None, false);
        if editing {
            player.send(Command::Filmstrip);
        }
        Self {
            from,
            editing,
            clip,
            player,
            frame: None,
            thumbs: vec![],
            detail: vec![],
            detail_range: None,
            peaks: Default::default(),
            has_audio: false,
            playing: false,
            hold_position: false,
            muted: false,
            position: 0,
            duration: 0,
            cut: Default::default(),
            editor: Default::default(),
            seek_on_open: None,
            error: None,
            saved: false,
            saving: None,
            discard: false,
        }
    }

    pub fn pause(&self) {
        self.player.send(Command::Play(false));
    }

    // The preview speaker can silence playback independently, but it
    // must never override a mute in the edit.
    pub(super) fn preview_muted(&self) -> bool {
        self.muted || self.cut.silent_output()
    }

    #[cfg(test)]
    pub(super) fn draft_duration(&self) -> i64 {
        self.cut.output_duration()
    }

    #[cfg(test)]
    pub(super) fn draft(&self) -> (&Cut, f64, bool, &std::path::Path) {
        (
            &self.cut,
            self.editor.magnification(),
            self.peaks.wave.is_some(),
            &self.clip.path,
        )
    }

    pub(super) fn ready(&self) -> bool {
        self.frame.is_some() && self.duration > 0
    }

    fn seek(&mut self, time: i64) {
        self.position = time.clamp(0, self.cut.duration());
        // A paused decoder can still report positions from prior requests
        // while it prepares thumbnails. Keep the exact edit cursor until Play.
        self.hold_position = true;
        self.playing = false;
        self.player
            .send(Command::Seek(self.cut.output_time(self.position)));
    }

    fn restart(&mut self, ctx: &Context, resume: i64) {
        self.frame = None;
        if self.thumbs.len() != THUMBS {
            self.thumbs.clear();
        }
        self.hold_position = true;
        self.detail.clear();
        self.detail_range = None;
        self.editor.reset_samples();
        self.playing = false;
        self.position = resume.clamp(0, self.cut.duration());
        self.seek_on_open = (self.position > 0).then_some(self.position);
        self.error = None;
        // Mute the player independently so restoring audio doesn't need a
        // new decoder or another round of filmstrip generation.
        let mut visible = self.cut.joined();
        visible.silent = false;
        self.player = Player::new(ctx, self.clip.clone(), Some(visible), self.preview_muted());
        if self.editing && self.thumbs.is_empty() {
            self.player.send(Command::Filmstrip);
        }
    }

    fn poll(&mut self, ctx: &Context) {
        let s = self.player.snapshot();
        if let Some(msg) = s.error {
            self.frame = None;
            self.error = Some(msg);
            self.playing = false;
            return;
        }
        if let Some(image) = s.frame {
            if let Some(texture) = &mut self.frame {
                texture.set(image, TextureOptions::LINEAR);
            } else {
                self.frame = Some(ctx.load_texture("video", image, TextureOptions::LINEAR));
            }
        }
        if self.detail_range != s.thumb_range {
            self.detail_range = s.thumb_range;
            self.detail.clear();
        }
        for image in s.thumbs {
            let target = if self.detail_range.is_some() {
                &mut self.detail
            } else {
                &mut self.thumbs
            };
            if target.len() < THUMBS {
                target.push(ctx.load_texture("timeline", image, TextureOptions::LINEAR));
            }
        }
        if self.duration == 0 && s.duration > 0 {
            self.has_audio = s.has_audio;
            self.duration = s.duration;
            self.cut = Cut::all(s.duration);
        }
        self.playing = !self.hold_position && s.playing;
        if self.frame.is_some()
            && let Some(time) = self.seek_on_open.take()
        {
            self.seek(time);
        } else if self.seek_on_open.is_none() && !self.editor.dragging && !self.hold_position {
            self.position = self.cut.timeline_time(s.position);
        }
    }

    fn edited(&self) -> bool {
        self.duration > 0
            && (self.cut.duration() < self.duration
                || self.cut.has_trims()
                || self.cut.silent
                || self.cut.has_mutes())
    }

    fn canvas(&mut self, ui: &mut Ui, area: Rect) {
        let p = area.center();
        ui.painter().rect_filled(area, 9, Color32::BLACK);
        if let Some(tex) = &self.frame {
            let size = tex.size_vec2();
            let scale = (area.width() / size.x).min(area.height() / size.y);
            let video = Rect::from_center_size(p, size * scale);
            ui.painter()
                .image(tex.id(), video, r(0., 0., 1., 1.), Color32::WHITE);
            let hit = ui
                .interact(area, ui.id().with("video"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            hit.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Play or pause video")
            });
            if hit.clicked() {
                self.hold_position = false;
                self.player.send(Command::Play(!self.playing));
            }
            if !self.playing && hit.hovered() {
                ui.painter()
                    .circle_filled(p, 24., Color32::from_black_alpha(175));
                icon(ui, Glyph::Play, p, 22., FG);
            }
            focus(ui, area, hit.has_focus());
        } else if let Some(error) = &self.error {
            paragraph(
                ui,
                area.left() + 20.,
                p.y - 25.,
                area.width() - 40.,
                error,
                ERROR,
            );
        } else {
            center(ui, p, "Opening video…", medium(15.), SECONDARY);
        }
    }

    fn playback(&mut self, ui: &mut Ui, area: Rect) {
        let y = area.top();
        let x = area.left();
        let right = area.right();
        let time = self.cut.output_time(self.position);
        let length = self.cut.output_duration();
        if !ui.is_enabled() {
            return;
        }
        let open = egui::Popup::is_any_open(ui.ctx());
        let cy = y + 22.;
        let mid = area.center().x;
        let small = area.width() < 480.;
        let size = if small { 12. } else { 13. };
        let now = clock(time);
        let now_w = ui
            .painter()
            .layout_no_wrap(now.clone(), medium(size), ACCENT)
            .size()
            .x;
        label(ui, x, cy, now, medium(size), ACCENT);
        if !small || length < 600 * SECOND {
            label(
                ui,
                x + now_w + 5.,
                cy,
                format!("/  {}", clock(length)),
                medium(size),
                QUIET,
            );
        }
        let space = !open && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Space));
        if mini(
            ui,
            r(mid - 18., cy - 18., 36., 36.),
            if self.playing {
                "Pause (Space)"
            } else {
                "Play (Space)"
            },
            if self.playing {
                Glyph::Pause
            } else {
                Glyph::Play
            },
        ) || space
        {
            self.hold_position = false;
            self.player.send(Command::Play(!self.playing));
        }
        for (start, key, glyph, hint) in [
            (
                mid - 60.,
                Key::ArrowLeft,
                Glyph::StepBack,
                "Back 0.1 s (Left)",
            ),
            (
                mid + 24.,
                Key::ArrowRight,
                Glyph::StepNext,
                "Forward 0.1 s (Right)",
            ),
        ] {
            if mini(ui, r(start, cy - 18., 36., 36.), hint, glyph)
                || !open && ui.input(|i| i.key_pressed(key))
            {
                self.pause();
                self.seek(
                    self.cut
                        .timeline_time(time + if key == Key::ArrowLeft { -MIN } else { MIN }),
                );
            }
        }
        if mini(
            ui,
            r(right - 36., cy - 18., 36., 36.),
            if self.muted {
                "Unmute preview"
            } else {
                "Mute preview"
            },
            if self.muted {
                Glyph::Muted
            } else {
                Glyph::Volume
            },
        ) {
            self.muted = !self.muted;
            self.player.send(Command::Mute(self.preview_muted()));
        }
        if self.editing {
            return;
        }
        let bar = r(x + 7., y + 42., area.width() - 14., 18.);
        let hit = ui
            .interact(bar, ui.id().with("scrub"), Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::PointingHand);
        hit.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Slider, true, "Scrub video")
        });
        if (hit.is_pointer_button_down_on() || hit.clicked() || hit.dragged())
            && let Some(p) = hit.interact_pointer_pos()
        {
            self.pause();
            self.seek(timeline::at(bar, p.x, length));
        }
        let px = timeline::x(bar, self.position, length);
        ui.painter().rect_filled(
            r(bar.left(), bar.center().y - 2., bar.width(), 4.),
            2,
            OUTLINE,
        );
        ui.painter().rect_filled(
            r(bar.left(), bar.center().y - 2., px - bar.left(), 4.),
            2,
            ACCENT,
        );
        ui.painter().circle_filled(
            pos2(px, bar.center().y),
            if hit.hovered() { 7. } else { 5.5 },
            FG,
        );
        focus(ui, bar, hit.has_focus());
    }

    fn save(&mut self, ctx: &Context) {
        self.pause();
        let clip = self.clip.clone();
        let cut = self.cut.joined();
        self.error = None;
        self.saving = Some(background::background(ctx, move || {
            media::export(&clip, &cut, &library::edits()?)
        }));
    }

    fn finish(&mut self, ctx: &Context, session: Option<&Session>) {
        let Some(rx) = &self.saving else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err(anyhow::anyhow!("Export interrupted.")),
        };
        self.saving = None;
        match result {
            Ok(saved) => {
                if let Some(session) = session {
                    session.clips.use_edit(&self.clip, &saved);
                }
                let from = self.from;
                *self = Self::new(ctx, saved, from, false);
                self.saved = true;
            }
            Err(e) => self.error = Some(format!("Couldn’t save this edit. {e}")),
        }
    }
}

fn clock(t: i64) -> String {
    let centis = t.max(0) / (SECOND / 100);
    format!(
        "{}:{:02}.{:02}",
        centis / 6000,
        centis / 100 % 60,
        centis % 100
    )
}

impl ClipSync {
    pub(super) fn open_viewer(&mut self, ctx: &Context, clip: Clip, editing: bool) {
        self.viewer = Some(Viewer::new(ctx, clip, self.page, editing));
        self.go(Page::Viewer);
    }

    pub(super) fn viewer_page(&mut self, ui: &mut Ui, b: Rect) {
        let Some(v) = &mut self.viewer else {
            self.go(Page::Library);
            return;
        };
        v.finish(ui.ctx(), self.session.as_ref());
        v.poll(ui.ctx());
        let (x, y, w, right) = (b.left(), b.top(), b.width(), b.right());
        let saving = v.saving.is_some();
        let ready = v.ready();
        let mut back = false;
        let mut enter = false;
        let mut cancel = false;
        let mut page =
            ui.new_child(egui::UiBuilder::new().id_salt(("review", v.clip.id, v.editing)));
        if v.discard || saving {
            page.disable();
        }
        let escape = page.is_enabled()
            && !egui::Popup::is_any_open(ui.ctx())
            && page.input(|i| i.key_pressed(Key::Escape))
            && !v.editor.cancel_tool();
        let top = y + 32.;
        if mini(
            &mut page,
            r(x - 5., top - 18., 36., 36.),
            "Back",
            Glyph::Left,
        ) || escape
        {
            if v.editing {
                cancel = true;
            } else {
                back = true;
            }
        }
        let title = if v.editing {
            "Edit clip"
        } else if v.saved {
            "Saved copy"
        } else if v.from == Page::Clips {
            "Review clip"
        } else {
            "Preview"
        };
        heading(&page, x + 38., top, title, 22.);
        let limit = if v.editing {
            right - 228.
        } else {
            right - 114.
        };
        let name = v
            .clip
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        if w >= 670. {
            sharing::clipped(&page, x + 200., top, limit - x - 212., name.into_owned());
        }
        if v.editing {
            if button(
                &mut page,
                r(right - 218., top - 18., 84., 36.),
                "Cancel",
                Text,
            ) {
                cancel = true;
            }
            let allowed = ready && v.edited() && !saving;
            let hint = if v.cut.spans.len() > 1 {
                "Splitting keeps both pieces. Select one and press Delete to remove it."
            } else {
                "Trim a segment, delete footage or mute audio to save a copy."
            };
            if style::action_hint(
                &mut page,
                r(right - 126., top - 18., 126., 36.),
                if saving { "Saving…" } else { "Save copy" },
                if allowed { Primary } else { Disabled },
                Some(Glyph::Save),
                hint,
            ) {
                v.save(ui.ctx());
                return;
            }
        } else if style::action(
            &mut page,
            r(right - 98., top - 18., 98., 36.),
            "Edit",
            if ready { Normal } else { Disabled },
            Some(Glyph::Edit),
        ) {
            enter = true;
        }
        let separate = v.editing && v.cut.audio.is_some();
        let h = (b.height()
            - if separate {
                351.
            } else if v.editing {
                292.
            } else {
                232.
            })
        .max(156.);
        let canvas = r(x, y + 64., w, h);
        let mut media_ui = page.new_child(egui::UiBuilder::new().id_salt("controls"));
        v.canvas(&mut media_ui, canvas);
        if !ready {
            media_ui.disable();
        }
        v.playback(&mut media_ui, r(x, canvas.bottom() + 2., w, 62.));
        let mut row = canvas.bottom() + if v.editing { 50. } else { 70. };
        if let Some(err) = &v.error
            && v.frame.is_some()
        {
            row += paragraph(&page, x, row, w, err, ERROR) + 6.;
        }
        if v.editing {
            if v.duration > 0 {
                if separate {
                    v.peaks.poll(ui.ctx(), &v.clip, v.duration);
                }
                v.edit_tools(&mut page, r(x, row, w, if separate { 237. } else { 178. }));
            }
            if cancel {
                v.pause();
                if v.edited()
                    || v.cut.spans.len() > 1
                    || v.cut.audio.as_ref().is_some_and(|p| p.len() > 1)
                {
                    v.discard = true;
                } else {
                    v.editor = Default::default();
                    v.editing = false;
                }
            }
        } else {
            if enter {
                v.pause();
                v.editing = true;
                v.player.send(Command::Filmstrip);
            }
            let oversize = v.clip.size > clips::MAX_BYTES;
            let size = format!("{:.1} MiB", v.clip.size as f64 / 1048576.);
            let message = if oversize {
                "Over 512 MiB. Trim this file before sharing."
            } else if v.saved {
                "Saved in My clips → Edits. Check the copy before sharing."
            } else if v.clip.path.parent().is_some_and(|p| p.ends_with("Edits")) {
                "Edited copy"
            } else {
                "Original file"
            };
            let details = if w < 670. {
                v.clip
                    .path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string()
            } else {
                message.into()
            };
            sharing::clipped(&page, x, row + 10., w, format!("{size}   ·   {details}"));
            page.interact(
                r(x, row, w, 22.),
                page.id().with("file-location"),
                Sense::hover(),
            )
            .on_hover_text(v.clip.path.display().to_string());
            row += 34.;
            if let (Some(session), Some(room)) = (&self.session, &self.room) {
                let clips = &session.clips;
                let id = clips.review_id(&v.clip);
                if let Some(id) = id {
                    let audience: Vec<_> =
                        room.members.iter().filter(|m| m.slot != room.me).collect();
                    let recipients = audience
                        .iter()
                        .map(|m| format!("#{} {}", m.slot, m.name))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let names = if audience.is_empty() {
                        "Waiting for friends to join.".into()
                    } else {
                        format!("Send to {recipients} via the host.")
                    };
                    let compact = w < 710.;
                    let width = if compact { w } else { w - 289. };
                    let height = paragraph(&page, x, row + 7., width, &names, SECONDARY);
                    let cy = if compact { row + height + 14. } else { row };
                    let waiting = clips.view().sending;
                    let allowed = ready
                        && !oversize
                        && !waiting
                        && session.armed()
                        && !audience.is_empty()
                        && v.error.is_none();
                    let key = room
                        .members
                        .iter()
                        .fold(Id::new(id), |key, m| key.with((m.slot, &m.peer)));
                    page.push_id(key, |ui| {
                        if button(ui, r(right - 265., cy, 116., 40.), "Keep local", Normal) {
                            match clips.skip(id) {
                                Ok(()) => back = true,
                                Err(e) => v.error = Some(e.to_string()),
                            }
                        }
                        let hint = if !session.armed() {
                            "Resume in the lobby first."
                        } else if !ready {
                            "Wait for the video preview."
                        } else {
                            "Check recipients and wait for any active transfer."
                        };
                        if style::action_hint(
                            ui,
                            r(right - 138., cy, 138., 40.),
                            "Send to all",
                            if allowed { Primary } else { Disabled },
                            None,
                            hint,
                        ) {
                            match clips.send(&room.members, id) {
                                Ok(()) => back = true,
                                Err(e) => v.error = Some(e.to_string()),
                            }
                        }
                    });
                    row = (cy + 40.).max(row + height + 7.);
                } else if !oversize && v.from == Page::Library {
                    if button(
                        &mut page,
                        r(right - 168., row, 168., 40.),
                        "Queue for review",
                        if ready { Normal } else { Disabled },
                    ) {
                        match clips.add_clip(v.clip.clone()) {
                            Ok(()) => {
                                v.from = Page::Clips;
                                back = true;
                            }
                            Err(e) => v.error = Some(e.to_string()),
                        }
                    }
                    row += 40.;
                }
            } else {
                label(
                    &page,
                    x,
                    row + 15.,
                    "Only on this PC. Join a lobby to share.",
                    font(14.),
                    QUIET,
                );
                row += 30.;
            }
            ui.expand_to_include_rect(r(x, row, w, 16.));
        }
        if v.discard {
            let popup = privacy::modal("discard-edit").show(ui.ctx(), |ui| {
                ui.set_width(350.);
                ui.label(egui::RichText::new("Discard your edits?").font(strong(20.)));
                ui.label("The original clip will stay unchanged.");
                ui.add_space(10.);
                ui.horizontal(|ui| {
                    (
                        ui.button("Keep editing").clicked(),
                        ui.button("Discard edits").clicked(),
                    )
                })
                .inner
            });
            if popup.inner.1 {
                v.discard = false;
                v.editing = false;
                v.editor = Default::default();
                v.cut = Cut::all(v.duration);
                v.thumbs.clear();
                v.restart(ui.ctx(), 0);
            } else if popup.inner.0 || popup.should_close() {
                v.discard = false;
            }
        }
        if back {
            let from = v.from;
            self.go(from);
        }
    }
}
