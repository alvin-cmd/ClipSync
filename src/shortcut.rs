//! The only key combination from outside this module is the local user's setting.
//! The network protocol has no key codes or text input commands.
use anyhow::{Result, bail, ensure};
use std::fmt;
use std::ptr::null_mut;
use std::str::FromStr;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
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
        let mut mods = 0;
        let mut parts = text.split('+').map(str::trim);
        let last = parts.next_back().unwrap_or_default().to_ascii_uppercase();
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
            u16::from(last.as_bytes()[0])
        } else if let Some(n) = last.strip_prefix('F').and_then(|n| n.parse::<u16>().ok())
            && (1..=24).contains(&n)
        {
            VK_F1 + n - 1
        } else {
            bail!("Use F1–F24 or a shortcut such as Alt+C.");
        };
        ensure!(
            !(mods & MOD_ALT != 0 && key == VK_F4),
            "Alt+F4 closes windows."
        );
        ensure!(
            !(mods & MOD_CONTROL != 0 && matches!(key, 0x57 | 0x51)),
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
    pub fn check_group(self) -> Result<()> {
        ensure!(
            self.key != VK_F12,
            "Windows reserves F12. Pick another group key."
        );
        Ok(())
    }

    fn sequence(self) -> Vec<(u16, bool)> {
        let mut keys = Vec::with_capacity(4);
        for (flag, key, _) in MODS {
            if self.modifiers & flag != 0 {
                keys.push(key);
            }
        }
        keys.push(self.key);
        keys.iter()
            .map(|&k| (k, false))
            .chain(keys.iter().rev().map(|&k| (k, true)))
            .collect()
    }

    pub fn send(self) -> Result<()> {
        // Avoid mixing a save shortcut with modifiers still held in the game.
        let until = Instant::now() + Duration::from_millis(650);
        while [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN, self.key]
            .into_iter()
            .any(|k| unsafe { GetAsyncKeyState(i32::from(k)) } < 0)
        {
            ensure!(
                Instant::now() < until,
                "Shortcut skipped. A modifier or save key was held."
            );
            thread::sleep(Duration::from_millis(10));
        }
        let events: Vec<_> = self
            .sequence()
            .into_iter()
            .map(|(key, up)| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: key,
                        dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                        ..Default::default()
                    },
                },
            })
            .collect();
        // Submit one non-interleaved press/release sequence. A successful send
        // does not imply the external recorder saved anything.
        let len = events.len() as u32;
        let n = unsafe { SendInput(len, events.as_ptr(), size_of::<INPUT>() as i32) };
        if n > 0 && n < len {
            let releases = &events[events.len() / 2..];
            unsafe {
                SendInput(
                    releases.len() as u32,
                    releases.as_ptr(),
                    size_of::<INPUT>() as i32,
                );
            }
        }
        ensure!(n == len, "Windows could not deliver the shortcut.");
        Ok(())
    }
}

/// Register only the one lobby hotkey. No keyboard hook or input log.
pub struct Binding {
    id: u32,
    worker: Option<thread::JoinHandle<()>>,
}

impl Binding {
    pub fn start(shortcut: Shortcut, fire: impl Fn() + Send + 'static) -> Result<Self> {
        shortcut.check_group()?;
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
                        let _ = ready.send(None);
                        return;
                    }
                    if ready.send(Some(GetCurrentThreadId())).is_ok() {
                        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                            if msg.message == WM_HOTKEY && msg.wParam == 1 {
                                fire();
                            }
                        }
                    }
                    UnregisterHotKey(null_mut(), 1);
                }
            })?;
        let Some(id) = rx.recv()? else {
            bail!("{shortcut} is unavailable. Try another group shortcut.")
        };
        Ok(Self {
            id,
            worker: Some(worker),
        })
    }
}
impl Drop for Binding {
    fn drop(&mut self) {
        if unsafe { PostThreadMessageW(self.id, WM_QUIT, 0, 0) } != 0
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
            c.sequence(),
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
            "Alt+F4",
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
    }
}
