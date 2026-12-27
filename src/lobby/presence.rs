//! An advisory recorder status never goes through the save request handler.
//! Shortroom binds each datagram's source slot to its connected peer. Check
//! the roster identity as well, since packets can outlive a slot assignment.
use super::{BROADCAST, Link, Lobby, Member};
use crate::recorder::{Recorder, Status};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const REFRESH: Duration = Duration::from_secs(5);
const EXPIRE: Duration = Duration::from_secs(16);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Activity {
    Unknown,
    Running,
    Ready,
    Disabled,
    Installed,
    Missing,
    Paused,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub app: Recorder,
    pub activity: Activity,
}

impl Report {
    pub fn new(app: Recorder, process: Status, replay: Option<bool>) -> Self {
        let activity = match (app, process, replay) {
            (Recorder::Other, _, _) => Activity::Unknown,
            (_, Status::Missing, _) => Activity::Missing,
            (_, Status::Installed, _) => Activity::Installed,
            (Recorder::Obs, Status::Running, Some(true)) => Activity::Ready,
            (Recorder::Obs, Status::Running, Some(false)) => Activity::Disabled,
            (_, Status::Running, _) => Activity::Running,
        };
        Self { app, activity }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Packet {
    peer: String,
    sequence: u64,
    recorder: Report,
}

#[derive(Default)]
struct State {
    local: Option<(Report, Instant)>,
    players: BTreeMap<u8, (Packet, Instant)>,
}

#[derive(Default, Clone)]
pub struct Reports(Arc<Mutex<State>>);

impl Reports {
    pub fn set(&self, report: Report) {
        self.0.lock().unwrap().local = Some((report, Instant::now()));
    }

    pub fn get(&self, member: &Member) -> Option<Report> {
        let state = self.0.lock().unwrap();
        let (packet, seen) = state.players.get(&member.slot)?;
        (packet.peer == member.peer && seen.elapsed() < EXPIRE).then_some(packet.recorder)
    }

    fn receive(&self, sender: &Member, bytes: &[u8], now: Instant) -> bool {
        if bytes.len() > 256 {
            return false;
        }
        let Ok(packet) = serde_json::from_slice::<Packet>(bytes) else {
            return false;
        };
        let Report { app, activity } = packet.recorder;
        // Only OBS has an active replay buffer check. A running process is
        // never enough to claim a recorder can save clips.
        if packet.peer != sender.peer
            || (app != Recorder::Obs && matches!(activity, Activity::Ready | Activity::Disabled))
        {
            return false;
        }
        let mut state = self.0.lock().unwrap();
        let old = state.players.get(&sender.slot);
        if old.is_some_and(|(prev, _)| prev.peer == sender.peer && prev.sequence >= packet.sequence)
        {
            return false;
        }
        let changed = old
            .is_none_or(|(prev, _)| prev.peer != sender.peer || prev.recorder != packet.recorder);
        state.players.insert(sender.slot, (packet, now));
        changed
    }
}

#[derive(Default)]
pub(crate) struct Exchange {
    last: Option<(Report, Instant)>,
    sequence: u64,
}

impl Exchange {
    // Called by the lobby listener, including while the window is in the tray.
    // Skip unchanged reports between heartbeats and bound work per iteration.
    pub(crate) fn poll(
        &mut self,
        reports: &Reports,
        lobby: &Lobby,
        roster: &[Member],
        changed: bool,
    ) -> bool {
        let now = Instant::now();
        let (local, mut refresh) = {
            let mut state = reports.0.lock().unwrap();
            let before = state.players.len();
            state.players.retain(|slot, (p, t)| {
                now.duration_since(*t) < EXPIRE
                    && roster.iter().any(|m| m.slot == *slot && m.peer == p.peer)
            });
            (state.local, before != state.players.len())
        };
        let me = lobby.slot();
        if let Some((mut recorder, seen)) = local {
            // Paused is a local switch, independent of recorder scans.
            if recorder.activity != Activity::Paused
                && now.saturating_duration_since(seen) >= EXPIRE
            {
                recorder.activity = Activity::Unknown;
            }
            if (changed
                || self
                    .last
                    .is_none_or(|(prev, t)| prev != recorder || now.duration_since(t) >= REFRESH))
                && let Some(sender) = roster.iter().find(|m| m.slot == me)
            {
                self.sequence += 1;
                self.last = Some((recorder, now));
                let packet = Packet {
                    peer: sender.peer.clone(),
                    sequence: self.sequence,
                    recorder,
                };
                if roster.len() > 1
                    && let Ok(payload) = serde_json::to_vec(&packet)
                {
                    let _ = match &lobby.link {
                        Link::Host(h) => h.send(BROADCAST, &payload),
                        Link::Guest(g) => g.send(BROADCAST, &payload),
                    };
                }
            }
        }
        for _ in 0..24 {
            let Some(d) = (match &lobby.link {
                Link::Host(h) => h.try_recv(),
                Link::Guest(g) => g.try_recv(),
            }) else {
                break;
            };
            if d.src != me
                && let Some(sender) = roster.iter().find(|m| m.slot == d.src)
            {
                refresh |= reports.receive(sender, &d.payload, now);
            }
        }
        refresh
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_or_misattributed_status_cannot_turn_a_row_green() {
        let book = Reports::default();
        let mut sender = Member {
            slot: 2,
            name: "Sam".into(),
            peer: "current".into(),
        };
        let packet = |app, activity, sequence| {
            serde_json::to_vec(&Packet {
                peer: "current".into(),
                sequence,
                recorder: Report { app, activity },
            })
            .unwrap()
        };
        let now = Instant::now();
        assert!(!book.receive(&sender, &packet(Recorder::Discord, Activity::Ready, 1), now));
        assert!(book.receive(&sender, &packet(Recorder::Obs, Activity::Disabled, 3), now));
        assert!(!book.receive(&sender, &packet(Recorder::Obs, Activity::Ready, 2), now));
        assert_eq!(book.get(&sender).unwrap().activity, Activity::Disabled);
        sender.peer = "replacement".into();
        assert!(!book.receive(&sender, &packet(Recorder::Obs, Activity::Ready, 4), now));
        assert!(book.get(&sender).is_none());
        assert!(!book.receive(&sender, br#""save""#, now));
    }
}
