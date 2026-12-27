//! Reserve disk space before acknowledging an offer. The temporary file is
//! owned by its handle, including during cancellation of an async write.
use super::{Clip, files};
use anyhow::{Result, ensure};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io;
use std::mem::{offset_of, size_of};
use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use windows::Win32::System::Com::CoCreateGuid;
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_DISPOSITION_INFO, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_RENAME_INFO,
    FILE_SHARE_READ, FileDispositionInfo, FileRenameInfo, GetDiskFreeSpaceExW,
    SetFileInformationByHandle,
};

const MIB: u64 = 1024 * 1024;
const LOBBY_LIMIT: usize = 2048;
const INBOX_LIMIT: u64 = 4096;

fn charge(bytes: u64) -> u64 {
    bytes.div_ceil(MIB).max(8)
}

pub(super) struct Inbox {
    folder: PathBuf,
    budget: Arc<Semaphore>,
    pending: Mutex<HashMap<PathBuf, u64>>,
}

impl Inbox {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            budget: Arc::new(Semaphore::new(LOBBY_LIMIT)),
            pending: Mutex::default(),
        }
    }

    pub fn begin(self: &Arc<Self>, from: u8, size: u64, ext: &'static str) -> Result<Incoming> {
        ensure!((12..=files::MAX_BYTES).contains(&size));
        let permit = self
            .budget
            .clone()
            .try_acquire_many_owned(charge(size) as u32)?;
        let guard = files::pin_folder(&self.folder)?;
        let mut pending = self.pending.lock().unwrap();
        // Re-scan on each offer so files added between offers count too.
        // At the minimum charge this visits at most 512 completed files.
        let mut used = charge(size) + pending.values().map(|&bytes| charge(bytes)).sum::<u64>();
        for entry in fs::read_dir(&self.folder)? {
            let entry = entry?;
            if !pending.contains_key(&entry.path()) {
                used += charge(entry.metadata()?.len());
                ensure!(used <= INBOX_LIMIT, "Inbox full.");
            }
        }
        let wide: Vec<_> = self.folder.as_os_str().encode_wide().chain([0]).collect();
        let mut free = 0;
        if unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut free,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error().into());
        }
        ensure!(
            free >= size + pending.values().sum::<u64>(),
            "Not enough disk space."
        );

        // Neither the sender nor the source filename determines a path here.
        let id = unsafe { CoCreateGuid()? };
        let part = self.folder.join(format!("incoming-{id:?}.part"));
        let path = self.folder.join(format!("player-{from}-{id:?}.{ext}"));
        let file = File::options()
            .write(true)
            .access_mode(FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE)
            .share_mode(FILE_SHARE_READ)
            .create_new(true)
            .open(&part)?;
        delete_on_close(&file, true)?;
        pending.insert(part.clone(), size);
        Ok(Incoming {
            inbox: self.clone(),
            _guard: guard,
            permit: Some(permit),
            part,
            path,
            file,
            size,
            ext,
        })
    }
}

pub(super) struct Incoming {
    inbox: Arc<Inbox>,
    _guard: Vec<File>,
    permit: Option<OwnedSemaphorePermit>,
    part: PathBuf,
    path: PathBuf,
    file: File,
    size: u64,
    ext: &'static str,
}

impl Incoming {
    pub fn writer(&self) -> Result<tokio::fs::File> {
        Ok(tokio::fs::File::from_std(self.file.try_clone()?))
    }

    // Only called after a clean EOF and flush, under the lobby epoch lock.
    pub fn commit(mut self) -> Result<Clip> {
        ensure!(self.file.metadata()?.len() == self.size);
        let pinned = Clip::pinned(
            self.path.clone(),
            self.size,
            self.ext,
            self.file.try_clone()?,
        )?;
        delete_on_close(&self.file, false)?;
        if let Err(e) = rename(&self.file, &self.path) {
            delete_on_close(&self.file, true)?;
            return Err(e);
        }
        self.permit.take().unwrap().forget();
        Ok(pinned)
    }
}

impl Drop for Incoming {
    fn drop(&mut self) {
        self.inbox.pending.lock().unwrap().remove(&self.part);
    }
}

fn delete_on_close(file: &File, delete: bool) -> Result<()> {
    let info = FILE_DISPOSITION_INFO { DeleteFile: delete };
    // SAFETY: the live file handle has DELETE access, and info is the fixed
    // Win32 buffer type for this operation. The API does not retain it.
    if unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            (&raw const info).cast(),
            size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}

fn rename(file: &File, path: &Path) -> Result<()> {
    let wide: Vec<_> = path.as_os_str().encode_wide().collect();
    let bytes = wide.len() * size_of::<u16>();
    let len = size_of::<FILE_RENAME_INFO>() + bytes;
    // FILE_RENAME_INFO ends in a variable-length UTF-16 filename. Allocate
    // pointer-aligned storage and leave ReplaceIfExists and RootDirectory zero.
    let mut buffer = vec![0usize; len.div_ceil(size_of::<usize>())];
    let info = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    // SAFETY: the above allocation covers the structure and full name. The
    // operation is synchronous and targets the open file, never a path lookup
    // for the source, so a failed rename cannot consume a replacement file.
    if unsafe {
        (*info).FileNameLength = bytes as u32;
        let name = buffer
            .as_mut_ptr()
            .cast::<u8>()
            .add(offset_of!(FILE_RENAME_INFO, FileName));
        std::ptr::copy_nonoverlapping(wide.as_ptr(), name.cast(), wide.len());
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileRenameInfo,
            info.cast(),
            len as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn aborted_copies_release_budget_and_never_delete_a_neighbor() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let folder = dir.path();
        let inbox = Arc::new(Inbox::new(folder.into()));
        let other = folder.join("incoming-someone-else.part");
        fs::write(&other, b"preserve")?;
        assert_eq!(charge(12), 8);
        assert_eq!(charge(8 * MIB + 1), 9);
        let incoming = inbox.begin(2, 40, "mp4")?;
        assert_eq!(inbox.budget.available_permits(), LOBBY_LIMIT - 8);
        let mut writer = incoming.file.try_clone()?;
        writer.write_all(b"partial")?;
        drop(incoming);
        drop(writer);
        assert_eq!(inbox.budget.available_permits(), LOBBY_LIMIT);
        assert_eq!(fs::read_dir(folder)?.count(), 1);
        assert_eq!(fs::read(other)?, b"preserve");
        Ok(())
    }

    #[test]
    fn committing_a_short_file_or_overwriting_a_neighbor_fails_closed() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let inbox = Arc::new(Inbox::new(dir.path().into()));
        let mut short = inbox.begin(1, 200, "mp4")?;
        short.file.write_all(&[1; 16])?;
        assert!(short.commit().is_err());
        assert_eq!(fs::read_dir(dir.path())?.count(), 0);

        let mut collision = inbox.begin(1, 200, "mp4")?;
        let path = collision.path.clone();
        fs::write(&path, b"existing")?;
        collision.file.write_all(&[2; 200])?;
        assert!(collision.commit().is_err());
        assert_eq!(fs::read(&path)?, b"existing");
        assert_eq!(fs::read_dir(dir.path())?.count(), 1);
        assert_eq!(inbox.budget.available_permits(), LOBBY_LIMIT);
        let mut success = inbox.begin(1, 200, "mp4")?;
        success.file.write_all(&[3; 200])?;
        let clip = success.commit()?;
        assert_eq!(fs::read(&clip.path)?, [3; 200]);
        assert_eq!(inbox.budget.available_permits(), LOBBY_LIMIT - 8);
        Ok(())
    }

    #[test]
    fn concurrent_offers_and_external_additions_count_toward_both_caps() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let inbox = Arc::new(Inbox::new(dir.path().into()));
        let reserve = inbox
            .budget
            .clone()
            .try_acquire_many_owned(LOBBY_LIMIT as u32 - 8)?;
        let last = inbox.begin(2, 32, "mkv")?;
        assert!(inbox.begin(3, 32, "webm").is_err());
        drop((last, reserve));
        assert!(inbox.begin(2, files::MAX_BYTES + 1, "mp4").is_err());
        // 511 existing files leave one 8 MiB reservation. No real large files.
        for n in 0..511 {
            fs::write(dir.path().join(n.to_string()), [])?;
        }
        let last = inbox.begin(2, 32, "mkv")?;
        assert!(inbox.begin(3, 32, "webm").is_err());
        drop(last);
        fs::write(dir.path().join("new"), b"additional file")?;
        assert!(inbox.begin(3, 32, "webm").is_err());
        assert_eq!(fs::read_dir(dir.path())?.count(), 512);
        Ok(())
    }
}
