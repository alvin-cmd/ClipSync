use super::*;
use crate::clips::{self, Clips};
use std::path::PathBuf;

type Pick = mpsc::Receiver<Result<Option<PathBuf>>>;

#[derive(Default)]
pub(super) struct Panel {
    pub confirm: bool,
    picker: Option<(bool, Pick)>,
    error: Option<String>,
}

impl Panel {
    fn pick(&mut self, ctx: &Context, folder: bool) {
        self.error = None;
        self.picker = Some((
            folder,
            background::background(ctx, move || clips::choose(folder)),
        ));
    }

    fn result(&mut self, result: Result<()>) {
        self.error = result.err().map(|e| e.to_string());
    }

    fn poll(&mut self, clips: &Clips) {
        let Some((folder, task)) = &self.picker else {
            return;
        };
        let res = match task.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err(anyhow::anyhow!("Couldn’t open the file picker."))
            }
            Ok(Ok(Some(path))) if *folder => clips.set_folder(Some(path)),
            Ok(Ok(Some(path))) => clips.add(path),
            Ok(Ok(None)) => Ok(()),
            Ok(Err(e)) => Err(e),
        };
        self.result(res);
        self.picker = None;
    }
}

pub(super) fn clipped(ui: &Ui, x: f32, y: f32, width: f32, text: String) {
    let mut job = egui::text::LayoutJob::simple_singleline(text, font(14.), SECONDARY);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let g = ui.painter().layout_job(job);
    ui.painter()
        .galley(snap(ui, pos2(x, y - g.size().y / 2.)), g, SECONDARY);
}

impl ClipSync {
    pub(super) fn clip_panel(&mut self, ui: &mut Ui, b: Rect) {
        let Some(room) = self.room.as_ref() else {
            return;
        };
        let clips = self
            .session
            .as_ref()
            .map(|s| s.clips.clone())
            .unwrap_or_default();
        let armed = self.session.as_ref().is_some_and(Session::armed);
        let panel = &mut self.sharing;
        panel.poll(&clips);
        let view = clips.view();
        if self.ask_auto && view.folder.is_some() && room.members.len() > 1 && armed {
            panel.confirm = true;
            self.ask_auto = false;
        }
        let names = room
            .members
            .iter()
            .filter(|p| p.slot != room.me)
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let ready = armed && !names.is_empty() && !view.sending;
        let x = b.left();
        let w = b.width();
        let right = b.right();
        let compact = w < 720.;
        let top = b.top() + 38.;
        let selecting = panel.picker.is_some();
        heading(ui, x, top, "Clip sharing", 30.);
        let inbox = if view.received == 0 {
            "Open inbox".to_owned()
        } else {
            format!("Inbox ({})", view.received)
        };
        if button(ui, r(right - 140., top - 19., 140., 38.), &inbox, Normal) {
            panel.result(clips::inbox().and_then(|path| clips::open(&path)));
        }
        let audience = if names.is_empty() {
            "Waiting for friends to join.".into()
        } else {
            format!("Sharing with {names}")
        };
        // All recipients must stay visible, even with seven long names.
        let names_height = paragraph(ui, x, top + 30., w, &audience, SECONDARY);
        let y = top + (names_height + 52.).max(92.);
        let section_h = if compact { 210. } else { 156. };
        frame(ui, r(x, y, w, section_h), PANEL, EDGE);
        let left = x + 22.;
        let mode = if panel.confirm {
            "Share new clips automatically?"
        } else if view.automatic {
            "Automatic sharing"
        } else {
            "Manual sharing"
        };
        label(
            ui,
            left,
            y + 30.,
            mode,
            strong(17.),
            if view.automatic { ACCENT } else { FG },
        );
        let help = if panel.confirm {
            "Any new video in this folder right after a request could be sent to these players. Use a dedicated clips folder."
        } else if view.automatic {
            "New clips go to the current players. A player change or pause turns this off."
        } else if view.folder.is_some() {
            "Review new clips from this folder before sending them to everyone."
        } else {
            "Review every clip before it goes to the lobby. Automatic sharing requires a dedicated recorder folder."
        };
        paragraph(ui, left, y + 49., w - 44., help, SECONDARY);
        let row = y + section_h - 58.;
        if panel.confirm {
            if button(ui, r(left, row, 98., 38.), "Cancel", Normal) {
                panel.confirm = false;
            }
            if button(
                ui,
                r(right - 238., row, 216., 38.),
                "Enable for this lobby",
                if ready { Primary } else { Disabled },
            ) {
                panel.result(clips.automatic(true, &room.members));
                panel.confirm = false;
            }
        } else {
            let has_folder = view.folder.is_some();
            if button(
                ui,
                r(left, row, 146., 38.),
                if has_folder {
                    "Change folder"
                } else {
                    "Choose folder"
                },
                if selecting { Disabled } else { Normal },
            ) {
                panel.pick(ui.ctx(), true);
            }
            let mode_label = if view.automatic {
                "Switch to manual"
            } else {
                "Automatic…"
            };
            if button(
                ui,
                r(right - 200., row, 178., 38.),
                mode_label,
                if selecting { Disabled } else { Normal },
            ) {
                self.ask_auto = false;
                if view.automatic {
                    panel.result(clips.automatic(false, &room.members));
                } else if !armed {
                    panel.error =
                        Some("Resume clipping before turning on automatic sharing.".into());
                } else if names.is_empty() {
                    panel.error =
                        Some("Invite a friend first so you can confirm the recipients.".into());
                } else if !has_folder {
                    self.ask_auto = true;
                    panel.pick(ui.ctx(), true);
                } else {
                    panel.error = None;
                    panel.confirm = true;
                }
            }
            if let Some(folder) = &view.folder {
                if mini(
                    ui,
                    r(left + 151., row, 36., 38.),
                    "Stop watching this folder",
                    Glyph::Close,
                ) {
                    panel.result(clips.set_folder(None));
                }
                let (fx, fy, fw) = if compact {
                    (left, row - 28., w - 44.)
                } else {
                    (left + 200., row + 19., w - 438.)
                };
                clipped(ui, fx, fy, fw, folder.display().to_string());
            }
        }
        let y = row + 76.;
        let height = if compact { 198. } else { 148. };
        frame(ui, r(x, y, w, height), PANEL, EDGE);
        let controls = y + height - 60.;
        let title = if view.sending {
            "Sending clip…".to_owned()
        } else if view.queued > 0 {
            format!("Review clip  ·  {} pending", view.queued)
        } else {
            "No clips to review".to_owned()
        };
        label(ui, left, y + 31., title, strong(17.), FG);
        let choose = if selecting {
            "Choosing…"
        } else {
            "Choose clip"
        };
        if style::action(
            ui,
            r(left, controls, 146., 40.),
            choose,
            if selecting || panel.confirm || view.sending {
                Disabled
            } else {
                Normal
            },
            Some(Glyph::Plus),
        ) {
            panel.pick(ui.ctx(), false);
        }
        if let Some((path, size)) = &view.next {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            clipped(
                ui,
                left,
                y + 61.,
                w - 44.,
                format!("{:.1} MB   ·   {name}", *size as f64 / 1e6),
            );
            let (ax, ay) = if compact {
                (left, controls - 48.)
            } else {
                (right - 407., controls)
            };
            if style::action(ui, r(ax, ay, 110., 40.), "Preview", Text, Some(Glyph::Play)) {
                panel.result(clips::open(path));
            }
            if button(ui, r(ax + 115., ay, 115., 40.), "Keep local", Normal) {
                clips.skip();
                panel.error = None;
            }
            if button(
                ui,
                r(ax + 240., ay, 145., 40.),
                "Send to all",
                if ready && !panel.confirm {
                    Primary
                } else {
                    Disabled
                },
            ) {
                panel.result(clips.send(&room.members));
            }
        } else {
            paragraph(
                ui,
                left,
                y + 49.,
                w - 44.,
                "MP4, MOV, WebM or MKV up to 512 MB. Export in-app clips first.",
                SECONDARY,
            );
        }
        let message_height = if let Some(err) = &panel.error {
            paragraph(ui, x, y + height + 13., w, err, ERROR)
        } else if !view.message.is_empty() {
            paragraph(ui, x, y + height + 13., w, &view.message, SECONDARY)
        } else {
            0.
        };
        let fy = (b.bottom() - 76.).max(y + height + 25. + message_height);
        ui.expand_to_include_rect(r(x, fy, w, 76.));
        line(ui, x, right, fy);
        let back = style::action(
            ui,
            r(x - 10., fy + 16., 158., 42.),
            "Back to lobby",
            Text,
            Some(Glyph::Left),
        );
        paragraph(
            ui,
            x + 173.,
            fy + if compact { 15. } else { 26. },
            w - 173.,
            "The host forwards clips to the players listed above.",
            QUIET,
        );
        if back || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            panel.confirm = false;
            self.go(Page::Room);
        }
    }
}
