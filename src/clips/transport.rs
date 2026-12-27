//! Dedicated low-priority QUIC streams. File data never enters the control
//! message queue. The host forwards only to the roster the sender approved.
use super::{Clip, Clips, files, incoming::Inbox};
use crate::lobby::Lobby;
use anyhow::{Context, Result, ensure};
use futures_util::FutureExt;
use iroh::endpoint::{Connection, SendStream};
use serde::{Deserialize, Serialize};
use shortroom::{HOST_SLOT, Member};
use std::path::PathBuf;
use std::sync::{Arc, Weak, atomic::Ordering};
use std::time::Duration;
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncWriteExt},
    task::JoinSet,
    time::timeout,
};

const BLOCK: usize = 128 * 1024;
const IDLE: Duration = Duration::from_secs(15);
const TRANSFER: Duration = Duration::from_secs(600);
const HEADER: usize = 1024;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Offer {
    from: u8,
    players: Vec<(u8, String)>,
    size: u64,
    ext: String,
}

fn audience(members: &[Member]) -> Vec<(u8, String)> {
    let mut list: Vec<_> = members.iter().map(|m| (m.slot, m.peer.clone())).collect();
    list.sort_unstable();
    list
}

#[derive(Clone)]
struct Network {
    me: u8,
    peers: Vec<(u8, Connection)>,
    players: Vec<(u8, String)>,
    clips: Clips,
    lobby: Weak<Lobby>,
    epoch: u64,
    paused: bool,
    outgoing: Option<u64>,
    inbox: Option<Arc<Inbox>>,
}

// Dropping a QUIC send stream normally finishes it. An aborted transfer
// instead needs a reset, even if its last body write just completed.
struct Upload {
    stream: SendStream,
    finished: bool,
}

impl Drop for Upload {
    fn drop(&mut self) {
        if !self.finished {
            let _ = self.stream.reset(1u32.into());
        }
    }
}

impl Network {
    fn current(&self) -> bool {
        !self.paused
            && self.clips.power.current()
            && self.epoch == self.clips.epoch.load(Ordering::Acquire)
            && self
                .lobby
                .upgrade()
                .is_some_and(|room| room.matches_audience(&self.players))
    }

    fn check(&self, conn: &Connection) -> Result<()> {
        ensure!(self.current(), "Lobby changed.");
        if let Some(id) = self.outgoing {
            ensure!(
                self.clips.inner.lock().unwrap().sending(id),
                "Sharing canceled."
            );
        }
        // A relay can keep room messages working when UDP fails. Never
        // start a file on that path or keep queuing chunks after migration.
        ensure!(
            conn.paths().iter().any(|p| p.is_selected() && p.is_ip()),
            "No direct connection."
        );
        Ok(())
    }

    async fn deliver(&self, offer: &Offer, clip: &Clip) -> usize {
        let sends = self
            .peers
            .iter()
            .filter(|(slot, _)| *slot != offer.from)
            .map(|(_, conn)| self.send(conn, offer, clip));
        futures_util::future::join_all(sends)
            .await
            .into_iter()
            .filter_map(Result::ok)
            .sum()
    }

    async fn send(&self, conn: &Connection, offer: &Offer, clip: &Clip) -> Result<usize> {
        self.check(conn)?;
        let mut file = File::from_std(clip.reader()?);
        let (stream, mut ack) = timeout(IDLE, conn.open_bi()).await??;
        let mut out = Upload {
            stream,
            finished: false,
        };
        out.stream.set_priority(-10)?;
        let data = serde_json::to_vec(offer)?;
        ensure!(data.len() <= HEADER);
        self.check(conn)?;
        timeout(
            IDLE,
            out.stream.write_all(&(data.len() as u16).to_be_bytes()),
        )
        .await??;
        timeout(IDLE, out.stream.write_all(&data)).await??;
        let mut ok = [0];
        timeout(IDLE, ack.read_exact(&mut ok)).await??;
        ensure!(ok == [1], "Receiver declined.");
        timeout(TRANSFER, async {
            let mut buffer = vec![0; BLOCK];
            let mut remaining = offer.size;
            while remaining != 0 {
                let n = remaining.min(BLOCK as u64) as usize;
                file.read_exact(&mut buffer[..n]).await?;
                self.check(conn)?;
                timeout(IDLE, out.stream.write_all(&buffer[..n])).await??;
                if let Some(id) = self.outgoing {
                    self.clips
                        .progress(id, n as u64, offer.size * self.peers.len() as u64);
                }
                remaining -= n as u64;
            }
            self.check(conn)?;
            out.stream.finish()?;
            out.finished = true;
            Ok::<_, anyhow::Error>(())
        })
        .await??;
        // A leaf only needs to commit its own copy. A guest must give the
        // host time to offer, forward and collect receipts before timing out.
        // Otherwise one silent leaf can suppress every successful delivery.
        let receipt_wait = if self.me == HOST_SLOT {
            IDLE
        } else {
            TRANSFER + IDLE * 6
        };
        let receipt = timeout(receipt_wait, ack.read_to_end(1)).await??;
        ensure!(receipt.len() == 1 && receipt[0] > 0);
        let max = if self.me == HOST_SLOT {
            1
        } else {
            self.players.len() - 1
        };
        ensure!(usize::from(receipt[0]) <= max);
        Ok(usize::from(receipt[0]))
    }

    fn validate(&self, source: u8, offer: &Offer) -> Result<&'static str> {
        ensure!(offer.players == self.players && offer.from != self.me);
        ensure!(self.players.iter().any(|(slot, _)| *slot == offer.from));
        // A guest has exactly one trusted forwarder. Host connections must
        // always identify their own guest slot, never a different author.
        ensure!(if self.me == HOST_SLOT {
            source == offer.from
        } else {
            source == HOST_SLOT
        });
        ensure!((12..=files::MAX_BYTES).contains(&offer.size));
        ["mp4", "webm", "mov", "mkv"]
            .into_iter()
            .find(|&ext| ext == offer.ext)
            .context("Unsupported video type.")
    }

    async fn receive(
        &self,
        source: u8,
        conn: &Connection,
        (mut ack, mut input): (SendStream, iroh::endpoint::RecvStream),
    ) -> Result<()> {
        self.check(conn)?;
        let mut n = [0; 2];
        timeout(IDLE, input.read_exact(&mut n)).await??;
        let size = usize::from(u16::from_be_bytes(n));
        ensure!((1..=HEADER).contains(&size));
        let mut data = vec![0; size];
        timeout(IDLE, input.read_exact(&mut data)).await??;
        let offer: Offer = serde_json::from_slice(&data)?;
        let ext = self.validate(source, &offer)?;
        let inbox = self.inbox.as_ref().context("Inbox unavailable.")?.clone();
        let pending =
            tokio::task::spawn_blocking(move || inbox.begin(offer.from, offer.size, ext)).await??;
        let mut file = pending.writer()?;
        self.check(conn)?;
        timeout(IDLE, ack.write_all(&[1])).await??;
        timeout(TRANSFER, async {
            let mut buffer = vec![0; BLOCK];
            let mut remaining = offer.size;
            while remaining != 0 {
                let n = remaining.min(BLOCK as u64) as usize;
                timeout(IDLE, input.read_exact(&mut buffer[..n])).await??;
                self.check(conn)?;
                if remaining == offer.size {
                    ensure!(files::valid_container(
                        ext,
                        buffer[..12].try_into()?,
                        offer.size
                    ));
                }
                file.write_all(&buffer[..n]).await?;
                remaining -= n as u64;
            }
            ensure!(timeout(IDLE, input.read_to_end(0)).await??.is_empty());
            file.flush().await?;
            file.sync_all().await?;
            Ok::<_, anyhow::Error>(())
        })
        .await??;
        drop(file);
        // Keep publication and the received counter inside the same lock as
        // pause/leave/roster changes. No awaiting while holding this lock.
        let clip = {
            let mut q = self.clips.inner.lock().unwrap();
            self.check(conn)?;
            let clip = pending.commit()?;
            q.view.received += 1;
            let sender = q
                .members
                .iter()
                .find(|p| p.slot == offer.from)
                .map_or("a player", |p| &p.name);
            q.view.message = format!("Received a clip from {sender}.");
            clip
        };
        self.clips.ctx.request_repaint();
        let mut count = 1;
        if self.me == HOST_SLOT && self.peers.len() > 1 {
            // The sender may withdraw while waiting for a receipt.
            count += tokio::select! {
                biased;
                _ = ack.stopped() => return Ok(()),
                n = self.deliver(&offer, &clip) => n,
            };
        }
        timeout(IDLE, ack.write_all(&[count as u8])).await??;
        ack.finish()?;
        Ok(())
    }

    async fn listen(self, slot: u8, conn: Connection, drain: bool) {
        // Pause/resume can race with the runtime or coalesce into one wake.
        // Discard streams already queued at resume. Ordinary joins and roster
        // changes must still accept an offer sent before this listener starts.
        if drain {
            while let Some(Ok(_)) = conn.accept_bi().now_or_never() {}
        }
        // A host can simultaneously forward one perspective per player.
        // Don't make the next sender wait for the previous video to finish.
        let limit = if self.me == HOST_SLOT {
            1
        } else {
            self.players.len() - 1
        };
        let mut active = JoinSet::new();
        loop {
            tokio::select! {
                stream = conn.accept_bi(), if active.len() < limit => {
                    let Ok(stream) = stream else { break; };
                    if self.paused {
                        // No task, filesystem work or failure backoff for a
                        // declined offer. Keep draining immediately.
                        drop(stream);
                        continue;
                    }
                    let net = self.clone();
                    let peer = conn.clone();
                    active.spawn(async move { net.receive(slot, &peer, stream).await });
                }
                result = active.join_next(), if !active.is_empty() => {
                    if !matches!(result, Some(Ok(Ok(())))) {
                        if self.epoch != self.clips.epoch.load(Ordering::Acquire) { break; }
                        self.clips.update(|q| {
                            if self.epoch == self.clips.epoch.load(Ordering::Acquire) {
                                q.view.message = "Transfer interrupted. Check the direct connection and inbox space.".into();
                            }
                        });
                        tokio::time::sleep(Duration::from_millis(300)).await;
                    }
                }
            }
        }
    }

    async fn share(mut self, mut clip: Clip) {
        self.outgoing = Some(clip.id);
        let offer = Offer {
            from: self.me,
            players: self.players.clone(),
            size: clip.size,
            ext: clip.ext.into(),
        };
        let count = self.deliver(&offer, &clip).await;
        let expected = self.players.len() - 1;
        self.clips.update(|q| {
            if !q.sending(clip.id) || self.epoch != self.clips.epoch.load(Ordering::Acquire) {
                return;
            }
            q.active = None;
            q.upload = None;
            q.view.progress = None;
            q.view.last_delivery = if count == expected {
                format!("Delivered to {count} of {expected} players.")
            } else if count == 0 && q.pending.len() < super::QUEUE_LIMIT {
                // Appending preserves the clip already displayed for review.
                clip.refresh_id();
                q.pending.push_back(clip);
                "Delivery unconfirmed. Check with the players before retrying to avoid duplicate copies.".into()
            } else {
                format!("Confirmed by {count} of {expected} players. Sending again may create duplicates.")
            };
        });
    }
}

pub(super) async fn run(clips: Clips, lobby: Weak<Lobby>) {
    #[cfg(test)]
    let tmp = tempfile::tempdir().unwrap();
    #[cfg(test)]
    let inbox = Some(tmp.path().to_path_buf());
    #[cfg(not(test))]
    let inbox = files::inbox().ok();
    serve(clips, lobby, inbox).await;
}

pub(super) async fn serve(clips: Clips, lobby: Weak<Lobby>, inbox: Option<PathBuf>) {
    // An inaccessible inbox must not strand the outgoing queue.
    let inbox = inbox.map(|path| Arc::new(Inbox::new(path)));
    if inbox.is_none() {
        clips.update(|q| q.view.message = "Cannot receive clips. Check the inbox folder.".into());
    }
    let mut running = JoinSet::new();
    let mut network: Option<Network> = None;
    loop {
        tokio::select! {
            _ = clips.wake.notified() => {}
            _ = running.join_next(), if !running.is_empty() => { continue; }
        }
        let mut q = clips.inner.lock().unwrap();
        if q.closed {
            break;
        }
        let epoch = clips.epoch.load(Ordering::Acquire);
        if network.as_ref().is_none_or(|n| n.epoch != epoch) {
            running.abort_all();
            network = None;
            if q.members.len() < 2 {
                continue;
            }
            let Some(room) = lobby.upgrade() else {
                break;
            };
            let players = audience(&q.members);
            let me = room.slot();
            let peers = players
                .iter()
                .filter_map(|(id, peer)| {
                    let conn = room.connection(*id)?;
                    if shortroom::peer_text(conn.remote_id().as_bytes()) != *peer {
                        return None;
                    }
                    Some((*id, conn))
                })
                .collect();
            let net = Network {
                me,
                peers,
                players,
                clips: clips.clone(),
                epoch,
                lobby: lobby.clone(),
                paused: q.paused,
                outgoing: None,
                inbox: inbox.clone(),
            };
            let drain = std::mem::take(&mut q.drain_on_resume);
            for (slot, conn) in &net.peers {
                running.spawn(net.clone().listen(*slot, conn.clone(), drain));
            }
            network = Some(net);
        }
        if let Some(clip) = q.outgoing.take()
            && let Some(net) = &network
        {
            q.upload = Some(running.spawn(net.clone().share(clip)));
        }
    }
}
