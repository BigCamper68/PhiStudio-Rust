//! A guest workspace and its transfer cache share one lifetime, including retries.
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use tempfile::TempDir;

pub struct Temporary {
    // Drop the lock before TempDir removes the files (including on Windows).
    _lock: fs::File,
    directory: TempDir,
    pub allow_copies: bool,
}

fn sessions(root: &Path) -> PathBuf {
    root.join("phistudio-room-sessions")
}

impl Temporary {
    pub fn new(root: Option<&Path>, allow_copies: bool) -> io::Result<Self> {
        let parent = sessions(root.unwrap_or(&std::env::temp_dir()));
        fs::create_dir_all(&parent)?;
        if !parent.symlink_metadata()?.is_dir() {
            return Err(io::Error::other("Invalid room storage"));
        }
        let directory = tempfile::Builder::new()
            .prefix("guest-")
            .tempdir_in(parent)?;
        // Publish the marker only after taking its lock, so concurrent startup
        // cleanup cannot mistake a newly created workspace for an abandoned one.
        let marker = tempfile::NamedTempFile::new_in(directory.path())?;
        fs2::FileExt::lock_exclusive(marker.as_file())?;
        let lock = marker.persist(directory.path().join("active"))?;
        Ok(Self {
            _lock: lock,
            directory,
            allow_copies,
        })
    }

    pub fn path(&self) -> &Path {
        self.directory.path()
    }
}

// Only reclaim abandoned sessions. Another instance or a transfer may still own one.
pub fn cleanup(root: &Path) -> io::Result<()> {
    let parent = sessions(root);
    if !parent.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Ok(());
    }
    for entry in fs::read_dir(parent)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir()
            || !entry.file_name().to_string_lossy().starts_with("guest-")
        {
            continue;
        }
        let marker = entry.path().join("active");
        if !marker.symlink_metadata().is_ok_and(|m| m.is_file()) {
            continue;
        }
        if let Ok(lock) = fs::File::options().read(true).write(true).open(marker)
            && fs2::FileExt::try_lock_exclusive(&lock).is_ok()
        {
            fs::remove_dir_all(entry.path())?;
        }
    }
    Ok(())
}
