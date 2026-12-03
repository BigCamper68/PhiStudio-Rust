use super::{ProjectLocation, invalid};
use crate::{ChartError, library, storage};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek},
    path::{Component, Path, PathBuf},
    sync::Arc,
};

const TRASH: &str = ".project-trash";
const PREFIX: &str = "deleted-";

#[derive(Clone, Debug)]
pub struct TrashedProject {
    pub original: PathBuf,
    entry: PathBuf,
    pub name: String,
    // Another editor using the same workspace must leave this Undo slot alone.
    lease: Arc<File>,
}

impl TrashedProject {
    pub fn entry(&self) -> &Path {
        &self.entry
    }
}

#[derive(Serialize, Deserialize)]
struct TrashRecord {
    version: u32,
    folder: String,
}

fn optional<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn directory(path: &Path) -> Result<bool, ChartError> {
    match optional(fs::symlink_metadata(path))? {
        Some(meta) if meta.is_dir() => Ok(true),
        None => Ok(false),
        _ => Err(invalid(format!(
            "Invalid storage directory: {}",
            path.display()
        ))),
    }
}

fn lock(root: &Path) -> Result<File, ChartError> {
    let path = root.join(".project-trash.lock");
    if optional(fs::symlink_metadata(&path))?.is_some_and(|meta| !meta.is_file()) {
        return Err(invalid("Invalid project trash lock"));
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    FileExt::lock_exclusive(&file)?;
    Ok(file)
}

fn record_file(entry: &Path) -> Result<Option<File>, ChartError> {
    let path = entry.join("entry.json");
    let Some(meta) = optional(fs::symlink_metadata(&path))? else {
        return Ok(None);
    };
    if !meta.is_file() || meta.len() > 16 * 1024 {
        return Err(invalid("Invalid trash record"));
    }
    Ok(Some(OpenOptions::new().read(true).write(true).open(path)?))
}

fn record(mut file: &File) -> Result<TrashRecord, ChartError> {
    file.rewind()?;
    let record: TrashRecord = crate::json_io::read(file.take(16 * 1024 + 1))?;
    let mut components = Path::new(&record.folder).components();
    if record.version != 1
        || !matches!(components.next(), Some(Component::Normal(_)))
        || components.next().is_some()
    {
        return Err(invalid("Invalid trash project path"));
    }
    Ok(record)
}

fn entry_record(root: &Path, trash: &TrashedProject) -> Result<TrashRecord, ChartError> {
    if trash.entry.parent() != Some(root.join(TRASH).as_path())
        || !directory(&root.join(TRASH))?
        || !directory(&trash.entry)?
    {
        return Err(invalid("Project is outside the private trash"));
    }
    let info = record(&trash.lease)?;
    if library::projects_root(root)?.join(&info.folder) != trash.original {
        return Err(invalid("Trash record does not match the deleted project"));
    }
    Ok(info)
}

pub fn trash_project(
    root: &Path,
    workspace: &Path,
    name: &str,
) -> Result<TrashedProject, ChartError> {
    let root = root.canonicalize()?;
    let _lock = lock(&root)?;
    let original = library::checked_workspace(&root, workspace)?;
    let trash = root.join(TRASH);
    if !directory(&trash)? {
        fs::create_dir(&trash)?;
    }
    let slot = tempfile::Builder::new().prefix(PREFIX).tempdir_in(trash)?;
    let info = TrashRecord {
        version: 1,
        folder: original
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| invalid("Invalid project folder"))?
            .into(),
    };
    storage::write_json(&slot.path().join("entry.json"), &info)?;
    let lease = record_file(slot.path())?.ok_or_else(|| invalid("Missing trash record"))?;
    FileExt::lock_exclusive(&lease)?;
    fs::rename(&original, slot.path().join("project"))?;
    let entry = slot.keep();

    let last = root.join("last-project.json");
    if let Ok(file) = File::open(&last)
        && let Ok(location) = crate::json_io::read::<ProjectLocation>(file.take(64 * 1024))
        && location.chart.starts_with(&original)
    {
        let _ = fs::remove_file(last);
    }
    Ok(TrashedProject {
        original,
        entry,
        name: name.into(),
        lease: Arc::new(lease),
    })
}

pub fn restore_project(root: &Path, trash: &TrashedProject) -> Result<PathBuf, ChartError> {
    let root = root.canonicalize()?;
    let _lock = lock(&root)?;
    entry_record(&root, trash)?;
    let source = trash.entry.join("project");
    if !directory(&source)? {
        return Err(invalid("Missing trashed project"));
    }
    if optional(fs::symlink_metadata(&trash.original))?.is_some() {
        return Err(invalid("A project already occupies the original folder"));
    }
    fs::rename(source, &trash.original)?;
    // The project is restored even if removal of its empty slot must be retried.
    let _ = remove_slot(&trash.entry);
    Ok(trash.original.clone())
}

fn remove_slot(entry: &Path) -> Result<(), ChartError> {
    optional(fs::remove_dir_all(entry))?;
    if let Some(parent) = entry.parent() {
        // Other instances or unrecognized entries can still be present.
        let _ = fs::remove_dir(parent);
    }
    Ok(())
}

fn purge_entry(root: &Path, entry: &Path, info: Option<TrashRecord>) -> Result<(), ChartError> {
    if let Some(info) = info
        && optional(fs::symlink_metadata(
            library::projects_root(root)?.join(&info.folder),
        ))?
        .is_none()
    {
        let versions = root.join("versions");
        if directory(&versions)? {
            optional(fs::remove_dir_all(versions.join(&info.folder)))?;
        }
        let library = root.join("library");
        if directory(&library)? {
            optional(fs::remove_file(
                library.join(format!("{}.json", info.folder)),
            ))?;
        }
        let activity = root.join("activity");
        if directory(&activity)? {
            for extension in ["json", "lock"] {
                optional(fs::remove_file(
                    activity.join(format!("{}.{extension}", info.folder)),
                ))?;
            }
        }
    }
    remove_slot(entry)
}

pub fn discard_trashed_project(root: &Path, trash: &TrashedProject) -> Result<(), ChartError> {
    let root = root.canonicalize()?;
    let _lock = lock(&root)?;
    let info = entry_record(&root, trash)?;
    purge_entry(&root, &trash.entry, Some(info))
}

/// Remove old Undo slots after a restart, including those left by older builds.
pub fn clean_project_trash(root: &Path) -> Result<(), ChartError> {
    let root = root.canonicalize()?;
    let _lock = lock(&root)?;
    let mut problem = None;
    for name in ["trash", "Trash", TRASH] {
        let bin = root.join(name);
        let sweep = || -> Result<(), ChartError> {
            if !directory(&bin)? {
                return Ok(());
            }
            for entry in fs::read_dir(&bin)? {
                let entry = entry?;
                let owned = entry
                    .file_name()
                    .to_str()
                    .and_then(|name| name.strip_prefix(PREFIX))
                    .is_some_and(|id| {
                        !id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric())
                    });
                if !owned || !entry.file_type()?.is_dir() {
                    continue;
                }
                let path = entry.path();
                let purge = (|| {
                    let lease = record_file(&path)?;
                    if let Some(file) = &lease {
                        match FileExt::try_lock_exclusive(file) {
                            Ok(()) => {}
                            Err(error)
                                if error.raw_os_error()
                                    == fs2::lock_contended_error().raw_os_error() =>
                            {
                                return Ok(());
                            }
                            Err(error) => return Err(error.into()),
                        }
                    }
                    let info = lease.as_ref().map(record).transpose()?;
                    purge_entry(&root, &path, info)
                })();
                if let Err(error) = purge {
                    problem.get_or_insert(error);
                }
            }
            let _ = fs::remove_dir(bin);
            Ok(())
        };
        if let Err(error) = sweep() {
            problem.get_or_insert(error);
        }
    }
    problem.map_or(Ok(()), Err)
}
