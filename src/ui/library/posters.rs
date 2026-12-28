use super::*;
use crate::clips::{library::Item, media};
use egui::{ColorImage, TextureHandle, TextureOptions};
use std::collections::VecDeque;

struct Poster {
    image: TextureHandle,
    length: String,
}

struct Job {
    item: Item,
    result: mpsc::Receiver<Result<(ColorImage, i64)>>,
}

// Decode at most two visible files at once, independently of library size.
// Keep a few pages of thumbnails in memory, never on disk. A changed size
// or write time makes the item a different key, including at the same path.
#[derive(Default)]
pub(super) struct Posters {
    jobs: Vec<Job>,
    cache: VecDeque<(Item, Option<Poster>)>,
    requests: VecDeque<Item>,
}

fn stamp(ticks: i64) -> String {
    let seconds = ((ticks + media::SECOND / 2) / media::SECOND).max(1);
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

impl Posters {
    pub fn refresh(&mut self) {
        self.cache
            .retain(|(item, image)| item.source == Source::Received && image.is_some());
    }

    pub fn poll(&mut self, ctx: &Context) {
        let mut i = 0;
        while i < self.jobs.len() {
            let frame = match self.jobs[i].result.try_recv() {
                Ok(value) => value.ok(),
                Err(mpsc::TryRecvError::Empty) => {
                    i += 1;
                    continue;
                }
                Err(mpsc::TryRecvError::Disconnected) => None,
            };
            let poster = frame.map(|(pixels, time)| Poster {
                image: ctx.load_texture("clip-cover", pixels, TextureOptions::LINEAR),
                length: stamp(time),
            });
            let job = self.jobs.swap_remove(i);
            self.cache.push_front((job.item, poster));
            self.cache.truncate(32);
        }
        while self.jobs.len() < 2
            && let Some(item) = self.requests.pop_front()
        {
            self.start(ctx, &item, true);
        }
    }

    fn start(&mut self, ctx: &Context, item: &Item, requested: bool) {
        let path = item.path.clone();
        self.jobs.push(Job {
            item: item.clone(),
            result: background::background(ctx, move || media::poster(&path, requested)),
        });
    }

    fn get(&mut self, ctx: &Context, item: &Item, visible: bool) -> Option<&Option<Poster>> {
        if let Some(index) = self.cache.iter().position(|(key, _)| key == item) {
            if index != 0 {
                let found = self.cache.remove(index).unwrap();
                self.cache.push_front(found);
            }
            return self.cache.front().map(|(_, image)| image);
        }
        if visible
            && item.source != Source::Received
            && self.jobs.len() < 2
            && !self.jobs.iter().any(|job| job.item == *item)
        {
            self.start(ctx, item, false);
        }
        None
    }

    pub fn card(&mut self, ui: &mut Ui, area: Rect, item: &Item) -> Option<bool> {
        let path = &item.path;
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let badge = match item.source {
            Source::Recording => None,
            Source::Received => Some("Received"),
            Source::Edit => Some("Edited"),
        };
        let loading = self.jobs.iter().any(|job| job.item == *item) || self.requests.contains(item);
        let image = self.get(ui.ctx(), item, ui.is_rect_visible(area));
        let hidden = image.is_none() && item.source == Source::Received && !loading;
        let hit = ui
            .interact(area, ui.id().with("cover"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!(
                "{}\n{:.1} MiB",
                path.display(),
                item.size as f64 / 1048576.
            ));
        let text = r(area.left(), area.bottom() + 4., area.width() - 40., 44.);
        let title = ui
            .interact(text, ui.id().with("title"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(path.display().to_string());
        hit.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                true,
                if hidden {
                    format!("Load thumbnail for {name}")
                } else {
                    format!("Preview {name}")
                },
            )
        });
        let hot = hit.hovered() || title.hovered() || hit.has_focus();
        let painter = ui.painter();
        if let Some(Some(poster)) = image {
            let ratio = area.aspect_ratio() / poster.image.aspect_ratio();
            let uv = vec2(ratio.min(1.), (1. / ratio).min(1.));
            egui::Image::new(&poster.image)
                .uv(Rect::from_center_size(pos2(0.5, 0.5), uv))
                .corner_radius(8)
                .paint_at(ui, area);
            if hot {
                painter.rect_filled(area, 8, Color32::from_black_alpha(46));
                painter.circle_filled(area.center(), 19., Color32::from_black_alpha(167));
                icon(
                    ui,
                    Glyph::Play,
                    area.center() + vec2(1., 0.),
                    18.,
                    Color32::WHITE,
                );
            }
            tag(ui, area, &poster.length, false);
        } else {
            painter.rect_filled(area, 8, PANEL);
            if hidden {
                icon(
                    ui,
                    Glyph::Shield,
                    area.center() - vec2(0., 9.),
                    21.,
                    SECONDARY,
                );
                center(
                    ui,
                    area.center() + vec2(0., 15.),
                    "Load thumbnail",
                    medium(13.),
                    if hot { ACCENT } else { FG },
                );
            } else if image.is_some() {
                center(
                    ui,
                    area.center(),
                    "Preview unavailable",
                    font(13.),
                    SECONDARY,
                );
            } else {
                ui.put(
                    Rect::from_center_size(area.center(), vec2(20., 20.)),
                    egui::Spinner::new().size(16.).color(QUIET),
                );
            }
        }
        if let Some(kind) = badge {
            tag(ui, area, kind, true);
        }
        ui.painter().rect_stroke(
            area,
            8,
            Stroke::new(
                if hot { 1.5 } else { hair(ui) },
                if hot {
                    ACCENT
                } else {
                    Color32::from_white_alpha(34)
                },
            ),
            egui::StrokeKind::Inside,
        );
        fonts::support(ui.ctx(), &name);
        let mut job = egui::text::LayoutJob::simple_singleline(
            name.into_owned(),
            strong(15.),
            if hot { ACCENT } else { FG },
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(text.width().max(1.));
        let galley = ui.painter().layout_job(job);
        ui.painter()
            .galley(snap(ui, pos2(text.left(), text.top() + 4.)), galley, FG);
        label(
            ui,
            text.left(),
            text.top() + 34.,
            age(item.modified),
            font(13.),
            QUIET,
        );
        let edit = r(area.right() - 34., area.bottom() + 7., 34., 34.);
        if mini(ui, edit, "Edit clip", Glyph::Edit) {
            return Some(true);
        }
        if title.clicked() || hit.clicked() && !hidden {
            return Some(false);
        }
        if hit.clicked() && hidden {
            self.requests.push_back(item.clone());
            ui.ctx().request_repaint();
        }
        None
    }
}

fn tag(ui: &Ui, area: Rect, text: &str, left: bool) {
    let g = ui
        .painter()
        .layout_no_wrap(text.into(), strong(12.), Color32::WHITE);
    let w = g.size().x + 12.;
    let tag = if left {
        r(area.left() + 7., area.top() + 7., w, 21.)
    } else {
        r(area.right() - 7. - w, area.bottom() - 28., w, 21.)
    };
    ui.painter()
        .rect_filled(tag, 5, Color32::from_black_alpha(186));
    ui.painter()
        .galley(snap(ui, tag.center() - g.size() / 2.), g, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opening_the_library_does_not_decode_a_received_clip() {
        let mut covers = Posters::default();
        let file = Item {
            path: "C:\\Inbox\\guest.mp4".into(),
            size: 1024,
            modified: std::time::UNIX_EPOCH,
            source: Source::Received,
        };
        assert!(covers.get(&Context::default(), &file, true).is_none());
        assert!(covers.jobs.is_empty());
        assert_eq!(stamp(62 * media::SECOND), "1:02");
        assert_eq!(stamp(3630 * media::SECOND), "1:00:30");
    }
}
