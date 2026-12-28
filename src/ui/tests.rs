use super::*;
use egui::{Event as Input, Key, Modifiers, PointerButton, RawInput};
mod store_capture;

// Avoid competing with the production cap on concurrent opening attempts.
use crate::session::TEST_LOBBIES as LOCAL_DISCOVERY;

struct Preview {
    app: ClipSync,
    ctx: Context,
    clipboard: Option<String>,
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
            clipboard: None,
        };
        view.frame(vec![]);
        view.frame(vec![]);
        view
    }

    fn frame(&mut self, events: Vec<Input>) {
        self.frame_at(WINDOW, events);
    }

    fn frame_at(&mut self, size: [f32; 2], events: Vec<Input>) {
        let input = RawInput {
            screen_rect: Some(r(0., 0., size[0], size[1])),
            events,
            ..Default::default()
        };
        let frame = self.ctx.run(input, |ctx| self.app.draw(ctx));
        for cmd in frame.platform_output.commands {
            if let egui::OutputCommand::CopyText(text) = cmd {
                self.clipboard = Some(text);
            }
        }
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

    fn drag_edge(&mut self, from: f32, to: f32, y: f32) {
        let button = |x, pressed| Input::PointerButton {
            pos: pos2(x, y),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Input::PointerMoved(pos2(from, y)), button(from, true)]);
        self.frame(vec![Input::PointerMoved(pos2((from + to) / 2., y))]);
        self.frame(vec![Input::PointerMoved(pos2(to, y))]);
        self.frame(vec![button(to, false)]);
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

    fn context_action(&mut self, pos: egui::Pos2, title: &str) {
        for pressed in [true, false] {
            self.frame(vec![
                Input::PointerMoved(pos),
                Input::PointerButton {
                    pos,
                    button: PointerButton::Secondary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
        self.frame(vec![]);
        self.frame(vec![]);
        let item = self
            .ctx
            .read_response(Id::new(("segment-context", title)))
            .expect("context menu")
            .rect;
        assert!((140. ..=180.).contains(&item.width()));
        self.click(item.center().x, item.center().y);
    }

    fn approve_lobby(&mut self) {
        assert!(self.app.consent.is_some());
        assert!(self.app.session.is_none());
        self.frame(vec![]);
        let button = self.app.consent_button.expect("visible consent button");
        self.click(button.center().x, button.center().y);
        assert!(self.app.consent.is_none());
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
fn escape_dismisses_one_level_in_recorder_setup() {
    let mut view = Preview::with(Settings::default());
    view.click(510., 355.);
    view.click(910., 592.);
    view.click(504., 218.);
    view.press(Key::Escape);
    assert_eq!(view.app.page, Page::Setup);
    view.click(474., 388.);
    assert!(view.app.countdown.is_some());
    view.press(Key::Escape);
    assert!(view.app.countdown.is_none() && view.app.testing.is_none());
    assert_eq!(view.app.page, Page::Setup);
    view.press(Key::Escape);
    assert_eq!(view.app.page, Page::Choose);
}

#[test]
fn typing_from_the_last_empty_slot_fills_the_whole_invite() {
    let mut cfg = Settings::default();
    cfg.select(Recorder::Discord);
    let mut view = Preview::with(cfg);
    view.click(756., 432.);
    for ch in "k7m2qx".chars() {
        view.frame(vec![Input::Text(ch.to_string())]);
    }
    assert_eq!(view.app.invite.value().as_deref(), Some("K7M-2QX"));
}

#[test]
fn compact_picker_keeps_keyboard_selection_in_view() {
    let mut view = Preview::with(Settings::default());
    let size = [520., 480.];
    for _ in 0..2 {
        view.frame_at(size, vec![]);
    }
    let mut reached_last_row = false;
    for _ in 0..11 {
        for pressed in [true, false] {
            view.frame_at(
                size,
                vec![Input::Key {
                    key: Key::Tab,
                    physical_key: Some(Key::Tab),
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
        let Some(id) = view.ctx.memory(|m| m.focused()) else {
            continue;
        };
        for _ in 0..24 {
            view.frame_at(size, vec![]);
        }
        let hit = view.ctx.read_response(id).unwrap();
        if hit.rect.bottom() > 385. {
            reached_last_row = true;
        }
        assert!(
            (id == Id::new("settings-gear")
                || id == Id::new("privacy-help-button")
                || (1..=3).any(|n| id == Id::new(("caption", n)))
                || hit.rect.top() >= window::BAR)
                && hit.rect.bottom() <= size[1] + 1.,
            "off-screen keyboard target {:?}",
            hit.rect
        );
    }
    assert!(reached_last_row);
}

#[test]
fn action_label_contrast_survives_the_transition() {
    let luminance = |fill: Color32| {
        let c = egui::ecolor::Rgba::from(fill);
        0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b()
    };
    for i in 0..=100 {
        let bg = mix(HOVER, ACCENT, i as f32 / 100.);
        let (a, b) = (luminance(bg), luminance(action_ink(bg)));
        assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5);
    }
}

#[test]
fn sharing_is_opt_in_and_requires_a_folder() {
    let mut view = Preview::with(Settings::default());
    view.click(136., 473.);
    assert_eq!(view.app.settings.recorder, Some(Recorder::Obs));
    view.click(910., 592.);
    view.click(910., 592.);
    assert_eq!(view.app.page, Page::Preferences);
    assert!(view.app.first_run && !view.app.settings.prefer_auto);
    view.click(781., 275.);
    assert!(view.app.settings.prefer_auto);
    view.click(910., 592.);
    assert!(view.app.saving.is_none());
    assert_eq!(view.app.page, Page::Preferences);
    view.click(235., 275.);
    view.click(910., 592.);
    view.wait_for(|a| a.page == Page::Home);
    assert!(!view.app.first_run && !view.app.settings.prefer_auto);
    view.click(848., 26.);
    view.click(781., 399.);
    assert!(view.app.settings.prefer_auto);
    view.click(753., 592.);
    assert_eq!(view.app.page, Page::Home);
    assert!(!view.app.settings.prefer_auto);
}

#[test]
fn keyboard_only_profiles_cannot_enable_automatic_sharing() {
    let mut view = Preview::with(Settings::default());
    view.click(510., 355.);
    view.click(910., 592.);
    view.click(910., 592.);
    assert_eq!(view.app.page, Page::Preferences);
    view.click(781., 275.);
    assert!(!view.app.settings.prefer_auto);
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
    view.click(848., 26.);
    assert_eq!(view.app.page, Page::Preferences);
    view.click(138., 258.);
    assert_eq!(view.app.page, Page::Choose);
    view.click(100., 355.);
    assert_eq!(view.app.settings.recorder, Some(Recorder::Nvidia));
    view.click(84., 592.);
    assert_eq!(view.app.page, Page::Preferences);
    view.click(755., 592.);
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
    view.press(Key::Tab);
    view.press(Key::Enter);
    assert!(view.app.settings.recorder.is_some());
}
#[test]
fn title_gear_preserves_setup_progress_and_warns_about_drafts() {
    let mut view = Preview::with(Settings::default());
    view.click(848., 26.);
    assert_eq!(view.app.page, Page::Preferences);
    view.click(62., 96.);
    assert_eq!(view.app.page, Page::Choose);
    view.click(510., 355.);
    view.click(910., 592.);
    assert_eq!(view.app.page, Page::Setup);
    view.click(848., 26.);
    assert_eq!(view.app.page, Page::Preferences);
    view.click(848., 26.);
    assert_eq!(view.app.page, Page::Setup);
    view.click(910., 592.);
    assert_eq!(view.app.page, Page::Preferences);
    view.click(910., 592.);
    view.wait_for(|a| a.page == Page::Home);
    view.click(848., 26.);
    view.click(905., 590.);
    assert_eq!(view.app.page, Page::Preferences);
    assert!(view.app.saving.is_none());
    view.click(821., 260.);
    view.press(Key::F10);
    assert_eq!(view.app.settings.group, "F10");
    view.click(62., 96.);
    assert!(view.app.preferences.discard);
    view.frame(vec![]);
    view.press(Key::Escape);
    assert!(!view.app.preferences.discard);
    assert_eq!(view.app.settings.group, "F10");
    view.frame(vec![]);
    view.click(848., 26.);
    assert!(view.app.preferences.discard);
    view.frame(vec![]);
    view.click(620., 355.);
    assert_eq!(view.app.page, Page::Home);
    assert_eq!(view.app.settings.group, "F9");
}

#[test]
fn lobby_settings_follow_the_live_session_through_save_cancel_and_disconnect() {
    let _guard = LOCAL_DISCOVERY.lock().unwrap_or_else(|e| e.into_inner());
    let profile = |name: &str| {
        let mut settings = Settings {
            player: name.into(),
            ..Settings::default()
        };
        settings.select(Recorder::Medal);
        Preview::with(settings)
    };
    let mut host = profile("Host");
    let mut guest = profile("Guest");
    host.click(560., 285.);
    host.approve_lobby();
    host.wait_for(|a| a.page == Page::Room);
    assert!(host.app.session.as_ref().unwrap().armed());
    host.click(190., 26.);
    assert!(host.app.policy_open && host.app.policy_paused);
    assert!(!host.app.session.as_ref().unwrap().armed());
    host.press(Key::Escape);
    assert!(!host.app.policy_open);
    assert!(!host.app.session.as_ref().unwrap().armed());
    // Resuming is an explicit action after leaving help.
    host.app.session.as_ref().unwrap().set_armed(true);
    host.app.message = None;
    let room = host.app.room.as_ref().unwrap();
    let code = room.code.clone();
    let invite = room.invite.clone();
    host.click(848., 26.);
    assert_eq!(host.app.page, Page::Preferences);
    guest.click(445., 430.);
    guest.frame(vec![Input::Paste(code)]);
    guest.press(Key::Enter);
    guest.approve_lobby();
    guest.wait_for(|a| a.page == Page::Room);
    host.wait_for(|a| a.room.as_ref().is_some_and(|r| r.members.len() == 2));
    assert_eq!(host.app.page, Page::Preferences);
    host.click(789., 194.);
    host.press(Key::F7);
    host.click(789., 260.);
    host.press(Key::F10);
    assert_eq!(host.app.active_profile().group, "F9");
    assert_eq!(host.app.settings.group, "F10");
    host.click(905., 592.);
    host.wait_for(|a| a.page == Page::Room);
    assert_eq!(host.app.room.as_ref().unwrap().invite, invite);
    assert!(
        host.app
            .session
            .as_ref()
            .unwrap()
            .uses_profile(&host.app.settings)
    );
    assert_eq!(host.app.settings.key, "F7");
    let session = host.app.session.as_ref().unwrap();
    let mut conflict = host.app.settings.clone();
    conflict.group.clone_from(&conflict.key);
    assert!(session.save_changes(&host.app.settings, conflict, false)().is_err());
    assert!(session.uses_profile(&host.app.settings));
    let late = session.save_changes(&host.app.settings, host.app.settings.clone(), false);
    guest.click(690., 592.);
    assert!(!guest.app.session.as_ref().unwrap().armed());
    guest.click(551., 595.);
    guest.click(848., 26.);
    assert_eq!(guest.app.page, Page::Preferences);
    host.click(906., 112.);
    guest.wait_for(|a| a.locked);
    assert_eq!(guest.app.page, Page::Preferences);
    guest.click(790., 260.);
    guest.press(Key::F11);
    guest.click(905., 592.);
    guest.wait_for(|a| a.page == Page::Clips);
    assert!(!guest.app.session.as_ref().unwrap().armed());
    assert!(
        guest
            .app
            .session
            .as_ref()
            .unwrap()
            .uses_profile(&guest.app.settings)
    );
    guest.click(848., 26.);
    guest.click(760., 590.);
    assert_eq!(guest.app.page, Page::Clips);
    guest.press(Key::Escape);
    assert_eq!(guest.app.page, Page::Room);
    guest.click(848., 26.);
    host.click(108., 592.);
    assert!(late().is_err());
    guest.wait_for(|a| a.session.is_none());
    assert_eq!(guest.app.page, Page::Preferences);
    guest.click(760., 590.);
    assert_eq!(guest.app.page, Page::Home);
    assert!(guest.app.room.is_none());
    assert!(
        guest
            .app
            .message
            .as_ref()
            .is_some_and(|(_, failed)| *failed)
    );
}

#[test]
fn all_pages_survive_resize_and_dpi_changes() {
    let mut settings = Settings::default();
    settings.select(Recorder::Nvidia);
    let mut view = Preview::with(settings);
    view.app.room = Some(Welcome {
        me: HOST_SLOT,
        code: "A4N-J62".into(),
        invite: String::new(),
        members: (1..=8)
            .map(|slot| shortroom::Member {
                slot,
                name: "W".repeat(18),
                peer: String::new(),
            })
            .collect(),
    });
    view.app.removing = Some(2);
    for (width, height, scale) in [
        (520., 480., 1.),
        (685., 740., 1.25),
        (842., 564., 1.5),
        (906., 552., 1.75),
        (1000., 640., 2.),
    ] {
        for page in [
            Page::Choose,
            Page::Setup,
            Page::Preferences,
            Page::Home,
            Page::Connecting,
            Page::Room,
            Page::Clips,
            Page::Library,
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
fn lobby_consent_can_be_cancelled_before_any_connection() {
    let mut settings = Settings {
        player: "Player".into(),
        ..Settings::default()
    };
    settings.select(Recorder::Medal);
    let mut view = Preview::with(settings);
    view.click(560., 285.);
    assert!(matches!(view.app.consent, Some(None)));
    assert!(view.app.session.is_none());
    assert_eq!(view.app.page, Page::Home);
    for pressed in [true, false] {
        view.frame(vec![Input::Key {
            key: Key::Comma,
            physical_key: Some(Key::Comma),
            pressed,
            repeat: false,
            modifiers: Modifiers::CTRL,
        }]);
    }
    assert_eq!(view.app.page, Page::Home);
    assert!(view.app.previous.is_none());
    assert!(view.app.session.is_none());
    view.press(Key::Escape);
    assert!(view.app.consent.is_none());
    assert!(view.app.session.is_none());
    view.click(445., 430.);
    view.frame(vec![Input::Paste("K7M-2QX".into())]);
    view.press(Key::Enter);
    assert!(matches!(view.app.consent, Some(Some(_))));
    assert!(view.app.session.is_none());
    view.press(Key::Escape);
    assert!(view.app.consent.is_none());
    assert!(view.app.session.is_none());
}

#[test]
fn privacy_help_opens_and_closes_without_starting_a_session() {
    let mut settings = Settings {
        player: "Player".into(),
        ..Settings::default()
    };
    settings.select(Recorder::Medal);
    let mut view = Preview::with(settings);
    view.click(190., 26.);
    assert!(view.app.policy_open);
    assert!(view.app.session.is_none());
    view.press(Key::Escape);
    assert!(!view.app.policy_open);
    assert_eq!(view.app.page, Page::Home);
}
#[test]
fn create_join_pause_leave_and_rejoin_via_full_invite() {
    let _guard = LOCAL_DISCOVERY.lock().unwrap();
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
    let folder = tempfile::tempdir().unwrap();
    host.app.settings.select(Recorder::Obs);
    host.app.settings.clip_folder = Some(folder.path().to_owned());
    host.app.settings.prefer_auto = true;
    host.click(560., 285.);
    host.approve_lobby();
    host.wait_for(|a| a.page == Page::Room);
    let room = host.app.room.as_ref().unwrap();
    let code = room.code.clone();
    let full = room.invite.clone();
    assert!(!code.is_empty());
    host.frame(vec![]);
    host.click(125., 159.);
    assert_eq!(host.clipboard.as_ref(), Some(&code));
    host.click(130., 210.);
    assert_eq!(host.clipboard.as_ref(), Some(&full));
    guest.click(445., 430.);
    guest.frame(vec![Input::Paste(format!(
        "https://example.test/join/{code}"
    ))]);
    guest.press(Key::Enter);
    guest.approve_lobby();
    guest.wait_for(|a| a.page == Page::Room);
    host.wait_for(|a| a.room.as_ref().is_some_and(|r| r.members.len() == 2));
    assert!(!host.app.session.as_ref().unwrap().clips.view().automatic);
    host.click(333., 433.);
    host.frame(vec![]);
    assert_eq!(host.app.page, Page::Clips);
    assert!(host.app.sharing.confirm);
    host.click(881., 299.);
    assert!(host.app.session.as_ref().unwrap().clips.view().automatic);
    host.click(886., 299.);
    assert!(!host.app.session.as_ref().unwrap().clips.view().automatic);
    host.press(Key::Escape);
    // A one-lobby opt-in may differ from the saved preference. Selecting
    // Manual again must revoke consent on Save, and never on Cancel.
    host.app.settings.prefer_auto = false;
    let clips = host.app.session.as_ref().unwrap().clips.clone();
    clips
        .automatic(true, &host.app.room.as_ref().unwrap().members)
        .unwrap();
    host.click(848., 26.);
    host.click(235., 399.);
    assert!(host.app.preferences.stop_auto);
    host.click(753., 592.);
    assert!(clips.view().automatic);
    host.click(848., 26.);
    host.click(235., 399.);
    host.click(910., 592.);
    host.wait_for(|a| a.page == Page::Room);
    assert!(!clips.view().automatic);
    clips
        .automatic(true, &host.app.room.as_ref().unwrap().members)
        .unwrap();
    host.click(848., 26.);
    host.click(781., 399.);
    host.click(910., 592.);
    host.wait_for(|a| a.page == Page::Room);
    assert!(host.app.settings.prefer_auto && clips.view().automatic);
    assert!(!host.app.ask_auto && !host.app.sharing.confirm);
    guest.click(551., 595.);
    assert_eq!(guest.app.page, Page::Clips);
    guest.press(Key::Escape);
    assert_eq!(guest.app.page, Page::Room);
    guest.click(693., 595.);
    assert!(!guest.app.session.as_ref().unwrap().armed());
    guest.click(105., 595.);
    assert_eq!(guest.app.page, Page::Home);
    host.wait_for(|a| a.room.as_ref().is_some_and(|r| r.members.len() == 1));
    guest.click(445., 430.);
    guest.frame(vec![Input::Paste(format!("clipsync://join?invite={full}"))]);
    assert!(guest.app.invite.value().as_deref() == Some(&full));
    guest.click(890., 432.);
    guest.approve_lobby();
    guest.wait_for(|a| a.page == Page::Room);
    host.wait_for(|a| a.room.as_ref().is_some_and(|r| r.members.len() == 2));
    host.click(906., 112.);
    host.wait_for(|a| a.locked);
    guest.wait_for(|a| a.locked);
    host.click(906., 112.);
    host.wait_for(|a| !a.locked);
    guest.wait_for(|a| !a.locked);
    host.ctx.style_mut(|s| s.animation_time = 0.);
    host.frame(vec![]);
    host.click(956., 224.);
    assert!(host.app.removing.is_some());
    host.press(Key::Escape);
    assert!(host.app.removing.is_none());
    // egui derives repeats from consecutive key-down events, before key-up.
    for key in [Key::Enter, Key::Space] {
        for pressed in [true, true, true, false] {
            host.frame(vec![Input::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
            assert!(host.app.removing.is_some());
        }
        host.press(Key::Escape);
        assert!(host.app.removing.is_none());
    }
    host.click(956., 224.);
    assert!(host.app.removing.is_some());
    host.frame(vec![]);
    host.click(883., 265.);
    assert!(host.app.removing.is_none());
    host.wait_for(|a| a.room.as_ref().is_some_and(|r| r.members.len() == 1));
    guest.wait_for(|a| a.page == Page::Home);
    host.wait_for(|a| a.locked);
    assert!(
        guest
            .app
            .message
            .as_ref()
            .is_some_and(|(m, _)| m.contains("removed"))
    );
    host.click(110., 594.);
    assert_eq!(host.app.page, Page::Home);
    guest.wait_for(|a| a.page == Page::Home);
}
#[test]
fn rapid_navigation_preserves_profile_and_reuses_textures() {
    let mut profile = Settings::default();
    profile.select(Recorder::Medal);
    let mut view = Preview::with(profile);
    view.ctx.style_mut(|s| s.animation_time = 0.);
    let mut settled = None;
    for iteration in 0..50 {
        view.click(848., 26.);
        assert_eq!(view.app.page, Page::Preferences);
        view.click(138., 258.);
        assert_eq!(view.app.page, Page::Choose);
        view.click(512., 352.);
        assert_eq!(view.app.settings.recorder, Some(Recorder::Discord));
        view.click(84., 592.);
        assert_eq!(view.app.page, Page::Preferences);
        view.click(755., 592.);
        assert_eq!(view.app.page, Page::Home);
        assert!(view.app.transition.is_none());
        assert_eq!(view.app.settings.recorder, Some(Recorder::Medal));
        assert!(view.app.session.is_none());
        let count = view.ctx.tex_manager().read().num_allocated();
        if iteration > 3 {
            assert_eq!(count, *settled.get_or_insert(count));
        }
    }
}

#[test]
fn creating_and_ending_three_rooms_does_not_restore_old_events() {
    let _guard = LOCAL_DISCOVERY.lock().unwrap();
    let mut settings = Settings {
        player: "Ivy".into(),
        ..Settings::default()
    };
    settings.select(Recorder::Other);
    settings.key = "Alt+F8".into();
    let mut client = Preview::with(settings);
    for cycle in 0..3 {
        client.click(560., 285.);
        client.approve_lobby();
        client.wait_for(|a| a.page == Page::Room);
        if cycle == 1 {
            client.app.power = crate::window::PowerEpoch::stale();
            client.frame(vec![]);
            assert!(
                client
                    .app
                    .message
                    .as_ref()
                    .is_some_and(|(m, _)| m.contains("Sleep"))
            );
        } else {
            client.click(102., 594.);
        }
        assert!(client.app.session.is_none());
        assert!(client.app.room.is_none());
        client.frame(vec![]);
        assert_eq!(client.app.page, Page::Home);
    }
}

#[test]
fn clips_sidebar_works_without_a_lobby_and_banner_settings_can_be_cancelled() {
    let mut profile = Settings::default();
    profile.select(Recorder::Medal);
    let mut view = Preview::with(profile);
    view.click(36., 171.);
    assert_eq!(view.app.page, Page::Library);
    assert!(view.app.session.is_none());
    view.click(848., 26.);
    view.click(300., 96.);
    assert!(view.app.alerts_open);
    view.press(Key::Escape);
    assert!(!view.app.alerts_open);
    view.app.settings.banner.enabled = false;
    view.click(753., 592.);
    assert_eq!(view.app.page, Page::Library);
    assert!(view.app.settings.banner.enabled);
    view.click(36., 99.);
    assert_eq!(view.app.page, Page::Home);
}

#[test]
#[ignore = "Requires CLIPSYNC_TEST_VIDEO (a synthetic 4 second MP4) and Windows video codecs"]
fn native_review_cut_and_approve() -> Result<()> {
    let _guard = LOCAL_DISCOVERY.lock().unwrap();
    let mut profile = Settings {
        player: "Host".into(),
        ..Default::default()
    };
    profile.select(Recorder::Medal);
    let mut host = Preview::with(profile.clone());
    profile.player = "Guest".into();
    let mut guest = Preview::with(profile);
    host.click(560., 285.);
    host.approve_lobby();
    host.wait_for(|a| a.page == Page::Room);
    guest.app.begin_connect(
        &guest.ctx,
        Some(host.app.room.as_ref().unwrap().invite.clone()),
    );
    guest.wait_for(|a| a.page == Page::Room);
    host.wait_for(|a| a.room.as_ref().is_some_and(|r| r.members.len() == 2));
    let clips = host.app.session.as_ref().unwrap().clips.clone();
    let path = std::path::PathBuf::from(std::env::var("CLIPSYNC_TEST_VIDEO")?);
    let original = std::fs::read(&path)?;
    clips.add(path.clone())?;
    let initial = clips.view().next.unwrap().2;
    host.click(36., 244.);
    assert_eq!(host.app.page, Page::Clips);
    host.click(909., 456.);
    assert_eq!(host.app.page, Page::Viewer);
    let ready = |a: &ClipSync| a.viewer.as_ref().is_some_and(|v| v.ready());
    host.wait_for(ready);
    host.click(945., 83.);
    assert!(host.app.viewer.as_ref().unwrap().editing);
    // Exercise the real transport, toolbar, filmstrip and both delete paths.
    let length = |app: &ClipSync| app.viewer.as_ref().unwrap().draft_duration();
    let second = crate::clips::media::SECOND;
    let drag = |x, pressed| Input::PointerButton {
        pos: pos2(x, 521.),
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    host.frame(vec![
        Input::PointerMoved(pos2(116., 521.)),
        drag(116., true),
    ]);
    host.frame(vec![Input::PointerMoved(pos2(332., 521.))]);
    host.frame(vec![drag(332., false)]);
    host.click(165., 481.); // Scissors
    host.click(332., 563.);
    host.click(768., 563.);
    assert_eq!(length(&host.app), 4 * second);
    host.click(550., 563.);
    host.press(Key::Delete);
    let trimmed = length(&host.app);
    assert!(
        (trimmed - 17 * second / 10).abs() < second / 40,
        "duration after Del: {trimmed}"
    );
    host.wait_for(ready);
    host.click(262., 481.); // Undo
    host.wait_for(ready);
    assert_eq!(length(&host.app), 4 * second);
    // Right-click has to target the piece under the mouse, regardless of the previous selection.
    host.click(150., 563.);
    host.context_action(pos2(550., 563.), "Delete");
    assert_eq!(length(&host.app), trimmed);
    host.wait_for(ready);
    host.click(928., 83.);
    host.wait_for(|a| ready(a) && !a.viewer.as_ref().unwrap().editing);
    let (edited, _, new) = clips.view().next.unwrap();
    assert_ne!(new, initial);
    assert_ne!(edited, path);
    if let Some(dir) = std::env::var_os("CLIPSYNC_TEST_OUTPUT") {
        std::fs::copy(
            &edited,
            std::path::PathBuf::from(dir).join("from-timeline.mp4"),
        )?;
    }
    assert!(!clips.view().sending);
    assert_eq!(guest.app.session.as_ref().unwrap().clips.view().received, 0);
    assert!(
        clips
            .send(&host.app.room.as_ref().unwrap().members, initial)
            .is_err()
    );
    host.click(925., 592.);
    guest.wait_for(|a| a.session.as_ref().unwrap().clips.view().received == 1);
    assert_eq!(host.app.page, Page::Clips);
    assert_eq!(std::fs::read(path)?, original);
    Ok(())
}

#[test]
#[ignore = "Requires CLIPSYNC_TEST_AUDIO with Windows video codecs"]
fn native_audio_timeline() -> Result<()> {
    use crate::clips::{Clip, media::SECOND};
    let mut profile = Settings::default();
    profile.select(Recorder::Medal);
    let mut view = Preview::with(profile);
    let file = std::path::PathBuf::from(std::env::var("CLIPSYNC_TEST_AUDIO")?);
    let before = std::fs::read(&file)?;
    view.app
        .open_viewer(&view.ctx, Clip::local(file.clone())?, true);
    let ready = |a: &ClipSync| a.viewer.as_ref().is_some_and(|v| v.ready());
    view.wait_for(ready);
    view.frame(vec![]);
    view.context_action(pos2(550., 565.), "Separate audio");
    let draft = |v: &Preview| v.app.viewer.as_ref().unwrap().draft().0.clone();
    assert!(draft(&view).audio.is_some());
    view.wait_for(|app| app.viewer.as_ref().unwrap().draft().2);
    view.click(124., 559.);
    assert!(draft(&view).silent);
    let preview_muted = |v: &Preview| v.app.viewer.as_ref().unwrap().preview_muted();
    for _ in 0..2 {
        view.click(973., 372.);
        assert!(preview_muted(&view));
    }
    view.click(124., 559.);
    assert!(!draft(&view).silent);
    assert!(!preview_muted(&view));
    view.click(973., 372.);
    assert!(preview_muted(&view) && !draft(&view).silent);
    view.click(973., 372.);
    assert!(!preview_muted(&view));
    let zoom = |v: &mut Preview, y: f32| {
        v.frame(vec![
            Input::PointerMoved(pos2(570., 558.)),
            Input::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: vec2(0., y),
                modifiers: Modifiers::CTRL,
            },
        ])
    };
    zoom(&mut view, 2.);
    assert!(view.app.viewer.as_ref().unwrap().draft().1 > 1.5);
    zoom(&mut view, -2.);
    assert_eq!(view.app.viewer.as_ref().unwrap().draft().1, 1.);
    // S cuts at the playhead. The scissors use the click location.
    view.click(362., 456.);
    view.press(Key::S);
    let first = draft(&view);
    assert_eq!(first.audio.as_ref().unwrap().len(), 2);
    assert!((first.audio.unwrap()[0].source.end - SECOND).abs() < SECOND / 10);
    view.click(262., 420.);
    view.click(362., 560.);
    view.context_action(pos2(362., 560.), "Split");
    assert_eq!(draft(&view).audio.unwrap().len(), 2);
    view.click(262., 420.);
    view.click(164., 420.);
    view.click(362., 561.);
    view.click(778., 561.);
    assert_eq!(draft(&view).spans.len(), 1);
    assert_eq!(draft(&view).audio.unwrap().len(), 3);
    view.context_action(pos2(565., 562.), "Mute");
    assert!(draft(&view).audio.unwrap()[1].muted);
    view.wait_for(ready);
    let mutes = |v: &Preview| {
        draft(v)
            .audio
            .unwrap()
            .iter()
            .map(|p| p.muted)
            .collect::<Vec<_>>()
    };
    // The small buttons target the actual piece under the cursor. The
    // speaker in the gutter follows the current selection.
    view.click(388., 559.);
    assert_eq!(mutes(&view), [false, false, false]);
    view.wait_for(ready);
    view.click(388., 559.);
    assert_eq!(mutes(&view), [false, true, false]);
    view.wait_for(ready);
    view.click(257., 559.);
    view.click(124., 559.);
    assert_eq!(mutes(&view), [true, true, false]);
    assert!(!draft(&view).silent);
    view.wait_for(ready);
    view.click(179., 559.);
    assert_eq!(mutes(&view), [false, true, false]);
    view.wait_for(ready);
    view.click(565., 559.);
    view.press(Key::M);
    assert!(!draft(&view).has_mutes());
    view.wait_for(ready);
    view.press(Key::M);
    assert!(draft(&view).audio.unwrap()[1].muted);
    view.wait_for(ready);
    view.frame(vec![]);
    view.click(928., 83.);
    view.wait_for(|app| ready(app) && !app.viewer.as_ref().unwrap().editing);
    let result = view.app.viewer.as_ref().unwrap().draft().3;
    assert_ne!(result, file);
    assert_eq!(before, std::fs::read(file)?);
    if let Some(dir) = std::env::var_os("CLIPSYNC_TEST_OUTPUT") {
        std::fs::copy(
            result,
            std::path::PathBuf::from(dir).join("from-audio-ui.mp4"),
        )?;
    }
    Ok(())
}

#[test]
#[ignore = "Requires CLIPSYNC_TEST_AUDIO with Windows video codecs"]
fn native_trim_handles() -> Result<()> {
    use crate::clips::{
        Clip,
        media::{SECOND, Track},
    };
    let mut profile = Settings::default();
    profile.select(Recorder::Medal);
    let mut view = Preview::with(profile);
    let path = std::path::PathBuf::from(std::env::var("CLIPSYNC_TEST_AUDIO")?);
    view.app
        .open_viewer(&view.ctx, Clip::local(path.clone())?, true);
    let ready = |a: &ClipSync| a.viewer.as_ref().is_some_and(|v| v.ready());
    let draft = |v: &Preview| v.app.viewer.as_ref().unwrap().draft().0.clone();
    view.wait_for(ready);
    view.frame(vec![]);
    view.click(510., 561.);
    view.drag_edge(119., 260., 560.);
    let shorter = draft(&view);
    assert!(
        (shorter.output_duration() - 320 * SECOND / 100).abs() < SECOND / 25,
        "{shorter:?}"
    );
    view.wait_for(ready);
    view.drag_edge(980., 820., 560.);
    view.wait_for(ready);
    assert!(draft(&view).output_duration() < 3 * SECOND);
    view.click(262., 481.);
    view.wait_for(ready);
    assert_eq!(draft(&view), shorter);
    view.drag_edge(260., 60., 560.);
    view.wait_for(ready);
    assert!(!draft(&view).has_trims());
    view.drag_edge(980., 1019., 560.);
    assert_eq!(draft(&view).output_duration(), 4 * SECOND);
    view.context_action(pos2(510., 561.), "Separate audio");
    view.wait_for(|app| app.viewer.as_ref().unwrap().draft().2);
    view.click(164., 420.);
    view.click(362., 559.);
    view.click(778., 559.);
    view.frame(vec![]);
    view.drag_edge(368., 464., 559.);
    view.wait_for(ready);
    let left = draft(&view);
    let (_, range) = left.ranges(Track::Audio, 1).unwrap();
    assert!(
        range.start > 14 * SECOND / 10 && range.start < 15 * SECOND / 10,
        "{left:?}"
    );
    assert_eq!(left.output_duration(), 4 * SECOND);
    view.drag_edge(772., 675., 559.);
    view.wait_for(ready);
    let both = draft(&view);
    assert!(both.ranges(Track::Audio, 1).unwrap().1.end < 26 * SECOND / 10);
    assert_eq!(both.joined().audio.unwrap().len(), 5);
    view.drag_edge(464., 209., 559.);
    view.wait_for(ready);
    view.drag_edge(675., 974., 559.);
    view.wait_for(ready);
    assert!(!draft(&view).has_trims());
    assert_eq!(draft(&view).audio.unwrap().len(), 3);
    Ok(())
}
