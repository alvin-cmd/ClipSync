//! Six visual slots, one focus target. Full SR1 invites carry the room secret
//! and stay opaque until the networking layer consumes them.
use super::art::{Glyph, icon};
use super::style::*;
use crate::lobby::valid_invite;
use eframe::egui::*;
use shortroom::{RoomCode, ShortCode};
use std::ops::Range;

const INVALID: &str = "Check the six-character code or paste a full invite.";
const BAD_KEY: &str = "Use letters and digits. U isn’t a lobby code character.";

#[derive(Default)]
pub struct Invite {
    slots: [Option<char>; 6],
    caret: usize,
    anchor: Option<usize>,
    full: Option<String>,
    pub error: Option<&'static str>,
}

pub struct Edit {
    pub submit: bool,
    pub changed: bool,
}

// A pasted link is parsed locally. Never open it or fetch a remote URL.
fn extract(text: &str) -> Option<String> {
    let s = text.trim();
    if s.len() > 4096 {
        return None;
    }
    if valid_invite(s) {
        return Some(s.to_owned());
    }
    let url = url::Url::parse(s).ok()?;
    if !matches!(url.scheme(), "https" | "http" | "clipsync") {
        return None;
    }
    for (name, value) in url.query_pairs() {
        if matches!(name.as_ref(), "code" | "lobby" | "invite" | "room") {
            return valid_invite(&value).then(|| value.into_owned());
        }
    }
    for path in [url.fragment().unwrap_or_default(), url.path()] {
        let part = path
            .trim_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or_default();
        let raw = part
            .strip_prefix("code=")
            .or_else(|| part.strip_prefix("invite="))
            .unwrap_or(part);
        if raw.contains(['&', '=']) || raw.eq_ignore_ascii_case("invite") {
            continue;
        }
        let decoded = url::form_urlencoded::parse(raw.as_bytes())
            .next()
            .map(|(k, _)| k.into_owned())
            .unwrap_or_default();
        if valid_invite(&decoded) {
            return Some(decoded);
        }
    }
    if url.scheme() == "clipsync"
        && let Some(host) = url.host_str()
        && !host.eq_ignore_ascii_case("invite")
        && valid_invite(host)
    {
        return Some(host.into());
    }
    None
}

impl Invite {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn value(&self) -> Option<String> {
        if self.error.is_some() {
            return None;
        }
        if let Some(full) = &self.full {
            return Some(full.clone());
        }
        let s: String = self.slots.iter().flatten().collect();
        ShortCode::parse(&s).map(|key| key.text())
    }
    fn selection(&self) -> Range<usize> {
        let a = self.anchor.unwrap_or(self.caret);
        a.min(self.caret)..a.max(self.caret)
    }
    fn end(&self) -> usize {
        self.slots
            .iter()
            .rposition(Option::is_some)
            .map_or(0, |i| i + 1)
    }
    fn go(&mut self, next: usize, select: bool) {
        if select {
            self.anchor.get_or_insert(self.caret);
        } else {
            self.anchor = None;
        }
        self.caret = next.min(6);
    }
    fn erase(&mut self, back: bool) {
        self.error = None;
        if self.full.is_some() {
            self.clear();
            return;
        }
        let range = self.selection();
        if !range.is_empty() {
            self.caret = range.start;
            self.slots[range].fill(None);
        } else {
            if back {
                if self.caret == 0 {
                    return;
                }
                self.caret -= 1;
            }
            if self.caret < 6 {
                self.slots[self.caret] = None;
            }
        }
        self.anchor = None;
    }
    fn input(&mut self, source: &str, paste: bool) {
        // A failed replacement must not leave the previous invite marked ready.
        if self.full.is_some() && !source.trim().is_empty() {
            self.clear();
        }
        if source.len() > 4096 {
            self.error = Some(INVALID);
            return;
        }
        if paste && let Some(raw) = extract(source) {
            if let Ok(room) = RoomCode::decode(raw.trim()) {
                self.clear();
                self.full = Some(room.encode());
                return;
            }
            self.clear();
            self.input(&raw, false);
            return;
        }
        let clean = source.trim().replace(['-', ' '], "").to_ascii_uppercase();
        if clean.is_empty() {
            return;
        }
        if clean.len() > 6 || !clean.chars().all(|c| c.is_ascii_alphanumeric() && c != 'U') {
            self.error = Some(if paste { INVALID } else { BAD_KEY });
            return;
        }
        let start = self.selection().start;
        if start + clean.len() > 6 {
            self.error = Some(if paste {
                INVALID
            } else {
                "Select a character to replace it."
            });
            return;
        }
        if !self.selection().is_empty() {
            self.erase(false);
        }
        self.error = None;
        self.anchor = None;
        for c in clean.chars() {
            self.slots[self.caret] = Some(c);
            self.caret += 1;
        }
    }
    fn key(&mut self, key: Key, mods: Modifiers) -> bool {
        match key {
            Key::Enter => {
                if self.value().is_some() {
                    return true;
                }
                self.error
                    .get_or_insert("Enter all six characters to join.");
            }
            Key::A if mods.command || mods.ctrl => {
                self.anchor = Some(0);
                self.caret = 6;
            }
            Key::ArrowLeft | Key::ArrowRight => {
                let selection = self.selection();
                let left = key == Key::ArrowLeft;
                let next = if !mods.shift && !selection.is_empty() {
                    if left { selection.start } else { selection.end }
                } else if left {
                    self.caret.saturating_sub(1)
                } else {
                    self.caret + 1
                };
                self.go(next.min(self.end()), mods.shift);
            }
            Key::Home => self.go(0, mods.shift),
            Key::End => self.go(self.end(), mods.shift),
            Key::Backspace => self.erase(true),
            Key::Delete => self.erase(false),
            _ => {}
        }
        false
    }

    pub fn show(&mut self, ui: &mut Ui, area: Rect) -> Edit {
        let id = ui.id().with("lobby-code");
        let edit_area = if self.full.is_some() {
            Rect::from_min_max(area.min, area.max - vec2(46., 0.))
        } else {
            area
        };
        let hit = ui
            .interact(edit_area, id, Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::Text);
        let width = (area.width() - 60.) / 6.;
        let cell = |i: usize| {
            r(
                area.left() + i as f32 * (width + 8.) + if i >= 3 { 20. } else { 0. },
                area.top(),
                width,
                area.height(),
            )
        };
        let index = |p: Pos2| {
            (0..6)
                .min_by_key(|i| ((cell(*i).center().x - p.x).abs() * 100.) as u32)
                .unwrap()
        };
        let prev = (self.slots, self.full.clone(), self.error);
        if let Some(p) = hit.interact_pointer_pos() {
            if hit.clicked() || hit.drag_started() {
                hit.request_focus();
                if hit.double_clicked() {
                    self.anchor = Some(0);
                    self.caret = 6;
                } else {
                    let i = index(ui.input(|i| i.pointer.press_origin()).unwrap_or(p));
                    // Clicking anywhere in an empty field starts at slot one.
                    self.go(i.min(self.end()), ui.input(|i| i.modifiers.shift));
                }
            }
            if hit.dragged() && self.full.is_none() {
                let i = index(p);
                let a = index(ui.input(|i| i.pointer.press_origin()).unwrap_or(p));
                let end = self.end();
                if i >= a {
                    self.anchor = Some(a.min(end));
                    self.caret = (i + 1).min(end);
                } else {
                    self.anchor = Some((a + 1).min(end));
                    self.caret = i.min(end);
                }
            }
        }
        let mut submit = false;
        if hit.has_focus() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    id,
                    EventFilter {
                        horizontal_arrows: true,
                        ..Default::default()
                    },
                )
            });
            for event in ui.input(|i| i.events.clone()) {
                match event {
                    Event::Text(s) => self.input(&s, false),
                    Event::Paste(s) => self.input(&s, true),
                    Event::Copy | Event::Cut => {
                        let range = self.selection();
                        let selected = self
                            .full
                            .clone()
                            .unwrap_or_else(|| self.slots[range].iter().flatten().collect());
                        if !selected.is_empty() {
                            ui.ctx().copy_text(selected);
                            if matches!(event, Event::Cut) {
                                self.erase(false);
                            }
                        }
                    }
                    Event::Key {
                        key,
                        modifiers,
                        pressed: true,
                        ..
                    } => submit |= self.key(key, modifiers),
                    _ => {}
                }
            }
        }
        for request in ui.input(|i| {
            i.events
                .iter()
                .filter_map(|e| {
                    if let Event::AccessKitActionRequest(a) = e
                        && a.target == id.value().into()
                    {
                        Some(a.clone())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        }) {
            if request.action == accesskit::Action::SetValue
                && let Some(accesskit::ActionData::Value(text)) = request.data
            {
                self.clear();
                self.input(&text, true);
            }
        }
        let accessible = if self.full.is_some() {
            "Full invite ready".into()
        } else {
            self.slots
                .iter()
                .map(|c| c.unwrap_or(' '))
                .collect::<String>()
                .trim_end()
                .to_owned()
        };
        hit.widget_info(|| {
            WidgetInfo::text_edit(true, "", &accessible, "Six-character lobby code")
        });
        ui.ctx().accesskit_node_builder(id, |n| {
            n.set_role(accesskit::Role::TextInput);
            n.set_label("Lobby code");
            n.set_value(accessible);
            n.set_description(
                self.error
                    .unwrap_or("Six letters or digits, or paste a full lobby invite."),
            );
            n.add_action(accesskit::Action::SetValue);
        });
        if self.full.is_some() {
            frame(
                ui,
                area,
                RECESS,
                if hit.has_focus() { ACCENT } else { INPUT_EDGE },
            );
            icon(
                ui,
                Glyph::Success,
                area.left_center() + vec2(23., 0.),
                18.,
                GREEN,
            );
            label(
                ui,
                area.left() + 42.,
                area.center().y,
                "Full invite ready",
                medium(15.),
                FG,
            );
            if mini(
                ui,
                Rect::from_center_size(area.right_center() - vec2(23., 0.), vec2(36., 36.)),
                "Clear invite",
                Glyph::Close,
            ) {
                self.clear();
                hit.request_focus();
                ui.ctx().request_repaint();
            }
        } else {
            let range = self.selection();
            let bad = tween(ui, id.with("invalid"), self.error.is_some());
            for i in 0..6 {
                let b = cell(i);
                let active = hit.has_focus()
                    && (if range.is_empty() {
                        i == self.caret.min(5)
                    } else {
                        range.contains(&i)
                    });
                let hover = hit.hover_pos().is_some_and(|p| b.contains(p));
                let filled = tween(ui, id.with(("fill", i)), self.slots[i].is_some());
                let focus = tween(ui, id.with(i), active);
                let bg = mix(
                    mix(RECESS, Color32::from_rgb(21, 22, 25), filled),
                    WARM,
                    focus,
                );
                let stroke = mix(
                    mix(if hover { QUIET } else { INPUT_EDGE }, ACCENT, focus),
                    ERROR,
                    bad,
                );
                frame(ui, b, bg, stroke);
                if let Some(c) = self.slots[i] {
                    center(
                        ui,
                        b.center() + vec2(0., 2. * (1. - filled)),
                        c,
                        strong(24.),
                        mix(SECONDARY, FG, filled),
                    );
                } else if active && range.is_empty() {
                    let x = px(ui, b.center().x);
                    ui.painter()
                        .rect_filled(r(x, b.center().y - 10., hair(ui), 20.), 0, ACCENT);
                }
            }
            let mid = area.center();
            ui.painter()
                .rect_filled(rect(ui, r(mid.x - 5., mid.y - 1., 10., 2.)), 1, QUIET);
        }
        Edit {
            submit,
            changed: prev != (self.slots, self.full.clone(), self.error),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn links_full_invites_and_bad_paste() {
        let mut code = Invite::default();
        for src in [
            "k7m2qx",
            " k7m-2qx ",
            "k7m 2qx",
            "https://example.test/join?k=1&code=k7m%202qx",
            "clipsync://join/K7M-2QX",
            "https://example.test/#/room/k7m2qx",
        ] {
            code.input(src, true);
            assert_eq!(code.value().as_deref(), Some("K7M-2QX"), "{src}");
        }
        let room = RoomCode {
            host: [7; 32],
            secret: [18; 16],
        }
        .encode();
        for src in [
            room.clone(),
            format!("https://example.test/play?invite={room}"),
        ] {
            code.input(&src, true);
            assert_eq!(code.value().as_ref(), Some(&room));
            assert!(code.key(Key::Enter, Modifiers::NONE));
            code.erase(true);
            assert!(code.value().is_none());
        }
        for bad in [
            "12U456",
            "1234567",
            "🚩",
            "https://example.test/invite?code=broken!",
            "ABC!DE",
        ] {
            code.input(bad, true);
            assert!(code.value().is_none(), "{bad}");
        }
    }
    #[test]
    fn selection_collapses_and_backspace_stops_at_the_first_slot() {
        let mut code = Invite::default();
        code.input("K7M", false);
        code.key(Key::Home, Modifiers::NONE);
        code.key(Key::Backspace, Modifiers::NONE);
        assert_eq!(code.slots[0], Some('K'));
        code.key(Key::End, Modifiers::NONE);
        assert_eq!(code.caret, 3);
        code.key(Key::ArrowLeft, Modifiers::SHIFT);
        code.key(Key::ArrowLeft, Modifiers::NONE);
        assert_eq!(code.caret, 2);
        code.key(Key::A, Modifiers::CTRL);
        code.key(Key::ArrowRight, Modifiers::NONE);
        assert_eq!(code.caret, 3);
        code.input("2QX", false);
        assert_eq!(code.value().as_deref(), Some("K7M-2QX"));
    }

    #[test]
    fn replace_range_navigate_and_validate() {
        let mut code = Invite::default();
        code.input("abc", false);
        assert_eq!(code.caret, 3);
        code.key(Key::Backspace, Modifiers::NONE);
        assert_eq!(code.caret, 2);
        code.input("cd12", false);
        assert_eq!(code.value().as_deref(), Some("ABC-D12"));
        code.key(Key::ArrowLeft, Modifiers::SHIFT);
        code.key(Key::ArrowLeft, Modifiers::SHIFT);
        code.input("xz", false);
        assert_eq!(code.value().as_deref(), Some("ABC-DXZ"));
        code.key(Key::A, Modifiers::CTRL);
        code.input("oIl-234", false);
        assert_eq!(code.value().as_deref(), Some("011-234"));
        code.key(Key::Home, Modifiers::NONE);
        code.key(Key::ArrowRight, Modifiers::NONE);
        code.key(Key::Delete, Modifiers::NONE);
        assert!(!code.key(Key::Enter, Modifiers::NONE));
        code.input("5", false);
        assert_eq!(code.value().as_deref(), Some("051-234"));
    }
}
