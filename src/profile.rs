//! Keep the portable profile separate from package-owned LocalState. Explorer
//! and notification services must see the same physical path as ClipSync.
use anyhow::{Context, Result, ensure};
use std::path::PathBuf;
use std::sync::OnceLock;
use windows_sys::Win32::{
    Foundation::{APPMODEL_ERROR_NO_PACKAGE, ERROR_INSUFFICIENT_BUFFER},
    Storage::Packaging::Appx::GetCurrentPackageFamilyName,
};

fn has_identity(result: u32) -> Result<bool> {
    match result {
        APPMODEL_ERROR_NO_PACKAGE => Ok(false),
        ERROR_INSUFFICIENT_BUFFER => Ok(true),
        other => Err(std::io::Error::from_raw_os_error(other as i32))
            .context("Could not check the ClipSync package identity."),
    }
}

pub(crate) fn packaged() -> Result<bool> {
    let mut length = 0;
    // SAFETY: this is a size query. No output buffer is required.
    has_identity(unsafe { GetCurrentPackageFamilyName(&mut length, std::ptr::null_mut()) })
}

fn resolve(root: PathBuf) -> Result<PathBuf> {
    ensure!(
        crate::clips::local_path(&root),
        "Local app data is unavailable."
    );
    Ok(root.join("ClipSync"))
}

pub(crate) fn directory() -> Result<PathBuf> {
    // Resolve once before startup workers run. Never fall back to portable
    // storage if a package has an identity but its data folder is unavailable.
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    if let Some(path) = DIR.get() {
        return Ok(path.clone());
    }
    let root = if packaged()? {
        windows::Storage::ApplicationData::Current()?
            .LocalFolder()?
            .Path()?
            .to_os_string()
    } else {
        std::env::var_os("LOCALAPPDATA").context("Local app data is unavailable.")?
    };
    let path = resolve(root.into())?;
    Ok(DIR.get_or_init(|| path).clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Runs inside the disposable CI installation via Invoke-CommandInDesktopPackage"]
    fn packaged_profile_smoke() -> Result<()> {
        ensure!(packaged()?, "Missing package identity");
        let path = directory()?;
        ensure!(path.ends_with(r"LocalState\ClipSync"));
        let parent = path.parent().context("Missing LocalState")?;
        let _guard = crate::clips::pin_folder(parent)?;
        std::fs::create_dir_all(&path)?;
        let _profile = crate::clips::pin_folder(&path)?;
        let mut probe = tempfile::NamedTempFile::new_in(&path)?;
        std::io::Write::write_all(&mut probe, b"ClipSync")?;
        let marker = path.join("packaged-test.ok");
        probe.persist_noclobber(&marker)?;
        ensure!(std::fs::read(marker)? == b"ClipSync");
        Ok(())
    }

    #[test]
    fn identity_query_does_not_confuse_failure_with_portable() {
        assert!(!has_identity(APPMODEL_ERROR_NO_PACKAGE).unwrap());
        assert!(has_identity(ERROR_INSUFFICIENT_BUFFER).unwrap());
        assert!(has_identity(5).is_err());
    }

    #[test]
    fn data_paths_keep_the_real_inbox_visible_to_explorer() {
        for base in [
            r"C:\Users\A B\AppData\Local",
            r"C:\Profiles\Å\Packages\Test_123\LocalState",
        ] {
            assert_eq!(
                resolve(base.into()).unwrap().join("Inbox"),
                PathBuf::from(base).join(r"ClipSync\Inbox")
            );
        }
        for invalid in [
            r"relative",
            r"C:relative",
            r"\\server\share",
            r"C:\Local\..\Elsewhere",
        ] {
            assert!(resolve(invalid.into()).is_err());
        }
    }
}
