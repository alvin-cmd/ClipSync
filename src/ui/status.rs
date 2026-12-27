use super::*;

pub(super) struct Indicator {
    pub label: &'static str,
    pub help: &'static str,
    dot: Color32,
}

impl Indicator {
    fn new(app: Recorder, process: Status, replay: Option<bool>) -> Self {
        let (label, dot, help) = match (app, process, replay) {
            (Recorder::Other, _, _) => (
                "Other recorders",
                QUIET,
                "Use Test clip in setup to check your recorder.",
            ),
            (_, Status::Missing, _) => (
                "Not detected",
                QUIET,
                "Start the recorder, then scan again.",
            ),
            (_, Status::Installed, _) => {
                ("Installed", QUIET, "Open the recorder and enable clipping.")
            }
            (Recorder::Obs, Status::Running, Some(true)) => {
                ("Ready", GREEN, "OBS reports that Replay Buffer is active.")
            }
            (Recorder::Obs, Status::Running, Some(false)) => {
                ("Clipping disabled", ACCENT, "Start Replay Buffer in OBS.")
            }
            (_, Status::Running, _) => (
                "App running",
                Color32::from_rgb(233, 190, 83),
                "Clipping is unverified. Use Test clip in setup and check your clips.",
            ),
        };
        Self { label, dot, help }
    }

    pub fn draw(&self, ui: &Ui, x: f32, y: f32, fg: Color32) {
        ui.painter()
            .circle_filled(snap(ui, pos2(x + 3., y)), 3.2, self.dot);
        label(ui, x + 13., y, self.label, font(13.), fg);
    }
}

impl ClipSync {
    pub(super) fn indicator(&self, app: Recorder) -> Indicator {
        if self.discovery.failed && app != Recorder::Other {
            return Indicator {
                label: "Scan failed",
                dot: QUIET,
                help: "Scan again to check the recorder.",
            };
        }
        Indicator::new(
            app,
            self.detected[app as usize],
            self.replay.as_ref().and_then(|r| r.active()),
        )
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
