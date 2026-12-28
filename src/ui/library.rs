use super::*;
mod posters;
use crate::clips::{
    self, Clip,
    library::{self, Library, Source},
};
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct Browser {
    pub start: Option<Page>,
    pub refresh: bool,
    data: Library,
    posters: posters::Posters,
    scan: Option<mpsc::Receiver<Result<Library>>>,
    picker: Option<mpsc::Receiver<Result<()>>>,
    error: Option<String>,
    search: String,
    filter: Option<Source>,
    sources: bool,
    offset: usize,
    last_scan: Option<Instant>,
}

fn take<T>(task: &mut Option<mpsc::Receiver<Result<T>>>) -> Option<Result<T>> {
    let output = match task.as_ref()?.try_recv() {
        Ok(value) => value,
        Err(mpsc::TryRecvError::Disconnected) => Err(anyhow::anyhow!("Operation interrupted.")),
        Err(_) => return None,
    };
    *task = None;
    Some(output)
}

impl Browser {
    fn poll(&mut self, ctx: &Context, folders: Vec<PathBuf>) {
        self.posters.poll(ctx);
        if let Some(result) = take(&mut self.picker) {
            self.error = result.err().map(|e| e.to_string());
            self.refresh = true;
        }
        if let Some(result) = take(&mut self.scan) {
            match result {
                Ok(data) => self.data = data,
                Err(e) => self.error = Some(e.to_string()),
            }
            self.last_scan = Some(Instant::now());
        }
        let focused = ctx.input(|i| i.focused);
        if self.scan.is_none()
            && (self.refresh
                || self.last_scan.is_none()
                || focused
                    && self
                        .last_scan
                        .is_some_and(|t| t.elapsed() >= Duration::from_secs(12)))
        {
            self.refresh = false;
            self.scan = Some(background::background(ctx, move || library::scan(folders)));
        }
        if focused {
            ctx.request_repaint_after(Duration::from_secs(12));
        }
    }

    fn pick(&mut self, ctx: &Context, folder: bool) {
        self.picker = Some(background::background(ctx, move || {
            if let Some(path) = clips::choose(folder)? {
                if folder {
                    clips::check_folder(&path)?;
                } else {
                    Clip::local(path.clone())?;
                }
                library::link(&path, true)?;
            }
            Ok(())
        }));
    }
}

fn age(modified: std::time::SystemTime) -> String {
    let seconds = modified.elapsed().unwrap_or_default().as_secs();
    match seconds {
        0..60 => "Just now".into(),
        60..3600 => format!("{} min ago", seconds / 60),
        3600..86400 => format!("{} h ago", seconds / 3600),
        86400..172800 => "Yesterday".into(),
        _ => format!("{} days ago", seconds / 86400),
    }
}

impl ClipSync {
    pub(super) fn sidebar(&mut self, ui: &mut Ui, area: Rect) -> f32 {
        if self.previous.is_some()
            || matches!(self.page, Page::Preferences | Page::Connecting)
            || (self.first_run && matches!(self.page, Page::Choose | Page::Setup))
        {
            return 0.;
        }
        let width = if area.width() < 740. { 56. } else { 76. };
        let top = window::BAR;
        ui.painter().rect_filled(
            r(0., top, width, area.height() - top),
            0,
            Color32::from_rgb(21, 21, 24),
        );
        ui.painter().vline(
            width - hair(ui),
            top..=area.bottom(),
            Stroke::new(hair(ui), EDGE),
        );
        let in_room = self.room.is_some();
        let base = if in_room {
            Page::Room
        } else if matches!(self.page, Page::Setup | Page::Choose) {
            self.library.start = Some(self.page);
            self.page
        } else if self.page == Page::Home {
            self.library.start = Some(Page::Home);
            Page::Home
        } else {
            self.library.start.unwrap_or(Page::Home)
        };
        let current = self.viewer.as_ref().map_or(self.page, |v| v.from);
        let pending = self.session.as_ref().map_or(0, |s| s.clips.view().queued);
        let busy = self.viewer.as_ref().is_some_and(|v| v.editing)
            || self.saving.is_some()
            || self.testing.is_some()
            || self.countdown.is_some()
            || self.library.picker.is_some();
        for (i, (page, title, glyph)) in [
            (
                base,
                if in_room {
                    "Lobby"
                } else if base == Page::Home {
                    "Play"
                } else {
                    "Setup"
                },
                Glyph::Users,
            ),
            (
                Page::Library,
                if width > 60. { "My clips" } else { "Clips" },
                Glyph::Clips,
            ),
            (Page::Clips, "Review", Glyph::Scissors),
        ]
        .into_iter()
        .enumerate()
        {
            if page == Page::Clips && !in_room {
                continue;
            }
            let bounds = r(6., top + 17. + i as f32 * 72., width - 12., 60.);
            let active = current == page;
            let tip = if busy {
                "Finish the current action first"
            } else if page == Page::Library {
                "My clips"
            } else {
                title
            };
            let hit = ui
                .interact(
                    bounds,
                    Id::new(("navigation", page)),
                    if busy { Sense::hover() } else { Sense::click() },
                )
                .on_hover_text(tip);
            hit.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Button, !busy, active, title)
            });
            let hot = hit.hovered() && !busy;
            let ink = if active {
                ACCENT
            } else if hot {
                FG
            } else {
                SECONDARY
            };
            if active || hot {
                ui.painter()
                    .rect_filled(bounds, 9, if active { WARM } else { HOVER });
            }
            if active {
                ui.painter()
                    .rect_filled(r(0., bounds.top() + 14., 3., 32.), 2, ACCENT);
            }
            icon(ui, glyph, pos2(width / 2., bounds.top() + 20.), 22., ink);
            center(
                ui,
                pos2(width / 2., bounds.top() + 44.),
                title,
                medium(if width > 60. { 12. } else { 10. }),
                ink,
            );
            if page == Page::Clips && pending > 0 {
                let p = pos2(width / 2. + 12., bounds.top() + 10.);
                ui.painter().circle_filled(p, 8., ACCENT);
                center(ui, p, pending, strong(10.), Color32::BLACK);
            }
            focus(ui, bounds, hit.has_focus());
            if !busy
                && hit
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                && page != self.page
            {
                self.sharing.confirm = false;
                self.removing = None;
                self.go(page);
            }
        }
        width
    }

    pub(super) fn library_page(&mut self, ui: &mut Ui, b: Rect) {
        let mut folders: Vec<PathBuf> = self.settings.clip_folder.clone().into_iter().collect();
        if let Some(s) = &self.session
            && let Some(path) = s.clips.view().folder
        {
            folders.push(path);
        }
        let browser = &mut self.library;
        browser.poll(ui.ctx(), folders);
        let (x, w, right, top) = (b.left(), b.width(), b.right(), b.top());
        let compact = w < 690.;
        let busy = browser.picker.is_some();
        let count = browser.data.items.len();
        let mid = top + 36.;
        heading(ui, x, mid, "My clips", if compact { 25. } else { 30. });
        if !compact {
            let count = if browser.scan.is_some() && count == 0 {
                "…".into()
            } else {
                count.to_string()
            };
            let area = r(x + 134., mid - 12., 22. + count.len() as f32 * 8., 24.);
            ui.painter().rect_filled(area, 7, SURFACE);
            center(ui, area.center(), count, medium(13.), SECONDARY);
        }
        let sy = if compact { top + 69. } else { mid - 18. };
        let sx = if compact {
            x
        } else {
            (right - 510.).max(x + 232.)
        };
        let end = if compact { right } else { right - 260. };
        let search = field(
            ui,
            r(sx, sy, end - sx, 36.),
            "library-search",
            &mut browser.search,
            "Search clips",
            96,
            false,
        );
        if search.changed() {
            browser.offset = 0;
        }
        if style::action(
            ui,
            r(right - 245., mid - 18., 112., 36.),
            "Add clip",
            if busy { Disabled } else { Normal },
            Some(Glyph::Plus),
        ) {
            browser.pick(ui.ctx(), false);
        }
        if style::action(
            ui,
            r(right - 123., mid - 18., 123., 36.),
            "Add folder",
            if busy { Disabled } else { Normal },
            Some(Glyph::Folder),
        ) {
            browser.pick(ui.ctx(), true);
        }
        let tabs = if compact { top + 116. } else { top + 68. };
        line(ui, x, right, tabs + 37.);
        let mut tx = x;
        let tight = w < 470.;
        for (title, source) in [
            ("All", None),
            ("Recordings", Some(Source::Recording)),
            ("Received", Some(Source::Received)),
            ("Edits", Some(Source::Edit)),
        ] {
            let active = browser.filter == source && !browser.sources;
            let face = medium(if tight { 13. } else { 14. });
            let width = ui
                .painter()
                .layout_no_wrap(title.into(), face.clone(), FG)
                .size()
                .x;
            let zone = r(tx - 6., tabs, width + 12., 36.);
            let hit = ui
                .interact(zone, ui.id().with(title), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            hit.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Button, true, active, title)
            });
            if active {
                ui.painter()
                    .rect_filled(r(tx, tabs + 36., width, 2.), 1, ACCENT);
            }
            label(
                ui,
                tx,
                tabs + 15.,
                title,
                face,
                if active {
                    ACCENT
                } else if hit.hovered() {
                    FG
                } else {
                    SECONDARY
                },
            );
            focus(ui, zone, hit.has_focus());
            if hit.clicked() {
                browser.filter = source;
                browser.offset = 0;
                browser.sources = false;
                browser.error = None;
            }
            tx += width + if tight { 16. } else { 26. };
        }
        if mini(
            ui,
            r(right - 76., tabs - 2., 36., 36.),
            "Refresh clips",
            Glyph::Refresh,
        ) {
            browser.refresh = true;
            browser.posters.refresh();
            browser.error = None;
        }
        if mini(
            ui,
            r(right - 36., tabs - 2., 36., 36.),
            "Manage library links",
            Glyph::More,
        ) {
            browser.sources = !browser.sources;
            browser.offset = 0;
        }
        let mut y = tabs + 55.;
        let error = browser.error.as_deref().or_else(|| {
            browser
                .data
                .incomplete
                .then_some("Some files are unavailable. Check your folders and library links.")
        });
        if let Some(error) = error {
            y += paragraph(ui, x, y, w, error, ERROR) + 12.;
        }
        if browser.sources {
            label(ui, x, y + 14., "Library links", strong(17.), FG);
            if button(ui, r(right - 82., y - 3., 82., 34.), "Done", Normal) {
                browser.sources = false;
                browser.offset = 0;
            }
            y += 40.;
            y += paragraph(
                ui,
                x,
                y,
                w,
                "Removing a link keeps files on disk. Manage your recorder folder in Settings. The inbox and saved edits are always included.",
                SECONDARY,
            ) + 14.;
        }
        let q = browser.search.trim().to_lowercase();
        let matches = |path: &std::path::Path| {
            q.is_empty()
                || path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_lowercase()
                    .contains(&q)
        };
        let rows: Vec<_> = if browser.sources {
            browser
                .data
                .linked
                .iter()
                .filter(|p| matches(p))
                .map(|p| (p, None))
                .collect()
        } else {
            browser
                .data
                .items
                .iter()
                .filter(|i| browser.filter.is_none_or(|f| f == i.source) && matches(&i.path))
                .map(|i| (&i.path, Some(i)))
                .collect()
        };
        let columns = if browser.sources {
            1
        } else if w < 660. {
            2
        } else if w < 1000. {
            3
        } else {
            4
        };
        let gap = if compact { 13. } else { 18. };
        let cell = (w + gap) / columns as f32 - gap;
        let height = (cell * 9. / 16.).round();
        let row_h = if browser.sources { 68. } else { height + 66. };
        let per_page = columns
            * (((b.bottom() - y - 47.) / row_h).floor() as usize).max(
                if browser.sources || columns == 2 {
                    3
                } else {
                    2
                },
            );
        browser.offset = (browser.offset.min(rows.len().saturating_sub(1)) / per_page) * per_page;
        let mut open = None;
        if rows.is_empty() {
            let empty = r(x, y, w, (b.bottom() - y - 82.).max(166.));
            frame(ui, empty, PANEL, EDGE);
            let p = empty.center();
            icon(ui, Glyph::Clips, p - vec2(0., 42.), 30., ACCENT);
            let heading = if browser.sources {
                "No linked files or folders"
            } else if count > 0 || !q.is_empty() {
                "No matching clips"
            } else {
                "Your library is ready"
            };
            center(ui, p, heading, strong(18.), FG);
            center(
                ui,
                p + vec2(0., 30.),
                if count > 0 || !q.is_empty() {
                    "Try another filter or search."
                } else {
                    "Add a clip or your recorder’s folder to get started."
                },
                font(14.),
                SECONDARY,
            );
            y = empty.bottom();
        } else {
            let visible = rows.len().saturating_sub(browser.offset).min(per_page);
            if browser.sources {
                frame(ui, r(x, y, w, visible as f32 * row_h), PANEL, EDGE);
            }
            for (i, (path, item)) in rows.iter().skip(browser.offset).take(per_page).enumerate() {
                let left = x + (i % columns) as f32 * (cell + gap);
                let top = y + (i / columns) as f32 * row_h;
                ui.push_id(path, |ui| {
                    if let Some(item) = item {
                        if let Some(edit) =
                            browser.posters.card(ui, r(left, top, cell, height), item)
                        {
                            open = Some(((*path).clone(), edit));
                        }
                    } else {
                        if i > 0 {
                            line(ui, x + 16., right - 16., top);
                        }
                        let cy = top + row_h / 2.;
                        icon(ui, Glyph::Folder, pos2(x + 29., cy), 19., SECONDARY);
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        fonts::support(ui.ctx(), &name);
                        sharing::clipped(ui, x + 54., cy - 11., w - 170., name.into_owned());
                        sharing::clipped(
                            ui,
                            x + 54.,
                            cy + 11.,
                            w - 170.,
                            path.display().to_string(),
                        );
                        ui.interact(
                            r(x + 10., top + 3., w - 126., row_h - 6.),
                            ui.id().with("path"),
                            Sense::hover(),
                        )
                        .on_hover_text(path.display().to_string());
                        if button(
                            ui,
                            r(right - 102., cy - 18., 90., 36.),
                            "Unlink",
                            if busy { Disabled } else { Normal },
                        ) {
                            let path = (*path).clone();
                            browser.picker = Some(background::background(ui.ctx(), move || {
                                library::link(&path, false)
                            }));
                        }
                    }
                });
            }
            y += visible.div_ceil(columns) as f32 * row_h;
        }
        let fy = y + if browser.sources { 16. } else { 2. };
        ui.expand_to_include_rect(r(x, fy, w, 52.));
        if style::action(
            ui,
            r(x - 6., fy, 139., 36.),
            "Edits folder",
            Text,
            Some(Glyph::Folder),
        ) {
            browser.error = library::edits()
                .and_then(|path| clips::open(&path))
                .err()
                .map(|e| e.to_string());
        }
        if rows.len() > per_page {
            label(
                ui,
                right - 213.,
                fy + 18.,
                format!(
                    "{}–{} of {}",
                    browser.offset + 1,
                    (browser.offset + per_page).min(rows.len()),
                    rows.len()
                ),
                font(13.),
                SECONDARY,
            );
            if mini(
                ui,
                r(right - 80., fy, 36., 36.),
                "Previous page",
                Glyph::Left,
            ) {
                browser.offset = browser.offset.saturating_sub(per_page);
            }
            if mini(ui, r(right - 36., fy, 36., 36.), "Next page", Glyph::Right)
                && browser.offset + per_page < rows.len()
            {
                browser.offset += per_page;
            }
        }
        if let Some((path, edit)) = open {
            match Clip::local(path) {
                Ok(clip) => self.open_viewer(ui.ctx(), clip, edit),
                Err(e) => browser.error = Some(e.to_string()),
            }
        } else if !busy
            && !search.has_focus()
            && !search.lost_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Escape))
        {
            let from = if self.room.is_some() {
                Page::Room
            } else {
                browser.start.unwrap_or(Page::Home)
            };
            self.go(from);
        }
    }
}
