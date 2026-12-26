use super::*;
use egui::{Event as Input, Key, Modifiers, PointerButton, RawInput};

struct Preview {
    app: ClipSync,
    ctx: Context,
}

impl Preview {
    fn with(settings: Settings) -> Self {
        let ctx = Context::default();
        let mut found = [Status::Missing; 6];
        found[0] = Status::Running;
        found[1] = Status::Running;
        let mut view = Preview {
            app: ClipSync::init(&ctx, settings, found),
            ctx,
        };
        view.frame(vec![]);
        view.frame(vec![]);
        view
    }

    fn frame(&mut self, events: Vec<Input>) {
        let input = RawInput {
            screen_rect: Some(r(0., 0., WINDOW[0], WINDOW[1])),
            events,
            ..Default::default()
        };
        let _ = self.ctx.run(input, |ctx| self.app.draw(ctx));
    }

    fn click(&mut self, x: f32, y: f32) {
        let pos = pos2(x, y);
        for pressed in [true, false] {
            self.frame(vec![
                Input::PointerMoved(pos),
                Input::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
        self.frame(vec![]);
    }

    fn press(&mut self, key: Key) {
        for pressed in [true, false] {
            self.frame(vec![Input::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
        }
    }
}

#[test]
fn choose_a_recorder_edit_and_cancel_test() {
    let mut view = Preview::with(Settings::default());
    assert_eq!(view.app.settings.recorder, None);
    view.click(910., 592.);
    assert_eq!(view.app.page, Page::Choose);
    view.click(510., 355.);
    assert_eq!(view.app.settings.recorder, Some(Recorder::Discord));
    view.click(910., 592.);
    assert_eq!(view.app.page, Page::Setup);
    view.click(504., 218.);
    view.frame(vec![Input::Text("Ctrl+F7".into())]);
    view.press(Key::Enter);
    assert_eq!(view.app.settings.key, "Ctrl+F7");
    view.click(532., 316.);
    view.press(Key::F10);
    assert_eq!(view.app.settings.group, "F10");
    view.click(474., 388.);
    assert!(view.app.countdown.is_some());
    view.click(474., 388.);
    assert!(view.app.countdown.is_none() && view.app.testing.is_none());
    view.click(74., 592.);
    assert_eq!(view.app.page, Page::Choose);
}
#[test]
fn segmented_input_and_settings_cancel() {
    let mut cfg = Settings::default();
    cfg.select(Recorder::Medal);
    cfg.key = "Shift+F8".into();
    let mut view = Preview::with(cfg);
    view.click(576., 218.);
    view.frame(vec![Input::Text("Sunny".into())]);
    assert_eq!(view.app.settings.player, "Sunny");
    view.click(451., 432.);
    view.frame(vec![Input::Paste(
        "https://example.test/join/k7m-2qx".into(),
    )]);
    assert_eq!(view.app.invite.value().as_deref(), Some("K7M-2QX"));
    view.press(Key::ArrowLeft);
    view.frame(vec![Input::Text("9".into())]);
    assert_eq!(view.app.invite.value().as_deref(), Some("K7M-2Q9"));
    view.press(Key::Backspace);
    assert!(view.app.invite.value().is_none());
    view.frame(vec![Input::Paste("k7M  2Qx".into())]);
    assert_eq!(view.app.invite.value().as_deref(), Some("K7M-2QX"));
    view.click(407., 205.);
    assert_eq!(view.app.page, Page::Choose);
    view.click(100., 355.);
    assert_eq!(view.app.settings.recorder, Some(Recorder::Nvidia));
    view.click(84., 592.);
    assert_eq!(view.app.page, Page::Home);
    assert_eq!(view.app.settings.key, "Shift+F8");
}
#[test]
fn keyboard_can_pick_a_recorder() {
    let mut view = Preview::with(Settings::default());
    view.press(Key::Tab);
    view.press(Key::Tab);
    view.press(Key::Tab);
    view.press(Key::Tab);
    view.press(Key::Tab);
    view.press(Key::Tab);
    view.press(Key::Enter);
    assert!(view.app.settings.recorder.is_some());
}
#[test]
fn all_pages_survive_resize_and_dpi_changes() {
    let mut settings = Settings::default();
    settings.select(Recorder::Nvidia);
    let mut view = Preview::with(settings);
    for (width, height, scale) in [
        (520., 480., 1.),
        (685., 740., 1.25),
        (842., 564., 1.5),
        (1000., 640., 2.),
    ] {
        for page in [
            Page::Choose,
            Page::Setup,
            Page::Home,
            Page::Connecting,
            Page::Room,
        ] {
            view.app.page = page;
            let mut raw = RawInput {
                screen_rect: Some(r(0., 0., width, height)),
                ..Default::default()
            };
            raw.viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            let _ = view.ctx.run(raw, |ctx| view.app.draw(ctx));
        }
    }
}
impl Preview {
    fn wait_for(&mut self, ready: impl Fn(&ClipSync) -> bool) {
        let end = Instant::now() + Duration::from_secs(12);
        while Instant::now() < end {
            self.frame(vec![]);
            if ready(&self.app) {
                return;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        panic!("Timed out on {:?}, {:?}", self.app.page, self.app.message);
    }
}
#[test]
fn create_join_pause_leave_and_rejoin_via_full_invite() {
    let player = |name: &str| {
        let mut s = Settings {
            player: name.into(),
            ..Settings::default()
        };
        s.select(Recorder::Medal);
        Preview::with(s)
    };
    let mut host = player("Host");
    let mut guest = player("Guest");
    host.click(560., 285.);
    host.wait_for(|a| a.page == Page::Room);
    let room = host.app.room.as_ref().unwrap();
    let code = room.code.clone();
    let full = room.invite.clone();
    assert!(!code.is_empty());
    guest.click(445., 430.);
    guest.frame(vec![Input::Paste(format!(
        "https://example.test/join/{code}"
    ))]);
    guest.press(Key::Enter);
    guest.wait_for(|a| a.page == Page::Room);
    host.wait_for(|a| a.room.as_ref().is_some_and(|r| r.members.len() == 2));
    guest.click(730., 595.);
    assert!(!guest.app.session.as_ref().unwrap().armed());
    guest.click(105., 595.);
    assert_eq!(guest.app.page, Page::Home);
    host.wait_for(|a| a.room.as_ref().is_some_and(|r| r.members.len() == 1));
    guest.click(445., 430.);
    guest.frame(vec![Input::Paste(format!("clipsync://join?invite={full}"))]);
    assert!(guest.app.invite.value().as_deref() == Some(&full));
    guest.click(890., 432.);
    guest.wait_for(|a| a.page == Page::Room);
    host.wait_for(|a| a.room.as_ref().is_some_and(|r| r.members.len() == 2));
    host.click(906., 112.);
    host.wait_for(|a| a.locked);
    host.click(110., 594.);
    assert_eq!(host.app.page, Page::Home);
    guest.wait_for(|a| a.page == Page::Home);
}
