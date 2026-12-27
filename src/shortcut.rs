//! The only key combination from outside this module is the local user's setting.
//! The network protocol has no key codes or text input commands.
use anyhow::{Result, bail, ensure};
use std::fmt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::str::FromStr;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
use windows_sys::Win32::System::{
    SystemInformation::GetTickCount,
    Threading::{CreateEventW, INFINITE, SetEvent},
};
use windows_sys::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shortcut {
    modifiers: u32,
    key: u16,
}

const MODS: [(u32, u16, &str); 3] = [
    (MOD_CONTROL, VK_CONTROL, "Ctrl"),
    (MOD_ALT, VK_MENU, "Alt"),
    (MOD_SHIFT, VK_SHIFT, "Shift"),
];

impl FromStr for Shortcut {
    type Err = anyhow::Error;
    fn from_str(text: &str) -> Result<Self> {
        ensure!(
            text.len() <= 64 && text.is_ascii() && !text.bytes().any(|b| b.is_ascii_control()),
            "Choose one shortcut, such as Alt+C."
        );
        let mut mods = 0;
        let mut parts = text.split('+').map(str::trim);
        let last = parts.next_back().unwrap_or_default();
        for part in parts {
            let Some(&(flag, _, _)) = MODS.iter().find(|x| part.eq_ignore_ascii_case(x.2)) else {
                bail!("Use Ctrl, Alt or Shift before the key.");
            };
            ensure!(mods & flag == 0, "Enter each modifier only once.");
            mods |= flag;
        }
        let key = if last.len() == 1 && last.as_bytes()[0].is_ascii_alphanumeric() {
            ensure!(
                mods & (MOD_CONTROL | MOD_ALT) != 0,
                "Add Ctrl or Alt to a letter or number."
            );
            u16::from(last.as_bytes()[0].to_ascii_uppercase())
        } else if let Some(n) = last
            .strip_prefix(['F', 'f'])
            .filter(|n| !n.starts_with('0'))
            .and_then(|n| n.parse::<u16>().ok())
            && (1..=24).contains(&n)
        {
            VK_F1 + n - 1
        } else {
            bail!("Use F1–F24 or a shortcut such as Alt+C.");
        };
        ensure!(
            !(mods & (MOD_ALT | MOD_CONTROL) != 0 && key == VK_F4),
            "Alt+F4 and Ctrl+F4 can close windows."
        );
        ensure!(
            !(mods & MOD_CONTROL != 0 && matches!(key, VK_W | VK_Q)),
            "Choose a shortcut that won't close windows."
        );
        Ok(Self {
            modifiers: mods,
            key,
        })
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (flag, _, name) in MODS {
            if self.modifiers & flag != 0 {
                write!(out, "{name}+")?;
            }
        }
        if self.key >= VK_F1 {
            write!(out, "F{}", self.key - VK_F1 + 1)
        } else {
            write!(out, "{}", self.key as u8 as char)
        }
    }
}

impl Shortcut {
    pub fn check_save(self) -> Result<()> {
        ensure!(
            !(self.modifiers & (MOD_CONTROL | MOD_ALT) == MOD_CONTROL
                && matches!(self.key, VK_A | VK_C | VK_V | VK_X | VK_Y | VK_Z)),
            "Avoid clipboard and editing shortcuts. Try a function key."
        );
        Ok(())
    }

    pub fn check_group(self) -> Result<()> {
        ensure!(
            self.key != VK_F12,
            "Windows reserves F12. Pick another group key."
        );
        Ok(())
    }

    fn sequence(self) -> impl Iterator<Item = (u16, bool)> {
        let keys = MODS
            .into_iter()
            .filter_map(move |(flag, key, _)| (self.modifiers & flag != 0).then_some(key))
            .chain(std::iter::once(self.key));
        keys.clone()
            .map(|key| (key, false))
            .chain(keys.rev().map(|key| (key, true)))
    }

    pub fn send(
        self,
        active: impl Fn() -> bool,
        verify: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        ensure!(!cfg!(test), "Keyboard output is disabled during tests.");
        self.check_save()?;
        let foreground = unsafe { GetForegroundWindow() };
        ensure!(!foreground.is_null(), "No active window. Shortcut skipped.");
        let held = || {
            [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN, self.key]
                .into_iter()
                .any(|k| unsafe { GetAsyncKeyState(i32::from(k)) } < 0)
        };
        let mut events = [INPUT::default(); 2 * (MODS.len() + 1)];
        let count = 2 * (1 + self.modifiers.count_ones() as usize);
        for (index, (key, up)) in self.sequence().enumerate() {
            events[index] = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: key,
                        wScan: unsafe { MapVirtualKeyW(u32::from(key), MAPVK_VK_TO_VSC) as u16 },
                        dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                        ..Default::default()
                    },
                },
            };
        }
        ready(active, held, verify)?;
        ensure!(
            unsafe { GetForegroundWindow() } == foreground,
            "Active window changed. Shortcut skipped."
        );
        deliver(&events[..count], |batch| unsafe {
            SendInput(
                batch.len() as u32,
                batch.as_ptr(),
                size_of::<INPUT>() as i32,
            ) as usize
        })
    }

    fn matches_message(self, msg: &MSG, now: u32) -> bool {
        let chord = (u32::from(self.key) << 16) | self.modifiers;
        msg.hwnd.is_null()
            && msg.message == WM_HOTKEY
            && msg.wParam == 1
            && (msg.lParam & !(MOD_NOREPEAT as isize)) == chord as isize
            && now.wrapping_sub(msg.time) < 500
    }
}

fn ready(
    active: impl Fn() -> bool,
    held: impl Fn() -> bool,
    verify: impl FnOnce() -> Result<()>,
) -> Result<()> {
    const HELD: &str = "Shortcut skipped. A modifier or save key was held.";
    // Never force-release keys the player is holding. A modifier might also
    // become pressed while the recorder process snapshot is being checked.
    let until = Instant::now() + Duration::from_millis(650);
    while held() {
        ensure!(active(), "Clip request cancelled.");
        ensure!(Instant::now() < until, HELD);
        thread::sleep(Duration::from_millis(10));
    }
    ensure!(active(), "Clip request cancelled.");
    verify()?;
    ensure!(Instant::now() < until, "Shortcut expired. Try again.");
    ensure!(!held(), HELD);
    ensure!(active(), "Clip request cancelled.");
    Ok(())
}

// Downstrokes are followed by upstrokes in reverse order. A partial write
// must only release keys we actually pressed and have not yet released.
fn deliver(events: &[INPUT], mut send: impl FnMut(&[INPUT]) -> usize) -> Result<()> {
    let len = events.len();
    let n = send(events);
    if n > 0 && n < len {
        let held = n.min(len - n);
        let mut releases = &events[len - held..];
        while !releases.is_empty() {
            let count = send(releases);
            ensure!(
                (1..=releases.len()).contains(&count),
                "Shortcut interrupted. Tap and release the shortcut keys to clear them."
            );
            releases = &releases[count..];
        }
    }
    ensure!(
        n == len,
        "Windows could not send the full shortcut. Check for an elevated app."
    );
    Ok(())
}

/// Register only the one lobby hotkey. No keyboard hook or input log.
pub struct Binding {
    stop: Arc<OwnedHandle>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Binding {
    pub fn start(shortcut: Shortcut, fire: impl Fn() + Send + 'static) -> Result<Self> {
        shortcut.check_group()?;
        // The stop event remains usable with a full message queue and cannot
        // accidentally address another thread after a thread ID is reused.
        let handle = unsafe { CreateEventW(null(), 1, 0, null()) };
        ensure!(!handle.is_null(), "Cannot start the group shortcut.");
        let stop = Arc::new(unsafe { OwnedHandle::from_raw_handle(handle) });
        let wake = stop.clone();
        let (ready, rx) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("group-hotkey".into())
            .spawn(move || {
                let mut msg = MSG::default();
                // The thread owns the message queue and registration for their entire lifetime.
                unsafe {
                    PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
                    if RegisterHotKey(
                        null_mut(),
                        1,
                        shortcut.modifiers | MOD_NOREPEAT,
                        shortcut.key.into(),
                    ) == 0
                    {
                        let _ = ready.send(false);
                        return;
                    }
                    let handle = wake.as_raw_handle();
                    if ready.send(true).is_ok() {
                        while MsgWaitForMultipleObjectsEx(
                            1,
                            &handle,
                            INFINITE,
                            QS_ALLINPUT,
                            MWMO_INPUTAVAILABLE,
                        ) == WAIT_OBJECT_0 + 1
                        {
                            if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0
                                && shortcut.matches_message(&msg, GetTickCount())
                            {
                                fire();
                            }
                        }
                    }
                    UnregisterHotKey(null_mut(), 1);
                }
            })?;
        let binding = Self {
            stop,
            worker: Some(worker),
        };
        ensure!(
            rx.recv()?,
            "{shortcut} is unavailable. Try another group shortcut."
        );
        Ok(binding)
    }
}
impl Drop for Binding {
    fn drop(&mut self) {
        if unsafe { SetEvent(self.stop.as_raw_handle()) } != 0
            && let Some(worker) = self.worker.take()
        {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chords_are_local_and_balanced() {
        let c: Shortcut = " alt + shift + f10 ".parse().unwrap();
        assert_eq!(c.to_string(), "Alt+Shift+F10");
        assert_eq!(
            c.sequence().collect::<Vec<_>>(),
            vec![
                (VK_MENU, false),
                (VK_SHIFT, false),
                (VK_F10, false),
                (VK_F10, true),
                (VK_SHIFT, true),
                (VK_MENU, true)
            ]
        );
        for s in ["Alt+C", "F8", "F9", "Ctrl+Alt+9", "F24"] {
            assert_eq!(s.parse::<Shortcut>().unwrap().to_string(), s);
        }
    }
    #[test]
    fn rejects_plain_text_malformed_and_close_shortcuts() {
        for s in [
            "",
            "Alt+",
            "SHIFT+z",
            "Ctrl+W",
            "Ctrl+Q",
            "Alt+\nC",
            "Alt+\u{202e}C",
            "Ctrl++F8",
            "F+8",
            "F0008",
            "Ctrl+Shift+Ctrl+F8",
            "Ctrl+Shift+F4",
            "Shift+Alt+F4",
            "Alt+F4",
            "Ctrl+F4",
            "Alt+F04",
            "Alt+Alt+C",
            "F0",
            "F25",
            "Alt+foo",
            "A",
            "Ctrl+A+C",
            "F8+F9",
        ] {
            assert!(s.parse::<Shortcut>().is_err(), "{s}");
        }
        assert!("F12".parse::<Shortcut>().unwrap().check_group().is_err());
        assert!(
            "Alt+F12"
                .parse::<Shortcut>()
                .unwrap()
                .check_group()
                .is_err()
        );
        assert!(format!("{}F8", " ".repeat(64)).parse::<Shortcut>().is_err());
    }

    #[test]
    fn clipboard_shortcuts_cannot_be_injected() {
        for text in [
            "Ctrl+C",
            "Ctrl+V",
            "Ctrl+Shift+X",
            "Ctrl+A",
            "Ctrl+Z",
            "Ctrl+Y",
        ] {
            let shortcut = text.parse::<Shortcut>().unwrap();
            assert!(shortcut.check_save().is_err());
            assert!(shortcut.check_group().is_ok());
        }
        assert!("Alt+C".parse::<Shortcut>().unwrap().check_save().is_ok());
    }

    #[test]
    fn accepted_shortcuts_round_trip_without_unbalanced_input() {
        for flags in 0..8 {
            for key in (VK_F1..=VK_F24).chain(VK_A..=VK_Z).chain(VK_0..=VK_9) {
                let expected = Shortcut {
                    modifiers: flags,
                    key,
                };
                let text = expected.to_string();
                if let Ok(actual) = text.parse::<Shortcut>() {
                    assert_eq!(expected, actual);
                    let sequence = actual.sequence().collect::<Vec<_>>();
                    let mut held = vec![];
                    for (key, up) in sequence {
                        if up {
                            assert_eq!(held.pop(), Some(key));
                        } else {
                            assert!(!held.contains(&key));
                            held.push(key);
                        }
                    }
                    assert!(held.is_empty());
                }
            }
        }
    }

    #[test]
    fn keyboard_checks_cancel_during_or_after_waiting() {
        use std::cell::Cell;
        ready(|| true, || false, || Ok(())).unwrap();
        assert!(ready(|| false, || true, || unreachable!()).is_err());
        assert!(ready(|| false, || false, || unreachable!()).is_err());
        let valid = Cell::new(true);
        assert!(
            ready(
                || valid.get(),
                || false,
                || {
                    valid.set(false);
                    Ok(())
                }
            )
            .is_err()
        );
        let pressed = Cell::new(false);
        assert!(
            ready(
                || true,
                || pressed.get(),
                || {
                    pressed.set(true);
                    Ok(())
                }
            )
            .is_err()
        );
        assert!(ready(|| true, || false, || bail!("recorder closed")).is_err());
        assert!(
            "F8".parse::<Shortcut>()
                .unwrap()
                .send(|| true, || unreachable!())
                .is_err()
        );
    }

    #[test]
    fn a_held_key_times_out_without_verification_or_forced_release() {
        let error = ready(|| true, || true, || unreachable!()).unwrap_err();
        assert!(error.to_string().contains("held"));
    }

    #[test]
    fn hotkey_messages_require_a_fresh_matching_chord_and_id() {
        let chord = "Ctrl+F8".parse::<Shortcut>().unwrap();
        let mut msg = MSG {
            message: WM_HOTKEY,
            wParam: 1,
            lParam: ((u32::from(VK_F8) << 16) | MOD_CONTROL) as isize,
            time: u32::MAX - 4,
            ..Default::default()
        };
        assert!(chord.matches_message(&msg, 0));
        assert!(!chord.matches_message(&msg, 500));
        msg.lParam |= MOD_NOREPEAT as isize;
        assert!(chord.matches_message(&msg, 0));
        msg.lParam |= MOD_SHIFT as isize;
        assert!(!chord.matches_message(&msg, 0));
        msg.lParam ^= MOD_SHIFT as isize;
        msg.wParam = 2;
        assert!(!chord.matches_message(&msg, 0));
        msg.wParam = 1;
        msg.message = WM_KEYDOWN;
        assert!(!chord.matches_message(&msg, 0));
    }

    #[test]
    #[ignore = "Temporarily registers Ctrl+Alt+Shift+F24 on a Windows desktop. Sends no input."]
    fn hotkey_conflict_and_release() -> Result<()> {
        let shortcut = "Ctrl+Alt+Shift+F24".parse()?;
        let first = Binding::start(shortcut, || {})?;
        assert!(Binding::start(shortcut, || {}).is_err());
        drop(first);
        for _ in 0..3 {
            drop(Binding::start(shortcut, || {})?);
        }
        Ok(())
    }

    #[test]
    fn partial_keyboard_delivery_never_replays_presses() {
        // A three-key chord has six events. Inject every partial result.
        let events = [INPUT::default(); 6];
        for (written, released) in [0, 1, 2, 3, 2, 1, 0].into_iter().enumerate() {
            let mut calls = vec![];
            let result = deliver(&events, |batch| {
                calls.push(batch.len());
                if calls.len() == 1 {
                    written
                } else {
                    assert_eq!(batch.as_ptr(), events[6 - released..].as_ptr());
                    batch.len()
                }
            });
            assert_eq!(result.is_ok(), written == 6);
            assert_eq!(calls.len(), if released == 0 { 1 } else { 2 });
        }
    }

    #[test]
    fn partial_release_only_retries_the_remaining_key_ups() {
        let events = [INPUT::default(); 8];
        let mut calls = vec![];
        let result = deliver(&events, |batch| {
            calls.push(batch.len());
            if calls.len() == 1 { 4 } else { 1 }
        });
        assert!(result.is_err());
        assert_eq!(calls, [8, 4, 3, 2, 1]);
        let blocked = deliver(&events, |batch| if batch.len() == 8 { 2 } else { 0 });
        assert!(blocked.unwrap_err().to_string().contains("release"));
    }
}
