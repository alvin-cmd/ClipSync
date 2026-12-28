use super::*;

const POLICY: &str = include_str!("../../PRIVACY.md");
const GUIDELINES: &str = include_str!("../../CODE_OF_CONDUCT.md");

pub(super) fn modal(id: &str) -> egui::Modal {
    let id = Id::new(id);
    egui::Modal::new(id)
        .area(egui::Modal::default_area(id).fade_in(false))
        .frame(
            egui::Frame::NONE
                .fill(PANEL)
                .corner_radius(10)
                .stroke(Stroke::new(1.0_f32, OUTLINE))
                .inner_margin(22),
        )
        .backdrop_color(Color32::from_black_alpha(154))
}

fn width(ctx: &Context) -> f32 {
    (ctx.screen_rect().width() - 76.).clamp(280., 540.)
}

fn body(ui: &mut Ui, title: &str, text: &str) {
    ui.label(egui::RichText::new(title).font(strong(15.)).color(FG));
    ui.label(egui::RichText::new(text).font(font(14.)).color(SECONDARY));
    ui.add_space(9.);
}

impl ClipSync {
    fn open_policy(&mut self) {
        if let Some(viewer) = &self.viewer {
            viewer.pause();
        }
        self.policy_conduct = false;
        self.policy_error = false;
        self.policy_paused = self.session.as_ref().is_some_and(Session::armed);
        if self.policy_paused
            && let Some(session) = &self.session
        {
            session.set_armed(false);
            if let Some(tray) = &self.tray {
                tray.update("ClipSync • Paused");
            }
            self.message = Some((
                "Lobby paused while viewing help. Resume when ready.".into(),
                false,
            ));
        }
        self.policy_open = true;
    }

    pub(super) fn privacy_button(&mut self, ui: &mut Ui, y: f32) {
        let area = r(window::PRIVACY_LEFT, y - 15., window::PRIVACY_WIDTH, 30.);
        let hit = ui
            .interact(area, Id::new("privacy-help-button"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        hit.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Privacy & help")
        });
        let fill = tween(ui, hit.id, hit.hovered() || hit.has_focus());
        ui.painter()
            .rect_filled(rect(ui, area), 5, mix(BASE, HOVER, fill));
        label(
            ui,
            area.left() + 8.,
            y,
            "Privacy & help",
            medium(13.),
            mix(SECONDARY, FG, fill),
        );
        focus(ui, area, hit.has_focus());
        if hit.clicked() {
            self.open_policy();
        }
    }

    pub(super) fn consent_prompt(&mut self, ctx: &Context) {
        let hosting = self.consent.as_ref().is_some_and(Option::is_none);
        let response = modal("lobby-consent").show(ctx, |ui| {
            ui.set_width(width(ctx));
            ui.label(egui::RichText::new(if hosting { "Create a lobby safely" } else { "Join a lobby safely" })
                .font(strong(22.)).color(FG));
            ui.add_space(8.);
            ui.label(egui::RichText::new("Review what will be shared before connecting.")
                .font(font(14.)).color(SECONDARY));
            ui.add_space(10.);
            egui::ScrollArea::vertical()
                .id_salt("consent-details")
                .max_height((ctx.screen_rect().height() - 225.).clamp(110., 330.))
                .show(ui, |ui| {
                    body(ui, "People and network",
                        "Your nickname, recorder choice, status and temporary peer ID are visible to lobby members. Direct connections may reveal your public IP. Public lookup and relay services receive network information.");
                    if hosting {
                        body(ui, "Public lookup",
                            "Creating a lobby may publish a temporary lookup record for the short code. Anyone with the invite can try to join until you lock or end the lobby.");
                    }
                    body(ui, "Recording and sharing",
                        "Other players can trigger your configured recorder shortcut or OBS save. Clips stay local until you send them, unless you separately enable automatic sharing for this lobby. The host receives and forwards shared clips, including audio. Received files stay in your inbox.");
                    body(ui, "Stay in control",
                        "Join only people you trust. Pause or leave to stop new requests and transfers. Copies already sent cannot be recalled. Use Privacy & help to review the policy or report harmful content.");
                });
            ui.separator();
            ui.horizontal(|ui| {
                let cancel = ui.button("Cancel").clicked();
                if ui.button("Privacy & help").clicked() {
                    self.open_policy();
                }
                let accept = ui.add(egui::Button::new(
                    egui::RichText::new(if hosting { "Agree and create" } else { "Agree and join" })
                        .color(egui::Color32::BLACK).font(medium(14.)))
                    .fill(ACCENT));
                #[cfg(test)]
                { self.consent_button = Some(accept.rect); }
                (cancel, accept.clicked())
            }).inner
        });
        if response.inner.1 {
            if let Some(invite) = self.consent.take() {
                self.begin_connect(ctx, invite);
            }
            #[cfg(test)]
            {
                self.consent_button = None;
            }
        } else if response.inner.0 || response.should_close() {
            self.consent = None;
            #[cfg(test)]
            {
                self.consent_button = None;
            }
        }
    }

    pub(super) fn policy_prompt(&mut self, ctx: &Context) {
        let response = modal("privacy-help").show(ctx, |ui| {
            ui.set_width(width(ctx));
            ui.label(
                egui::RichText::new("Privacy & help")
                    .font(strong(22.))
                    .color(FG),
            );
            ui.add_space(8.);
            if self.policy_paused {
                ui.label(egui::RichText::new("Your lobby is paused. Resume it after closing help.")
                    .color(ACCENT));
            }
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.policy_conduct, false, "Privacy policy");
                ui.selectable_value(&mut self.policy_conduct, true, "Content guidelines");
            });
            ui.add_space(8.);
            egui::ScrollArea::vertical()
                .id_salt(("privacy-text", self.policy_conduct))
                .max_height((ctx.screen_rect().height() - 190.).clamp(110., 440.))
                .show(ui, |ui| {
                    let document = if self.policy_conduct { GUIDELINES } else { POLICY };
                    for line in document.lines().filter(|line| !line.trim().is_empty()) {
                        if let Some(title) = line.strip_prefix("## ") {
                            ui.add_space(8.);
                            ui.label(egui::RichText::new(title).font(strong(16.)).color(FG));
                        } else if !line.starts_with("# ") {
                            let line = line
                                .replace("[content guidelines](CODE_OF_CONDUCT.md)", "Content guidelines")
                                .replace("[clipsync.support@gmail.com](mailto:clipsync.support@gmail.com)", "clipsync.support@gmail.com")
                                .replace("[privacy policy](PRIVACY.md)", "privacy policy");
                            ui.label(egui::RichText::new(line).font(font(14.)).color(SECONDARY));
                        }
                    }
                });
            ui.separator();
            if self.policy_error {
                ui.label(egui::RichText::new("No mail app could be opened. Copy the email address to contact support.")
                    .color(ERROR));
            }
            ui.horizontal(|ui| {
                let close = ui.button("Close").clicked();
                if ui.button("Report content / support").clicked() {
                    self.policy_error = !open_report();
                }
                if ui.button("Copy email").clicked() {
                    ctx.copy_text("clipsync.support@gmail.com".into());
                }
                close
            })
            .inner
        });
        if response.inner || response.should_close() {
            self.policy_open = false;
            self.policy_paused = false;
            self.policy_error = false;
        }
    }
}

fn open_report() -> bool {
    #[cfg(test)]
    {
        true
    }
    #[cfg(not(test))]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        // SAFETY: all strings are static, NUL-terminated, and no user data is passed.
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                windows_sys::core::w!("open"),
                windows_sys::core::w!(
                    "mailto:clipsync.support@gmail.com?subject=ClipSync%20content%20report"
                ),
                std::ptr::null(),
                std::ptr::null(),
                1,
            )
        };
        result as isize > 32
    }
}
