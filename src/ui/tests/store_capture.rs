//! Native Store screenshots from the actual application UI. All peers use
//! the test-only loopback discovery and no real recorder or hotkey is used.
//! Run the ignored test alone on an unlocked Windows desktop.
use super::super::*;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use winit::platform::windows::EventLoopBuilderExtWindows;

struct Capture {
    app: ClipSync,
    stage: usize,
    since: Instant,
    requested: bool,
    guests: Vec<Session>,
    joining: bool,
    _fixture: tempfile::TempDir,
    output: PathBuf,
}

impl Capture {
    fn new(ctx: &Context) -> Self {
        let mut settings = Settings {
            player: "Nova".into(),
            ..Default::default()
        };
        settings.select(Recorder::Obs);
        let mut detected = [Status::Running; 6];
        detected[Recorder::Other as usize] = Status::Missing;
        let mut app = ClipSync::init(ctx, settings, detected);
        app.page = Page::Choose;
        app.first_run = true;
        app.film = art::Timeline::preload();
        let output = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("store/listing/images");
        std::fs::create_dir_all(&output).unwrap();
        Self {
            app,
            stage: 0,
            since: Instant::now(),
            requested: false,
            guests: Vec::new(),
            joining: false,
            _fixture: tempfile::tempdir().unwrap(),
            output,
        }
    }

    fn advance(&mut self, stage: usize) {
        self.stage = stage;
        self.since = Instant::now();
        self.requested = false;
    }

    fn lobby(&mut self, ctx: &Context) {
        if self.app.session.is_none() {
            let session = Session::start(ctx, self.app.settings.clone(), None).unwrap();
            self.app.session = Some(session);
            self.app.go(Page::Connecting);
            return;
        }
        let Some(room) = &self.app.room else {
            return;
        };
        if self.guests.len() < 3 && !self.joining {
            let names = ["Rowan", "Vale", "Echo"];
            let recorders = [Recorder::Medal, Recorder::Nvidia, Recorder::Discord];
            let i = self.guests.len();
            let mut profile = Settings {
                player: names[i].into(),
                ..Default::default()
            };
            profile.select(recorders[i]);
            profile.key = "Alt+F8".into();
            let guest = Session::start(ctx, profile, Some(room.invite.clone())).unwrap();
            guest.reports.set(Report {
                app: recorders[i],
                activity: Activity::Running,
            });
            self.guests.push(guest);
            self.joining = true;
        }
        if self.joining {
            let guest = self.guests.last().unwrap();
            while let Some(update) = guest.next_update() {
                match update {
                    Update::Joined(_) => self.joining = false,
                    Update::Closed(reason) => panic!("Fixture guest disconnected: {reason}"),
                    _ => {}
                }
            }
        }
        if self.guests.len() == 3 && !self.joining && room.members.len() == 4 {
            // Give the real status exchange time to populate the player rows.
            if self.since.elapsed() > Duration::from_secs(8) {
                self.advance(4);
            }
        } else {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }
}

impl eframe::App for Capture {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        // Keep the UI at the normal 1024×636 layout while rendering more
        // physical pixels for the Store's minimum 1366×768 desktop image.
        ctx.set_zoom_factor(4. / 3.);
        ctx.style_mut(|s| s.animation_time = 0.);
        // The live cursor may be over the test window. Avoid capturing tooltips
        // and hover highlights in Store screenshots.
        ctx.input_mut(|i| i.pointer = Default::default());
        assert!(
            self.since.elapsed() < Duration::from_secs(45),
            "Capture timed out at {}",
            self.stage
        );
        let screenshot = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = screenshot {
            let name = match self.stage {
                0 => "03-recorder.png",
                1 => "04-home.png",
                4 => "01-lobby.png",
                5 => "02-sharing.png",
                _ => panic!("Unexpected screenshot"),
            };
            let rgba: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
            assert!(image.size[0] >= 1366 && image.size[1] >= 768);
            image::save_buffer(
                self.output.join(name),
                &rgba,
                image.size[0] as u32,
                image.size[1] as u32,
                image::ColorType::Rgba8,
            )
            .unwrap();
            match self.stage {
                0 => {
                    self.app.first_run = false;
                    self.app.go(Page::Home);
                    self.advance(1);
                }
                1 => self.advance(2),
                4 => {
                    let file = self._fixture.path().join("Arena replay.mp4");
                    let mut data = vec![0u8; 2_500_000];
                    data[..4].copy_from_slice(&16u32.to_be_bytes());
                    data[4..8].copy_from_slice(b"ftyp");
                    data[8..12].copy_from_slice(b"isom");
                    std::fs::write(&file, data).unwrap();
                    self.app.session.as_ref().unwrap().clips.add(file).unwrap();
                    self.app.go(Page::Clips);
                    self.advance(5);
                }
                5 => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                _ => unreachable!(),
            }
        }
        self.app.draw(ctx);
        match self.stage {
            2 => self.lobby(ctx),
            0 | 1 | 4 | 5
                if !self.requested && self.since.elapsed() > Duration::from_millis(900) =>
            {
                self.requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            _ => {}
        }
        ctx.request_repaint_after(Duration::from_millis(25));
    }
}

#[test]
#[ignore = "Opens a native window and writes Store listing screenshots"]
fn capture_store_listing() {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1366., 850.])
            .with_decorations(false),
        event_loop_builder: Some(Box::new(|builder| {
            builder.with_any_thread(true);
        })),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "ClipSync Store capture",
        options,
        Box::new(|cc| Ok(Box::new(Capture::new(&cc.egui_ctx)))),
    )
    .unwrap();
}
