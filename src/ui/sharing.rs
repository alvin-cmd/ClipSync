use super::*;
use crate::clips::{self, Clips};
use std::path::Path;

type Pick = mpsc::Receiver<Result<()>>;

#[derive(Default)]
pub(super) struct Panel {
    pub confirm: bool,
    picker: Option<(bool, Pick)>,
    error: Option<String>,
}

impl Panel {
    fn pick(&mut self, ctx: &Context, clips: &Clips, folder: bool) {
        self.error = None;
        let clips = clips.clone();
        self.picker = Some((
            folder,
            background::background(ctx, move || match clips::choose(folder)? {
                Some(path) if folder => clips.set_folder(Some(path)),
                Some(path) => clips.add(path),
                None => Ok(()),
            }),
        ));
    }

    fn result(&mut self, result: Result<()>) {
        self.error = result.err().map(|e| e.to_string());
    }

    fn poll(&mut self) {
        let Some((_, task)) = &self.picker else {
            return;
        };
        let res = match task.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err(anyhow::anyhow!("Couldn’t open the file picker."))
            }
            Ok(result) => result,
        };
        self.result(res);
        self.picker = None;
    }
}

pub(super) fn clipped(ui: &Ui, x: f32, y: f32, width: f32, text: String) {
    fonts::support(ui.ctx(), &text);
    let mut job = egui::text::LayoutJob::simple_singleline(text, font(14.), SECONDARY);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let g = ui.painter().layout_job(job);
    ui.painter()
        .galley(snap(ui, pos2(x, y - g.size().y / 2.)), g, SECONDARY);
}

pub(super) fn folder_path(ui: &Ui, path: &Path, x: f32, cy: f32, width: f32) {
    let full = path.display().to_string();
    let fits = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.into(), font(14.), SECONDARY)
            .size()
            .x
            <= width
    };
    let mut shown = full.clone();
    if !fits(&full)
        && let Some(name) = path.file_name()
    {
        shown = format!("…\\{}", name.to_string_lossy());
        if let Some(parent) = path.parent().and_then(Path::file_name) {
            let pair = format!(
                "…\\{}\\{}",
                parent.to_string_lossy(),
                name.to_string_lossy()
            );
            if fits(&pair) {
                shown = pair;
            }
        }
    }
    if shown != full {
        ui.interact(
            r(x, cy - 13., width, 26.),
            ui.id().with("shared-folder"),
            Sense::hover(),
        )
        .on_hover_text(full);
    }
    clipped(ui, x, cy, width, shown);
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
        panel.poll();
        let view = clips.view();
        let selecting = panel.picker.is_some();
        let can_auto = self.settings.recorder == Some(Recorder::Obs);
        if can_auto
            && self.ask_auto
            && view.folder.is_some()
            && room.members.len() > 1
            && armed
            && !selecting
        {
            panel.confirm = true;
            self.ask_auto = false;
        }
        let names = room
            .members
            .iter()
            .filter(|p| p.slot != room.me)
            .map(|p| format!("#{} {}", p.slot, p.name))
            .collect::<Vec<_>>()
            .join(", ");
        let picking = selecting.then_some("Finish choosing a file or folder first.");
        // A release on a different file or roster is not the press the
        // player made. Include authenticated peers in consent widget IDs.
        let audience_id = room
            .members
            .iter()
            .fold(egui::Id::new("recipients"), |id, m| {
                id.with((m.slot, &m.peer))
            });
        let sending = view
            .sending
            .then_some("Wait for the current transfer to finish.");
        let blocked = if !armed {
            Some("Resume clipping in the lobby first.")
        } else if names.is_empty() {
            Some("Invite a friend to the lobby first.")
        } else {
            sending
        };
        let x = b.left();
        let w = b.width();
        let right = b.right();
        let compact = w < 720.;
        let top = b.top() + 38.;
        heading(ui, x, top, "Clip sharing", 30.);
        let inbox = if view.received == 0 {
            "Open inbox".to_owned()
        } else {
            format!("Inbox ({})", view.received)
        };
        if style::action(
            ui,
            r(right - 140., top - 19., 140., 38.),
            &inbox,
            Normal,
            Some(Glyph::Folder),
        ) {
            panel.result(clips::inbox().and_then(|path| clips::open(&path)));
        }
        let audience = if names.is_empty() {
            "Waiting for friends to join.".into()
        } else {
            format!("Recipients ({})  ·  {names}", room.members.len() - 1)
        };
        // All recipients must stay visible, even with seven long names.
        let names_height = paragraph(ui, x, top + 30., w, &audience, SECONDARY);
        let y = top + (names_height + 52.).max(92.);
        let section_h = if compact { 210. } else { 156. };
        frame(ui, r(x, y, w, section_h), PANEL, EDGE);
        let left = x + 22.;
        let mode = if panel.confirm {
            "Share new clips automatically?"
        } else if !armed {
            "Sharing paused"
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
            "Send new replays reported by OBS in this folder, including audio, to these players. Use a dedicated folder."
        } else if !armed {
            "Resume clipping in the lobby to send or receive clips."
        } else if view.automatic {
            "OBS sends full clips without review. Switch to manual to preview and edit before sharing."
        } else if !can_auto {
            "Shortcuts can’t confirm which file was saved. Review each clip before sending. Automatic sharing requires OBS."
        } else if view.folder.is_some() {
            "Review new clips from this folder before sharing them."
        } else {
            "Review every clip before it goes to the lobby. Automatic sharing requires a dedicated recorder folder."
        };
        paragraph(ui, left, y + 49., w - 44., help, SECONDARY);
        let row = y + section_h - 58.;
        let confirming = panel.confirm;
        if confirming {
            if button(ui, r(left, row, 98., 38.), "Cancel", Normal) {
                panel.confirm = false;
            }
            let enable = ui
                .push_id((audience_id, &view.folder), |ui| {
                    style::action_hint(
                        ui,
                        r(right - 238., row, 216., 38.),
                        "Enable for this lobby",
                        if blocked.is_none() && can_auto && !selecting && view.folder.is_some() {
                            Primary
                        } else {
                            Disabled
                        },
                        None,
                        blocked.unwrap_or_default(),
                    )
                })
                .inner;
            if enable {
                panel.result(clips.automatic(true, &room.members));
                panel.confirm = false;
            }
        } else {
            let has_folder = view.folder.is_some();
            if style::action_hint(
                ui,
                r(left, row, 146., 38.),
                if has_folder {
                    "Change folder"
                } else {
                    "Choose folder"
                },
                if selecting { Disabled } else { Normal },
                None,
                picking.unwrap_or_default(),
            ) {
                self.ask_auto = false;
                panel.pick(ui.ctx(), &clips, true);
            }
            let mode_label = if view.automatic {
                "Switch to manual"
            } else {
                "Switch to automatic…"
            };
            let unavailable = if view.automatic {
                picking
            } else if !can_auto {
                Some("Automatic sharing requires OBS.")
            } else {
                picking.or(blocked)
            };
            if style::action_hint(
                ui,
                r(right - 200., row, 178., 38.),
                mode_label,
                if unavailable.is_some() {
                    Disabled
                } else {
                    Normal
                },
                None,
                unavailable.unwrap_or_default(),
            ) {
                self.ask_auto = false;
                if view.automatic {
                    panel.result(clips.automatic(false, &room.members));
                } else if !has_folder {
                    self.ask_auto = true;
                    panel.pick(ui.ctx(), &clips, true);
                } else {
                    panel.error = None;
                    panel.confirm = true;
                }
            }
            if has_folder
                && !selecting
                && mini(
                    ui,
                    r(left + 151., row, 36., 38.),
                    "Stop watching this folder",
                    Glyph::Close,
                )
            {
                panel.result(clips.set_folder(None));
            }
        }
        if let Some(folder) = &view.folder {
            let (fx, fy, fw) = if compact {
                (left, row - 28., w - 44.)
            } else if confirming {
                (left + 120., row + 19., w - 402.)
            } else {
                (left + 200., row + 19., w - 438.)
            };
            folder_path(ui, folder, fx, fy, fw);
        }
        let y = row + 76.;
        let height = if compact { 172. } else { 148. };
        frame(ui, r(x, y, w, height), PANEL, EDGE);
        let controls = y + height - 60.;
        // The queue head is the next clip for review, never the active transfer.
        let title = if view.queued > 0 {
            format!("Review clip  ·  {} pending", view.queued)
        } else if view.sending {
            "Sending clip…".to_owned()
        } else {
            "No clips to review".to_owned()
        };
        let stacked = compact && view.next.is_some();
        label(
            ui,
            left,
            y + if stacked { 38. } else { 30. },
            title,
            strong(17.),
            FG,
        );
        let choose = if panel.picker.as_ref().is_some_and(|(folder, _)| !folder) {
            "Choosing…"
        } else {
            "Choose clip"
        };
        let choose_area = if stacked {
            r(right - 168., y + 18., 146., 40.)
        } else {
            r(left, controls, 146., 40.)
        };
        let busy = picking
            .or(confirming.then_some("Finish reviewing automatic sharing first."))
            .or(sending);
        if style::action_hint(
            ui,
            choose_area,
            choose,
            if busy.is_some() { Disabled } else { Normal },
            Some(Glyph::Plus),
            busy.unwrap_or_default(),
        ) {
            panel.pick(ui.ctx(), &clips, false);
        }
        if let Some((path, size, id)) = &view.next {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let cy = y + if stacked { 81. } else { 61. };
            clipped(
                ui,
                left,
                cy,
                w - 44.,
                format!("{:.1} MiB   ·   {name}", *size as f64 / (1024. * 1024.)),
            );
            ui.interact(
                r(left, cy - 13., w - 44., 26.),
                ui.id().with("clip-path"),
                Sense::hover(),
            )
            .on_hover_text(path.display().to_string());
            let mut preview = None;
            ui.push_id((audience_id, id), |ui| {
                if style::action(
                    ui,
                    r(right - 382., controls, 84., 40.),
                    "Edit",
                    Text,
                    Some(Glyph::Edit),
                ) {
                    preview = Some(true);
                }
                if button(
                    ui,
                    r(right - 292., controls, 115., 40.),
                    "Keep local",
                    Normal,
                ) {
                    panel.result(clips.skip(*id));
                }
                if style::action_hint(
                    ui,
                    r(right - 167., controls, 145., 40.),
                    "Review clip",
                    if picking.is_none() && !confirming {
                        Primary
                    } else {
                        Disabled
                    },
                    Some(Glyph::Play),
                    "Finish the current action first.",
                ) {
                    preview = Some(false);
                }
            });
            if let Some(edit) = preview
                && !selecting
                && !confirming
            {
                match clips.preview(*id) {
                    Ok(clip) => {
                        self.open_viewer(ui.ctx(), clip, edit);
                        return;
                    }
                    Err(e) => panel.error = Some(e.to_string()),
                }
            }
        } else {
            paragraph(
                ui,
                left,
                y + 49.,
                w - 44.,
                if view.sending {
                    "Keep the lobby open until the transfer finishes."
                } else {
                    "MP4, MOV, WebM or MKV up to 512 MiB. Export in-app clips first."
                },
                SECONDARY,
            );
        }
        let message_height = if let Some(err) = &panel.error {
            paragraph(ui, x, y + height + 13., w, err, ERROR)
        } else if let Some((bytes, total)) = view.progress {
            let status = if bytes >= total {
                "Upload queued. Waiting for delivery confirmation…".into()
            } else {
                format!("Uploading… {}%", 100 * bytes / total)
            };
            paragraph(ui, x, y + height + 13., w, &status, SECONDARY)
        } else if view.sending && view.next.is_some() {
            paragraph(
                ui,
                x,
                y + height + 13.,
                w,
                "Another clip is being sent…",
                SECONDARY,
            )
        } else if !view.message.is_empty() && armed && !view.sending {
            paragraph(ui, x, y + height + 13., w, &view.message, SECONDARY)
        } else {
            0.
        };
        let message_height = if view.last_delivery.is_empty() {
            message_height
        } else {
            let offset = if message_height > 0. {
                message_height + 5.
            } else {
                0.
            };
            offset
                + paragraph(
                    ui,
                    x,
                    y + height + 13. + offset,
                    w,
                    &view.last_delivery,
                    SECONDARY,
                )
        };
        let fy = (b.bottom() - 84.).max(y + height + 25. + message_height);
        ui.expand_to_include_rect(r(x, fy, w, 84.));
        line(ui, x, right, fy);
        let back = style::action(
            ui,
            r(x - 10., fy + 20., 158., 44.),
            "Back to lobby",
            Text,
            Some(Glyph::Left),
        );
        label(
            ui,
            x + 173.,
            fy + 42.,
            if compact {
                "The host forwards shared clips."
            } else {
                "The host forwards clips to the other players."
            },
            font(14.),
            QUIET,
        );
        if back || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            panel.confirm = false;
            self.go(Page::Room);
        }
    }
}
