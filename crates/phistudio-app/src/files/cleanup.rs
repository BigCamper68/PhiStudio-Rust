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
    crate::multiplayer::storage::cleanup(root)?;
    let trash = phistudio_core::clean_project_trash(root);
    let audio = clear_directory(&root.join("audio-analysis-cache"));
    let exports = old_exports(&root.join("export-cache"));
    trash?;
    audio?;
    exports?;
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
        if kind.is_dir() && name.starts_with("phistudio-video-") {
            clear_directory(&entry.path())?;
        } else if kind.is_file()
            && ((name.starts_with("phistudio-export-") && name.ends_with(".pez"))
                || (name.starts_with("phistudio-history-") && name.ends_with(".zip")))
        {
            absent_ok(fs::remove_file(entry.path()))?;
        }
    }
    let _ = fs::remove_dir(path);
    Ok(())
}

#[cfg(any(test, target_os = "android", target_os = "ios"))]
fn old_staging(path: &Path, prefixes: &[&str]) -> io::Result<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) => return absent_ok(Err::<(), _>(error)),
    };
    if meta.is_dir() {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            if entry.file_type()?.is_dir()
                && prefixes.iter().any(|prefix| {
                    entry
                        .file_name()
                        .to_str()
                        .and_then(|name| name.strip_prefix(*prefix))
                        .is_some_and(|id| {
                            id.len() == 6 && id.bytes().all(|ch| ch.is_ascii_alphanumeric())
                        })
                })
            {
                clear_directory(&entry.path())?;
            }
        }
    }
    Ok(())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub(crate) fn mobile_temporary(root: &Path, path: std::path::PathBuf) -> io::Result<()> {
    use std::sync::OnceLock;
    static INITIALIZED: OnceLock<std::path::PathBuf> = OnceLock::new();
    if let Some(active) = INITIALIZED.get() {
        return if active == &path {
            Ok(())
        } else {
            Err(io::Error::other("Temporary storage root changed"))
        };
    }
    let stale = [
        clear_directory(&path),
        old_staging(&root.join("staging"), &["project-", "generation-"]),
        old_staging(&root.join("projects"), &[".importing-"]),
    ];
    for result in stale {
        if let Err(error) = result {
            eprintln!("Could not clean temporary storage: {error}");
        }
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
    fn interrupted_import_cleanup_keeps_published_and_unrecognized_folders() {
        let root = tempfile::tempdir().unwrap();
        for id in [
            ".importing-AbC123",
            "project-import-AbC345",
            ".importing-not-a-stage",
        ] {
            fs::create_dir(root.path().join(id)).unwrap();
        }
        old_staging(root.path(), &[".importing-"]).unwrap();
        assert!(!root.path().join(".importing-AbC123").exists());
        assert!(root.path().join("project-import-AbC345").exists());
        assert!(root.path().join(".importing-not-a-stage").exists());
    }
}
