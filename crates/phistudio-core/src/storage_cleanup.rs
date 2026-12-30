//! Coordinate workspace maintenance across editor instances and independent workers.
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::Mutex,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Policy {
    pub automatic: bool,
    pub cache_mib: u32,
    pub cache_days: u32,
    pub partial_hours: u32,
    pub plugin_days: u32,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            automatic: true,
            cache_mib: 512,
            cache_days: 7,
            partial_hours: 48,
            plugin_days: 7,
        }
    }
}
impl Policy {
    pub fn normalize(&mut self) {
        self.cache_mib = self.cache_mib.clamp(16, 8192);
        self.cache_days = self.cache_days.clamp(1, 90);
        self.partial_hours = self.partial_hours.clamp(1, 168);
        self.plugin_days = self.plugin_days.clamp(1, 90);
    }
}

fn lock_file(root: &Path, name: &str) -> io::Result<File> {
    let path = root.join(name);
    match fs::symlink_metadata(&path) {
        Ok(meta) if !meta.is_file() => return Err(io::Error::other("Invalid workspace lock")),
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
}

fn try_exclusive(file: &File) -> io::Result<()> {
    fs2::FileExt::try_lock_exclusive(file).map_err(|error| {
        if error.raw_os_error() == fs2::lock_contended_error().raw_os_error() {
            io::ErrorKind::WouldBlock.into()
        } else {
            error
        }
    })
}

pub struct Session {
    root: PathBuf,
    active: Mutex<File>,
}
impl Session {
    /// Hold a shared lease for the lifetime of an editor or independent file operation.
    pub fn open(root: &Path) -> io::Result<Self> {
        let root = root.canonicalize()?;
        let gate = lock_file(&root, ".maintenance-gate")?;
        fs2::FileExt::lock_shared(&gate)?;
        let file = lock_file(&root, ".maintenance-lock")?;
        fs2::FileExt::lock_shared(&file)?;
        Ok(Self {
            root,
            active: Mutex::new(file),
        })
    }

    /// The gate serializes lock conversion, including on systems without atomic upgrades.
    /// Never wait for another editor to exit or for a transfer to finish.
    pub fn exclusive<T>(&self, action: impl FnOnce(&Path) -> T) -> io::Result<T> {
        let file = self
            .active
            .lock()
            .map_err(|_| io::Error::other("Maintenance interrupted"))?;
        let gate = lock_file(&self.root, ".maintenance-gate")?;
        try_exclusive(&gate)?;
        fs2::FileExt::unlock(&*file)?;
        let result = try_exclusive(&file).map(|_| action(&self.root));
        if result.is_ok() {
            fs2::FileExt::unlock(&*file)?;
        }
        fs2::FileExt::lock_shared(&*file)?;
        result
    }
}

pub fn generated(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .is_some_and(|id| id.len() == 6 && id.bytes().all(|c| c.is_ascii_alphanumeric()))
}

/// Paths are returned only for the current scan. Call again under an exclusive
/// session before applying a previously displayed selection.
pub fn unused_drafts(
    root: &Path,
    workspace: &Path,
    protected: &[PathBuf],
) -> Result<Vec<PathBuf>, crate::ChartError> {
    crate::vcs::candidates(root, workspace, protected)
}
