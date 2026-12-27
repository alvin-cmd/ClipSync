use super::*;

pub(super) struct Indicator {
    pub label: &'static str,
    pub help: &'static str,
    dot: Color32,
}

impl Indicator {
    fn new(app: Recorder, process: Status, replay: Option<bool>) -> Self {
        Self::from_report(Report::new(app, process, replay))
    }

    pub(super) fn from_report(report: Report) -> Self {
        let (label, dot, help) = match report.activity {
            Activity::Paused => (
                "Paused",
                QUIET,
                "ClipSync is paused on this PC. Group requests will be skipped.",
            ),
            Activity::Unknown if report.app == Recorder::Other => (
                "Custom shortcut",
                QUIET,
                "ClipSync can’t verify clipping for custom shortcuts.",
            ),
            Activity::Unknown => (
                "Unverified",
                QUIET,
                "No recent recording status is available.",
            ),
            Activity::Missing => (
                "Not detected",
                QUIET,
                "The selected recorder was not detected.",
            ),
            Activity::Installed => (
                "Installed",
                QUIET,
                "The recorder is installed but isn’t running.",
            ),
            Activity::Ready => ("Ready", GREEN, "OBS reports that Replay Buffer is active."),
            Activity::Disabled => (
                "Clipping disabled",
                ACCENT,
                "OBS reports that Replay Buffer is off.",
            ),
            Activity::Running => (
                "App running",
                Color32::from_rgb(233, 190, 83),
                if report.app == Recorder::Discord {
                    "Discord is running. ClipSync can’t verify whether Discord Clips is enabled."
                } else if report.app == Recorder::Obs {
                    "OBS is running. ClipSync couldn’t verify the replay buffer."
                } else {
                    "ClipSync detected the app. Clipping hasn’t been verified."
                },
            ),
        };
        Self { label, dot, help }
    }
    pub(super) fn tooltip(&self, hit: &egui::Response) {
        let mut tip = egui::Tooltip::for_enabled(hit).width(290.).gap(7.);
        // Keep help outside the tile grid and above the shortcut list.
        if hit.rect.center().y < hit.ctx.screen_rect().height() * 0.62 {
            tip.popup = tip.popup.align(egui::emath::RectAlign::TOP);
        }
        tip.show(|ui| {
            ui.label(self.help);
        });
    }

    pub(super) fn explain(&self, ui: &Ui, zone: Rect) {
        self.tooltip(&ui.interact(
            zone,
            ui.id().with(("recording-help", self.label)),
            Sense::hover(),
        ));
    }
    pub fn draw(&self, ui: &Ui, x: f32, y: f32, fg: Color32) {
        ui.painter()
            .circle_filled(snap(ui, pos2(x + 3., y)), 3.2, self.dot);
        label(ui, x + 13., y, self.label, font(13.), fg);
    }
}

impl ClipSync {
    pub(super) fn report(&self, app: Recorder, armed: bool) -> Report {
        if !armed || self.discovery.failed {
            return Report {
                app,
                activity: if armed {
                    Activity::Unknown
                } else {
                    Activity::Paused
                },
            };
        }
        Report::new(
            app,
            self.detected[app as usize],
            self.replay.as_ref().and_then(|r| r.active()),
        )
    }

    pub(super) fn indicator(&self, app: Recorder) -> Indicator {
        if self.discovery.failed && app != Recorder::Other {
            return Indicator {
                label: "Scan failed",
                dot: QUIET,
                help: "Scan again to check the recorder.",
            };
        }
        let current = self.active_profile();
        let same_buffer = current.obs_port == self.settings.obs_port
            && current.password == self.settings.password;
        let replay = if self.session.is_none() || same_buffer {
            self.replay.as_ref().and_then(|r| r.active())
        } else {
            None
        };
        Indicator::new(app, self.detected[app as usize], replay)
    }
}

#[test]
fn process_detection_is_never_proof_of_clipping() {
    for app in APPS {
        for process in [Status::Missing, Status::Installed, Status::Running] {
            for active in [Some(true), None, Some(false)] {
                let indicator = Indicator::new(app, process, active);
                let verified = app == Recorder::Obs && process == Status::Running;
                assert_eq!(indicator.dot == GREEN, verified && active == Some(true));
                assert_eq!(
                    indicator.label == "Clipping disabled",
                    verified && active == Some(false)
                );
                if app != Recorder::Other
                    && process == Status::Running
                    && (!verified || active.is_none())
                {
                    assert_eq!(indicator.label, "App running");
                }
            }
        }
    }
}
