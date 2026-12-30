use phistudio_core::storage_cleanup::generated;
use std::{fs, io, path::Path};

fn absent_ok<T>(result: io::Result<T>) -> io::Result<()> {
    match result {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn clear_directory(path: &Path) -> io::Result<()> {
    absent_ok(fs::remove_dir_all(path))
}

pub(super) fn workspace(root: &Path) -> anyhow::Result<()> {
    let rooms = crate::multiplayer::storage::cleanup(root);
    let trash = phistudio_core::clean_project_trash(root);
    let audio = old_audio(&root.join("audio-analysis-cache"));
    let exports = old_exports(&root.join("export-cache"));
    rooms?;
    trash?;
    audio?;
    exports?;
    Ok(())
}

fn old_audio(path: &Path) -> io::Result<()> {
    if !path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Ok(());
    }
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let name = entry.file_name();
        if entry.file_type()?.is_file()
            && name
                .to_str()
                .and_then(|s| s.strip_prefix("v1-"))
                .and_then(|s| s.strip_suffix(".bin"))
                .is_some_and(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric()))
        {
            absent_ok(fs::remove_file(entry.path()))?;
        }
    }
    let _ = fs::remove_dir(path);
    Ok(())
}

fn old_exports(path: &Path) -> io::Result<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) => return absent_ok(Err::<(), _>(error)),
    };
    if !meta.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let kind = entry.file_type()?;
        if kind.is_dir() && generated(&name, "phistudio-video-") {
            clear_directory(&entry.path())?;
        } else if kind.is_file()
            && (name
                .strip_suffix(".pez")
                .is_some_and(|s| generated(s, "phistudio-export-"))
                || name
                    .strip_suffix(".zip")
                    .is_some_and(|s| generated(s, "phistudio-history-")))
        {
            absent_ok(fs::remove_file(entry.path()))?;
        }
    }
    let _ = fs::remove_dir(path);
    Ok(())
}

pub(crate) const RUNTIME_OWNER: &[u8] = b"PhiStudio runtime v1";

/// Keep desktop exports, audio analysis and plugin scratch files inside a
/// per-process directory so a later launch can reclaim interrupted work.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn desktop_temporary(root: &Path) -> io::Result<tempfile::TempDir> {
    let dir = root.join(".runtime");
    fs::create_dir_all(&dir)?;
    if !dir.symlink_metadata()?.is_dir() {
        return Err(io::Error::other("Invalid temporary storage directory"));
    }
    let session = tempfile::Builder::new()
        .prefix("session-")
        .tempdir_in(dir)?;
    fs::write(session.path().join(".owner"), RUNTIME_OWNER)?;
    tempfile::env::override_temp_dir(session.path())
        .map_err(|_| io::Error::other("Temporary storage root changed"))?;
    Ok(session)
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub(crate) fn mobile_temporary(_root: &Path, path: std::path::PathBuf) -> io::Result<()> {
    use std::sync::OnceLock;
    static INITIALIZED: OnceLock<std::path::PathBuf> = OnceLock::new();
    if let Some(active) = INITIALIZED.get() {
        return if active == &path {
            Ok(())
        } else {
            Err(io::Error::other("Temporary storage root changed"))
        };
    }
    if let Err(error) = clear_directory(&path) {
        eprintln!("Could not clean temporary storage: {error}");
    }
    fs::create_dir_all(&path)?;
    if !fs::symlink_metadata(&path)?.is_dir() {
        return Err(io::Error::other("Invalid temporary storage directory"));
    }
    tempfile::env::override_temp_dir(&path)
        .map_err(|_| io::Error::other("Temporary storage root changed"))?;
    let _ = INITIALIZED.set(path);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_removes_legacy_caches_and_keeps_saved_data_and_external_exports() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        for file in [
            "audio-analysis-cache/v1-old.bin",
            "export-cache/phistudio-export-AbC123.pez",
            "export-cache/phistudio-history-AbC123.zip",
            "export-cache/phistudio-video-AbC123/movie.mp4",
            "export-cache/My chart.pez",
            "recovery/session.json",
            "projects/active/chart.json",
            "models/open-unmix/model.bin",
        ] {
            let file = root.join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, b"contents").unwrap();
        }
        workspace(root).unwrap();
        assert!(!root.join("audio-analysis-cache").exists());
        assert_eq!(fs::read_dir(root.join("export-cache")).unwrap().count(), 1);
        for file in [
            "export-cache/My chart.pez",
            "recovery/session.json",
            "projects/active/chart.json",
            "models/open-unmix/model.bin",
        ] {
            assert_eq!(fs::read(root.join(file)).unwrap(), b"contents");
        }
    }

    #[test]
    fn cleanup_preserves_unrecognized_names() {
        let root = tempfile::tempdir().unwrap();
        let cache = root.path().join("export-cache");
        fs::create_dir_all(cache.join("phistudio-video-custom-folder")).unwrap();
        fs::write(cache.join("phistudio-export-manual-copy.pez"), b"keep").unwrap();
        workspace(root.path()).unwrap();
        assert_eq!(fs::read_dir(cache).unwrap().count(), 2);
    }
}
