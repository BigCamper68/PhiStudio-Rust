use super::*;
use phistudio_sdk::PatchOperation;
use std::sync::{Arc, Weak};

/// One resource Undo covers the entire selection. Keep the staged files owned
/// until the inventory, size and format checks have all succeeded.
pub fn import_many(assets: &Path, sources: &[(&Path, &str)]) -> Result<ResourceUndo, ChartError> {
    if sources.is_empty() || sources.len() > 2048 {
        return Err(invalid("Invalid resource selection"));
    }
    let folder = assets.join("phistudio-media");
    fs::create_dir_all(&folder)?;
    if fs::symlink_metadata(&folder)?.file_type().is_symlink() {
        return Err(invalid("Invalid media directory"));
    }
    let mut created = Vec::new();
    let mut remaining = 1024 * 1024 * 1024u64;
    for &(source, name) in sources {
        ResourceKind::from_name(name).ok_or_else(|| invalid("Unsupported resource"))?;
        let file_name = name.rsplit(['/', '\\']).next().unwrap_or_default();
        let file = Path::new(file_name);
        let ext = file
            .extension()
            .and_then(|v| v.to_str())
            .ok_or_else(|| invalid("Unsupported resource"))?;
        let stem = file
            .file_stem()
            .and_then(|v| v.to_str())
            .unwrap_or("media")
            .chars()
            .map(|c| {
                if c.is_control() || "<>:\"|?*".contains(c) {
                    '_'
                } else {
                    c
                }
            })
            .take(48)
            .collect::<String>();
        let mut out = tempfile::NamedTempFile::new_in(&folder)?;
        let n = std::io::copy(
            &mut fs::File::open(source)?.take(remaining.min(128 * 1024 * 1024) + 1),
            &mut out,
        )?;
        remaining = remaining
            .checked_sub(n)
            .ok_or_else(|| invalid("Project exceeds the workspace size limit"))?;
        if n == 0 || n > 128 * 1024 * 1024 {
            return Err(invalid("Media must contain 1 byte–128 MiB"));
        }
        out.as_file().sync_all()?;
        let hash = fingerprint(out.path())?;
        let mut index = 1;
        loop {
            let filename = if index == 1 {
                format!("{stem}.{ext}")
            } else {
                format!("{stem}-{index}.{ext}")
            };
            let dest = folder.join(&filename);
            match reserve(&dest) {
                Ok(slot) => {
                    out.persist(&dest).map_err(|e| e.error)?;
                    created.push((format!("phistudio-media/{filename}"), hash, slot));
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && index < 2050 => {
                    index += 1
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
    crate::package::inventory(assets)?;
    let mut items = Vec::new();
    for (name, hash, file) in created {
        file.keep().map_err(|e| e.error)?;
        items.push((name, hash));
    }
    let (name, hash) = items.remove(0);
    Ok(ResourceUndo {
        assets: assets.into(),
        name,
        before: None,
        after: Some(hash),
        additional: items,
        restore_name: None,
    })
}

pub fn undo_checked(
    change: impl std::borrow::Borrow<ResourceUndo>,
    doc: &ChartDocument,
    options: &ProjectOptions,
) -> Result<(), ChartError> {
    let change = change.borrow();
    if change.before.is_none() {
        let entries = list(&change.assets, doc, options)?;
        if entries.iter().any(|r| {
            !r.unreferenced()
                && (r.name == change.name
                    || change.additional.iter().any(|(name, _)| *name == r.name))
        }) {
            return Err(invalid(
                "This resource is referenced by a chart or package settings",
            ));
        }
    }
    restore(change)
}

/// Android may deny link(2), including the fallback used by persist_noclobber.
/// Claim a fresh name inside the private workspace before replacing our own
/// empty file. On a failed rename the guard removes only the reservation.
fn reserve(dest: &Path) -> std::io::Result<tempfile::TempPath> {
    fs::File::create_new(dest)?;
    tempfile::TempPath::try_from_path(dest)
}

pub(super) fn move_file(source: &Path, dest: &Path) -> Result<(), ChartError> {
    let slot = reserve(dest)?;
    fs::rename(source, dest)?;
    slot.keep().map_err(|e| e.error)?;
    Ok(())
}

pub struct PreparedRename {
    source: Weak<ChartDocument>,
    assets: PathBuf,
    old: String,
    new: String,
    action: RenameAction,
}

enum RenameAction {
    Move {
        hash: (u64, u64),
    },
    Relink {
        staged: Option<tempfile::NamedTempFile>,
        patch: crate::patch::PatchDelta,
    },
}

pub fn prepare_rename(
    assets: &Path,
    doc: &Arc<ChartDocument>,
    options: &ProjectOptions,
    old: &str,
    filename: &str,
) -> Result<PreparedRename, ChartError> {
    let filename = filename.trim();
    if filename.is_empty()
        || filename.len() > 240
        || filename.starts_with('.')
        || filename
            .chars()
            .any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
    {
        return Err(invalid("Invalid resource name"));
    }
    let old_path = Path::new(old);
    if ResourceKind::from_name(old).is_none()
        || old_path.extension() != Path::new(filename).extension()
    {
        return Err(invalid("Replacement must use the same file format"));
    }
    let new = old_path
        .with_file_name(filename)
        .to_string_lossy()
        .replace('\\', "/");
    if ["line.png", "tap.mp3", "drag.mp3", "flick.mp3"].contains(&new.as_str())
        || ["line.png", "tap.mp3", "drag.mp3", "flick.mp3"].contains(&old)
    {
        return Err(invalid("Reserved resource name"));
    }
    let entries = list(assets, doc, options)?;
    if entries.iter().any(|e| e.name.eq_ignore_ascii_case(&new))
        || path(assets, &new)?.try_exists()?
    {
        return Err(invalid("Resource name already exists"));
    }
    let entry = entries
        .iter()
        .find(|r| r.name == old)
        .ok_or_else(|| invalid("Resource no longer exists"))?;
    let uses = usages(doc, options, old);
    if uses
        .iter()
        .any(|u| matches!(u, Usage::PackageMusic | Usage::PackageIllustration))
    {
        return Err(invalid("This file is managed by the package manifest"));
    }
    if uses.is_empty() && !entry.unreferenced() {
        return Err(invalid("No editable references in this chart"));
    }
    let patch = link_patch(doc, uses, &new)?;
    let source = path(assets, old)?;
    let hash = fingerprint(&source)?;
    let action = if let Some(patch) = patch {
        let mut staged = tempfile::NamedTempFile::new_in(
            source
                .parent()
                .ok_or_else(|| invalid("Invalid resource path"))?,
        )?;
        std::io::copy(
            &mut fs::File::open(&source)?.take(128 * 1024 * 1024 + 1),
            &mut staged,
        )?;
        staged.as_file().sync_all()?;
        if fingerprint(staged.path())? != hash {
            return Err(invalid("Resource changed since this operation"));
        }
        crate::package::inventory(assets)?;
        RenameAction::Relink {
            staged: Some(staged),
            patch,
        }
    } else {
        RenameAction::Move { hash }
    };
    Ok(PreparedRename {
        source: Arc::downgrade(doc),
        assets: assets.into(),
        old: old.into(),
        new,
        action,
    })
}

fn link_patch(
    doc: &ChartDocument,
    uses: Vec<Usage>,
    new: &str,
) -> Result<Option<crate::patch::PatchDelta>, ChartError> {
    let operations = uses
        .into_iter()
        .filter_map(Usage::pointer)
        .map(|path| PatchOperation::Replace {
            path,
            value: serde_json::Value::String(new.to_owned()),
        })
        .collect();
    crate::patch::prepare_edits(doc, operations, crate::patch::EditSource::Editor)
}

/// Repair only known fields of the current chart. Never modify a manifest
/// or substitute a different media type for an absent file.
pub fn prepare_relink(
    assets: &Path,
    doc: &Arc<ChartDocument>,
    options: &ProjectOptions,
    old: &str,
    new: &str,
) -> Result<PreparedRename, ChartError> {
    if cleanup::builtin(old)
        || cleanup::builtin(new)
        || ResourceKind::from_name(old).is_none()
        || ResourceKind::from_name(old) != ResourceKind::from_name(new)
        || path(assets, old)?.try_exists()?
        || !path(assets, new)?.is_file()
        || crate::package::relative(new)?
            .to_string_lossy()
            .replace('\\', "/")
            != new
    {
        return Err(invalid("Resource changed since this operation"));
    }
    let mut uses = Vec::new();
    usage::visit(doc, options, |name, usage| {
        if cleanup::normalized(name) == old {
            uses.push(usage);
        }
    });
    if uses
        .iter()
        .any(|u| matches!(u, Usage::PackageMusic | Usage::PackageIllustration))
    {
        return Err(invalid("This file is managed by the package manifest"));
    }
    let patch = link_patch(doc, uses, new)?
        .ok_or_else(|| invalid("No editable references in this chart"))?;
    Ok(PreparedRename {
        source: Arc::downgrade(doc),
        assets: assets.into(),
        old: old.into(),
        new: new.into(),
        action: RenameAction::Relink {
            staged: None,
            patch,
        },
    })
}

impl PreparedRename {
    pub(crate) fn label(&self) -> &'static str {
        if matches!(self.action, RenameAction::Relink { staged: None, .. }) {
            "Relink resource"
        } else {
            "Rename resource"
        }
    }

    pub fn name(&self) -> &str {
        &self.new
    }
    pub(crate) fn publish(
        self,
        doc: &Arc<ChartDocument>,
    ) -> Result<(Option<crate::patch::PatchDelta>, Option<ResourceUndo>), ChartError> {
        if !self.source.ptr_eq(&Arc::downgrade(doc)) {
            return Err(invalid("Resource changed since this operation"));
        }
        let dest = path(&self.assets, &self.new)?;
        let source = path(&self.assets, &self.old)?;
        match self.action {
            RenameAction::Relink { staged, patch } => {
                // Previous chart versions, the last Save and chart Undo must all
                // keep resolving the original bytes until explicitly cleaned up.
                if let Some(staged) = staged {
                    let slot = reserve(&dest)?;
                    staged.persist(&dest).map_err(|e| e.error)?;
                    slot.keep().map_err(|e| e.error)?;
                } else if source.try_exists()? || !dest.is_file() {
                    return Err(invalid("Resource changed since this operation"));
                }
                Ok((Some(patch), None))
            }
            RenameAction::Move { hash } => {
                move_file(&source, &dest)?;
                Ok((
                    None,
                    Some(ResourceUndo {
                        assets: self.assets,
                        name: self.new,
                        before: None,
                        after: Some(hash),
                        additional: Vec::new(),
                        restore_name: Some(self.old),
                    }),
                ))
            }
        }
    }
}
