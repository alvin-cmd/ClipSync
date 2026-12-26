use super::*;

#[test]
fn window_fits_high_dpi_laptops_and_keeps_normal_size_on_desktops() {
    for (width, height, dpi) in [(1366., 768., 1.25), (1280., 720., 1.5), (1920., 1080., 2.0)] {
        let screen = egui::vec2(width, height) / dpi;
        let zoom = fit_zoom(screen);
        assert!(WINDOW[0] * zoom <= screen.x - 32.);
        assert!(WINDOW[1] * zoom <= screen.y - 100.);
    }
    assert_eq!(fit_zoom(egui::vec2(1920., 1080.) / 1.25), 1.);
}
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
    view.click(850., 510.);
    assert!(view.app.page == Page::Choose);
    view.click(255., 329.);
    assert_eq!(view.app.settings.recorder, Some(Recorder::Discord));
    view.click(850., 510.);
    assert!(view.app.page == Page::Setup);
    assert_eq!(view.app.settings.key, "Alt+C");
    view.click(500., 203.);
    view.frame(vec![Input::Text("Ctrl+F7".into())]);
    view.press(Key::Enter);
    assert_eq!(view.app.settings.key, "Ctrl+F7");
    view.click(500., 295.);
    view.press(Key::F10);
    assert_eq!(view.app.settings.group, "F10");
    view.click(451., 355.);
    assert!(view.app.countdown.is_some());
    view.click(451., 355.);
    assert!(view.app.countdown.is_none() && view.app.testing.is_none());
    view.click(72., 510.);
    assert!(view.app.page == Page::Choose);
}

#[test]
fn keyboard_can_pick_a_recorder_and_return_without_overwriting_settings() {
    let mut s = Settings::default();
    s.select(Recorder::Medal);
    s.key = "Shift+F8".into();
    let mut view = Preview::with(s);
    assert!(view.app.page == Page::Home);
    view.click(514., 210.);
    view.frame(vec![Input::Text("Sky".into())]);
    assert_eq!(view.app.settings.player, "Sky");
    view.click(97., 410.);
    assert!(view.app.page == Page::Choose);
    for _ in 0..10 {
        view.press(Key::Tab);
        if view
            .ctx
            .memory(|m| m.has_focus(Id::new(("recorder", 0usize))))
        {
            break;
        }
    }
    view.press(Key::Enter);
    assert_eq!(view.app.settings.recorder, Some(Recorder::Nvidia));
    view.click(64., 510.);
    assert!(view.app.page == Page::Home);
    assert_eq!(view.app.settings.recorder, Some(Recorder::Medal));
    assert_eq!(view.app.settings.key, "Shift+F8");
}
