//! Dedicated low-priority QUIC streams. File data never enters the control
//! message queue. The host forwards only to the roster the sender approved.
use super::{Clip, Clips, files};
use crate::lobby::Lobby;
use anyhow::{Context, Result, ensure};
use iroh::endpoint::Connection;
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

const BLOCK: usize = 32 * 1024;
const IDLE: Duration = Duration::from_secs(15);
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
    epoch: u64,
    inbox: Arc<PathBuf>,
    budget: Arc<tokio::sync::Semaphore>,
}

impl Network {
    fn check(&self, conn: &Connection) -> Result<()> {
        ensure!(
            self.epoch == self.clips.epoch.load(Ordering::Acquire),
            "Lobby changed."
        );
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
        let mut file = File::open(&clip.path).await?;
        let (mut out, mut ack) = timeout(IDLE, conn.open_bi()).await??;
        out.set_priority(-10)?;
        let data = serde_json::to_vec(offer)?;
        ensure!(data.len() <= HEADER);
        out.write_all(&(data.len() as u16).to_be_bytes()).await?;
        out.write_all(&data).await?;
        let mut ok = [0];
        timeout(IDLE, ack.read_exact(&mut ok)).await??;
        ensure!(ok == [1], "Receiver declined.");
        let mut buffer = vec![0; BLOCK];
        let mut remaining = offer.size;
        while remaining != 0 {
            let n = remaining.min(BLOCK as u64) as usize;
            file.read_exact(&mut buffer[..n]).await?;
            self.check(conn)?;
            timeout(IDLE, out.write_all(&buffer[..n])).await??;
            remaining -= n as u64;
        }
        out.finish()?;
        // A guest waits for the host to finish distributing the file.
        let receipt = timeout(Duration::from_secs(600), ack.read_to_end(1)).await??;
        ensure!(receipt.len() == 1 && receipt[0] > 0);
        let max = if self.me == HOST_SLOT {
            1
        } else {
            self.players.len() - 1
        };
        ensure!(usize::from(receipt[0]) <= max);
        Ok(usize::from(receipt[0]))
    }

    fn validate(&self, source: u8, offer: &Offer) -> Result<()> {
        ensure!(offer.players == self.players && offer.from != self.me);
        ensure!(self.players.iter().any(|(slot, _)| *slot == offer.from));
        ensure!(source == HOST_SLOT || source == offer.from);
        ensure!((12..=files::MAX_BYTES).contains(&offer.size));
        ensure!(matches!(offer.ext.as_str(), "mp4" | "webm" | "mov" | "mkv"));
        Ok(())
    }

    async fn receive(
        &self,
        source: u8,
        conn: &Connection,
        (mut ack, mut input): (iroh::endpoint::SendStream, iroh::endpoint::RecvStream),
    ) -> Result<()> {
        self.check(conn)?;
        let mut n = [0; 2];
        timeout(IDLE, input.read_exact(&mut n)).await??;
        let size = usize::from(u16::from_be_bytes(n));
        ensure!((1..=HEADER).contains(&size));
        let mut data = vec![0; size];
        timeout(IDLE, input.read_exact(&mut data)).await??;
        let offer: Offer = serde_json::from_slice(&data)?;
        self.validate(source, &offer)?;
        // Charge at least 8 MiB per file so many tiny sends cannot flood the inbox.
        let units = offer.size.div_ceil(1024 * 1024).max(8);
        let reserve = self.budget.clone().try_acquire_many_owned(units as u32)?;
        let temp = tempfile::Builder::new()
            .prefix("incoming-")
            .suffix(".part")
            .tempfile_in(self.inbox.as_ref())?;
        let (temp, path) = temp.into_parts();
        let mut file = File::from_std(temp);
        let mut buffer = vec![0; BLOCK];
        let mut remaining = offer.size;
        ack.write_all(&[1]).await?;
        while remaining != 0 {
            let n = remaining.min(BLOCK as u64) as usize;
            timeout(IDLE, input.read_exact(&mut buffer[..n])).await??;
            self.check(conn)?;
            if remaining == offer.size {
                ensure!(files::valid_container(&offer.ext, buffer[..12].try_into()?));
            }
            file.write_all(&buffer[..n]).await?;
            remaining -= n as u64;
        }
        ensure!(timeout(IDLE, input.read_to_end(0)).await??.is_empty());
        file.flush().await?;
        drop(file);
        self.check(conn)?;
        // The sender never chooses a local path, extension outside our
        // allowlist, or an overwrite target. Incomplete files delete on drop.
        let suffix = path
            .file_stem()
            .context("missing local filename")?
            .to_string_lossy();
        let final_path = self.inbox.join(format!(
            "player-{}-{}.{}",
            offer.from,
            suffix.trim_start_matches("incoming-"),
            offer.ext
        ));
        path.persist_noclobber(&final_path)?;
        reserve.forget();
        self.clips.update(|q| {
            q.view.received += 1;
            let sender = q
                .members
                .iter()
                .find(|p| p.slot == offer.from)
                .map_or("a player", |p| &p.name);
            q.view.message = format!("Received a clip from {sender}.");
        });
        let mut count = 1;
        if self.me == HOST_SLOT && self.peers.len() > 1 {
            let clip = Clip::open(final_path)?;
            count += self.deliver(&offer, &clip).await;
        }
        ack.write_all(&[count as u8]).await?;
        ack.finish()?;
        Ok(())
    }

    async fn listen(self, slot: u8, conn: Connection) {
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
                    let net = self.clone();
                    let peer = conn.clone();
                    active.spawn(async move { net.receive(slot, &peer, stream).await });
                }
                result = active.join_next(), if !active.is_empty() => {
                    if !matches!(result, Some(Ok(Ok(())))) {
                        if self.epoch != self.clips.epoch.load(Ordering::Acquire) { break; }
                        self.clips.note("Transfer interrupted. Check the direct connection and inbox space.");
                        tokio::time::sleep(Duration::from_millis(300)).await;
                    }
                }
            }
        }
    }

    async fn share(self, clip: Clip) {
        let offer = Offer {
            from: self.me,
            players: self.players.clone(),
            size: clip.size,
            ext: clip.ext.into(),
        };
        let count = self.deliver(&offer, &clip).await;
        let expected = self.players.len() - 1;
        self.clips.update(|q| {
            if self.epoch != self.clips.epoch.load(Ordering::Acquire) {
                return;
            }
            q.view.sending = false;
            q.view.message = if count == expected {
                format!("Delivered to {count} of {expected} players.")
            } else if count == 0 {
                q.pending.push_front(clip);
                "Delivery unconfirmed. Check the direct connection or try again.".into()
            } else {
                format!("Delivered to {count} of {expected} players. A connection failed.")
            };
        });
    }
}

pub(super) async fn run(clips: Clips, lobby: Weak<Lobby>) {
    #[cfg(test)]
    let tmp = tempfile::tempdir().unwrap();
    #[cfg(test)]
    let inbox = tmp.path().to_path_buf();
    #[cfg(not(test))]
    let inbox = match files::inbox() {
        Ok(p) => p,
        Err(_) => {
            clips.note("Cannot access the clips inbox.");
            return;
        }
    };
    serve(clips, lobby, inbox).await;
}

pub(super) async fn serve(clips: Clips, lobby: Weak<Lobby>, inbox: PathBuf) {
    let inbox = Arc::new(inbox);
    let used = std::fs::read_dir(inbox.as_ref())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| f.metadata().ok())
        .map(|m| m.len().div_ceil(1024 * 1024).max(8))
        .sum::<u64>();
    let budget = Arc::new(tokio::sync::Semaphore::new(
        (4096u64.saturating_sub(used)).min(2048) as usize,
    ));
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
            if q.paused || q.members.len() < 2 {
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
                inbox: inbox.clone(),
                budget: budget.clone(),
            };
            for (slot, conn) in &net.peers {
                running.spawn(net.clone().listen(*slot, conn.clone()));
            }
            network = Some(net);
        }
        if let Some(clip) = q.outgoing.take()
            && let Some(net) = &network
        {
            running.spawn(net.clone().share(clip));
        }
    }
}
