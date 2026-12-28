//! Scanning reads names, timestamps and sizes. Visible local videos can be
//! thumbnailed separately. Inbox previews require an explicit click.
use super::files::{self, extension, local_path, pin_folder};
use anyhow::{Result, ensure};
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Source {
    Recording,
    Received,
    Edit,
}

#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub struct Item {
    pub path: PathBuf,
    pub size: u64,
    pub modified: SystemTime,
    pub source: Source,
}

#[derive(Default)]
pub struct Library {
    pub items: Vec<Item>,
    pub linked: BTreeSet<PathBuf>,
    pub incomplete: bool,
}

const LIMIT: u64 = 4 * 1024 * 1024;
static WRITER: Mutex<()> = Mutex::new(());

pub fn edits() -> Result<PathBuf> {
    files::subfolder("Edits")
}

fn links(path: &Path) -> Result<BTreeSet<PathBuf>> {
    let mut file = match fs::File::options()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Default::default()),
        Err(e) => return Err(e.into()),
    };
    let m = file.metadata()?;
    ensure!(
        m.is_file() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 && m.len() <= LIMIT,
        "Check library.json."
    );
    let mut data = Vec::new();
    (&mut file).take(LIMIT + 1).read_to_end(&mut data)?;
    Ok(serde_json::from_slice(&data)?)
}

// A link never grants permission to share or changes the recorder's watch folder.
pub fn link(path: &Path, add: bool) -> Result<()> {
    ensure!(
        local_path(path) && path.parent().is_some(),
        "Choose a local clip or folder."
    );
    let _writer = WRITER.lock().unwrap();
    let _ = edits()?;
    let root = files::profile_path()?;
    let _pin = pin_folder(&root)?;
    let index = root.join("library.json");
    let mut paths = links(&index)?;
    let changed = if add {
        paths.insert(path.to_owned())
    } else {
        paths.remove(path)
    };
    if changed {
        let data = serde_json::to_vec(&paths)?;
        ensure!(
            data.len() as u64 <= LIMIT,
            "Library list is full. Remove an old link first."
        );
        let mut temp = tempfile::NamedTempFile::new_in(&root)?;
        temp.write_all(&data)?;
        temp.as_file().sync_all()?;
        temp.persist(index)?;
    }
    Ok(())
}

pub fn scan(folders: Vec<PathBuf>) -> Result<Library> {
    let inbox = files::inbox()?;
    let edits = edits()?;
    let root = files::profile_path()?;
    let _pin = pin_folder(&root)?;
    let mut library = Library::default();
    match links(&root.join("library.json")) {
        Ok(paths) => library.linked = paths,
        Err(_) => library.incomplete = true,
    }
    let mut seen = HashSet::new();
    let mut budget = 100_000usize;
    let mut pending = folders
        .into_iter()
        .chain(library.linked.iter().cloned())
        .map(|path| (path, Source::Recording))
        .collect::<Vec<_>>();
    pending.extend([(inbox, Source::Received), (edits, Source::Edit)]);
    while let Some((path, source)) = pending.pop() {
        if budget == 0 {
            library.incomplete = true;
            break;
        }
        if !seen.insert(path.clone()) || !local_path(&path) {
            continue;
        }
        let Some(parent) = path.parent() else {
            continue;
        };
        let Ok(_parent) = pin_folder(parent) else {
            library.incomplete = true;
            continue;
        };
        let Ok(meta) = path.symlink_metadata() else {
            library.incomplete = true;
            continue;
        };
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            continue;
        }
        if meta.is_dir() {
            if path == root {
                continue;
            }
            let Ok(_guard) = pin_folder(&path) else {
                library.incomplete = true;
                continue;
            };
            let Ok(entries) = fs::read_dir(&path) else {
                library.incomplete = true;
                continue;
            };
            for entry in entries {
                if budget == 0 {
                    library.incomplete = true;
                    break;
                }
                budget -= 1;
                let Ok(entry) = entry else {
                    library.incomplete = true;
                    continue;
                };
                let Ok(info) = entry.metadata() else { continue };
                if info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                    continue;
                }
                let child = entry.path();
                if info.is_dir() && source == Source::Recording {
                    pending.push((child, source));
                } else if info.is_file()
                    && extension(&child).is_some()
                    && local_path(&child)
                    && seen.insert(child.clone())
                {
                    library.add(child, info, source);
                }
            }
        } else if meta.is_file() && extension(&path).is_some() {
            library.add(path, meta, source);
        }
    }
    library
        .items
        .sort_by(|a, b| b.modified.cmp(&a.modified).then(a.path.cmp(&b.path)));
    Ok(library)
}

impl Library {
    fn add(&mut self, path: PathBuf, info: fs::Metadata, source: Source) {
        if info.len() >= 12 {
            self.items.push(Item {
                path,
                size: info.len(),
                modified: info.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                source,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn library_works_without_a_lobby_and_never_opens_received_videos() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let game = dir.path().join("Game");
        fs::create_dir(&game)?;
        let item = game.join("test.MP4");
        fs::write(&item, [0; 48])?;
        fs::write(game.join("skip.txt"), [1; 48])?;
        fs::write(files::inbox()?.join("player.mkv"), [0; 32])?;
        fs::write(files::inbox()?.join("incoming.part"), [0; 32])?;
        fs::write(edits()?.join("edit.mp4"), [0; 32])?;
        assert!(files::check_folder(&edits()?).is_err());
        link(dir.path(), true)?;
        link(&item, true)?;
        let l = scan(vec![dir.path().to_owned()])?;
        assert_eq!(l.items.len(), 3);
        assert!(l.items.iter().any(|i| i.source == Source::Received));
        assert!(l.items.iter().any(|i| i.source == Source::Edit));
        assert_eq!(scan(vec![])?.items.len(), 3);
        link(dir.path(), false)?;
        link(&item, false)?;
        assert_eq!(scan(vec![])?.items.len(), 2);
        assert!(item.exists());
        Ok(())
    }
}
