//! An explicit worker scan, never part of normal resource browsing.
use super::*;
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewedFile {
    pub name: String,
    pub bytes: u64,
    pub referenced: bool,
    /// The copy to keep. Prefer an in-use copy, then the first path.
    pub duplicate_of: Option<String>,
    digest: [u8; 32],
}

impl ReviewedFile {
    pub fn can_replace(&self, missing: &MissingFile) -> bool {
        !missing.managed
            && !builtin(&self.name)
            && ResourceKind::from_name(&self.name) == ResourceKind::from_name(&missing.name)
    }
}

#[derive(Debug)]
pub struct MissingFile {
    pub name: String,
    pub first_use: Usage,
    pub count: usize,
    pub managed: bool,
}

#[derive(Debug, Default)]
pub struct Review {
    pub files: Vec<ReviewedFile>,
    pub missing: Vec<MissingFile>,
}

pub(super) fn normalized(name: &str) -> String {
    name.replace('\\', "/")
        .split('/')
        .filter(|part| !matches!(*part, "" | "."))
        .collect::<Vec<_>>()
        .join("/")
}

pub(super) fn builtin(name: &str) -> bool {
    name == "line.png" || crate::note_extras::builtin_hitsound(name)
}

fn protect(refs: &mut BTreeSet<String>, names: BTreeMap<String, usize>) {
    for name in names.into_keys() {
        // Preserve literal leading spaces in authored paths. Some manifest
        // readers also trim their fields, so protect both interpretations.
        let key = normalized(&name).to_lowercase();
        if key.trim() != key && ResourceKind::from_name(key.trim()).is_some() {
            refs.insert(key.trim().to_owned());
        }
        if ResourceKind::from_name(&key).is_some() {
            refs.insert(key);
        }
    }
}

fn protected(
    assets: &Path,
    paths: &[PathBuf],
    doc: &ChartDocument,
    options: &ProjectOptions,
) -> Result<BTreeSet<String>, ChartError> {
    let mut refs = BTreeSet::new();
    protect(&mut refs, references(doc, options)?);
    let mut saved = SavedReferences::load(assets)?;
    protect(&mut refs, std::mem::take(&mut saved.names));
    for relative in paths {
        let source = assets.join(relative);
        let extension = relative
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        // Keep both the last Save and the imported source safe, including
        // unknown JSON properties and references relative to a nested chart.
        let mut names = BTreeMap::new();
        match extension.as_str() {
            "json" => {
                let value = saved
                    .read_json(&source, relative)
                    .map_err(|_| invalid("Could not verify project references"))?;
                count_strings(&value, &mut names);
            }
            "yaml" | "yml" | "csv" | "txt" => {
                if source.metadata()?.len() > 1024 * 1024 {
                    return Err(invalid("Could not verify project references"));
                }
                let text = fs::read_to_string(source)?
                    .replace('\\', "/")
                    .to_lowercase();
                for file in paths {
                    let Some(name) = file.file_name().and_then(|n| n.to_str()) else {
                        continue;
                    };
                    if ResourceKind::from_name(name).is_some()
                        && text.contains(&name.to_lowercase())
                    {
                        refs.insert(file.to_string_lossy().to_lowercase());
                    }
                }
            }
            _ => continue,
        }
        if let Some(dir) = relative.parent().filter(|dir| !dir.as_os_str().is_empty()) {
            for name in names.keys() {
                let key = normalized(&name.to_lowercase());
                if ResourceKind::from_name(&key).is_some() {
                    refs.insert(
                        dir.join(key)
                            .to_string_lossy()
                            .replace('\\', "/")
                            .to_lowercase(),
                    );
                }
            }
        }
        protect(&mut refs, names);
    }
    Ok(refs)
}

fn digest(file: &Path) -> Result<[u8; 32], ChartError> {
    let mut hash = Sha256::new();
    let mut input = fs::File::open(file)?.take(128 * 1024 * 1024 + 1);
    if std::io::copy(&mut input, &mut hash)? > 128 * 1024 * 1024 {
        return Err(invalid("Media exceeds 128 MiB"));
    }
    Ok(hash.finalize().into())
}

pub fn review(
    assets: &Path,
    doc: &ChartDocument,
    options: &ProjectOptions,
) -> Result<Review, ChartError> {
    let paths = crate::package::inventory(assets)?;
    let refs = protected(assets, &paths, doc, options)?;
    let mut files = Vec::new();
    let mut present = BTreeSet::new();
    for relative in paths {
        let name = relative.to_string_lossy().replace('\\', "/");
        present.insert(name.clone());
        if ResourceKind::from_name(&name).is_none() {
            continue;
        }
        let source = path(assets, &name)?;
        files.push(ReviewedFile {
            referenced: refs.contains(&name.to_lowercase()) || builtin(&name),
            name,
            bytes: source.metadata()?.len(),
            digest: digest(&source)?,
            duplicate_of: None,
        });
    }
    files.sort_by(|a, b| b.referenced.cmp(&a.referenced).then(a.name.cmp(&b.name)));
    let mut keep = HashMap::new();
    for file in &mut files {
        let original = keep
            .entry((file.bytes, file.digest))
            .or_insert_with(|| file.name.clone());
        if original != &file.name {
            file.duplicate_of = Some(original.clone());
        }
    }
    files.sort_by(|a, b| b.bytes.cmp(&a.bytes).then(a.name.cmp(&b.name)));
    let mut missing = BTreeMap::new();
    usage::visit(doc, options, |name, usage| {
        let name = normalized(name);
        if !name.is_empty() && !builtin(&name) && !present.contains(&name) {
            let file = missing.entry(name.clone()).or_insert(MissingFile {
                name,
                first_use: usage,
                count: 0,
                managed: false,
            });
            file.count += 1;
            file.managed |= matches!(usage, Usage::PackageMusic | Usage::PackageIllustration);
            if matches!(
                usage,
                Usage::Texture(_)
                    | Usage::Hitsound(_)
                    | Usage::GainSource(_)
                    | Usage::GainRendered(_)
            ) && matches!(file.first_use, Usage::Music | Usage::Background)
            {
                file.first_use = usage;
            }
        }
    });
    Ok(Review {
        files,
        missing: missing.into_values().collect(),
    })
}

#[derive(Debug)]
pub(super) struct Removed {
    pub(super) folder: tempfile::TempDir,
    names: Vec<String>,
}

/// Keep the fast path on filesystems that allow links. Android application
/// storage can allow ordinary file writes while denying link creation.
fn snapshot(source: &Path, dest: &Path) -> Result<tempfile::TempPath, ChartError> {
    match fs::hard_link(source, dest) {
        Ok(()) => Ok(tempfile::TempPath::try_from_path(dest)?),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(e.into()),
        Err(_) => {
            let mut input = fs::File::open(source)?.take(128 * 1024 * 1024 + 1);
            let mut output = fs::File::create_new(dest)?;
            let guard = tempfile::TempPath::try_from_path(dest)?;
            if std::io::copy(&mut input, &mut output)? > 128 * 1024 * 1024 {
                return Err(invalid("Media exceeds 128 MiB"));
            }
            output.sync_all()?;
            Ok(guard)
        }
    }
}

impl Removed {
    pub(super) fn restore(&self, assets: &Path) -> Result<(), ChartError> {
        let mut restored = Vec::new();
        for (index, name) in self.names.iter().enumerate() {
            let dest = path(assets, name)?;
            // Each restored file rolls back on error, including a conflict
            // at the last destination. Never overwrite a new file on Undo.
            restored.push(snapshot(
                &self.folder.path().join(index.to_string()),
                &dest,
            )?);
        }
        crate::package::inventory(assets)?;
        for file in restored {
            file.keep().map_err(|e| e.error)?;
        }
        Ok(())
    }
}

/// Recheck content and references against the approved selection on the worker.
/// Stage backups outside the project before removing any directory entries.
pub fn remove_reviewed(
    root: &Path,
    assets: &Path,
    doc: &ChartDocument,
    options: &ProjectOptions,
    selected: &[ReviewedFile],
) -> Result<ResourceUndo, ChartError> {
    let first = selected
        .first()
        .ok_or_else(|| invalid("Invalid resource selection"))?;
    let current = review(assets, doc, options)?;
    let candidates: BTreeMap<_, _> = current
        .files
        .iter()
        .filter(|f| !f.referenced)
        .map(|f| (&f.name, f))
        .collect();
    let mut seen = BTreeSet::new();
    for file in selected {
        if !seen.insert(&file.name) || candidates.get(&file.name).copied() != Some(file) {
            return Err(invalid("Resource changed since this operation"));
        }
    }
    let base = root.join("resource-undo");
    fs::create_dir_all(&base)?;
    if base.canonicalize()?.starts_with(assets.canonicalize()?)
        || fs::symlink_metadata(&base)?.is_symlink()
    {
        return Err(invalid("Invalid media directory"));
    }
    let mut removed = Removed {
        folder: tempfile::Builder::new().prefix("undo-").tempdir_in(base)?,
        names: Vec::new(),
    };
    let mut sources = Vec::new();
    for (index, file) in selected.iter().enumerate() {
        let source = path(assets, &file.name)?;
        let staged = removed.folder.path().join(index.to_string());
        snapshot(&source, &staged)?.keep().map_err(|e| e.error)?;
        if digest(&staged)? != file.digest {
            return Err(invalid("Resource changed since this operation"));
        }
        sources.push(source);
    }
    // Mark the destructive phase. Interrupted rollback can leave the only surviving copy here.
    let pending = removed.folder.path().join("pending");
    fs::File::create_new(&pending)?.sync_all()?;
    for (file, source) in selected.iter().zip(sources) {
        if let Err(error) = fs::remove_file(source) {
            if let Err(rollback) = removed.restore(assets) {
                // Keep recoverable copies even if the filesystem fails twice.
                let _ = removed.folder.keep();
                return Err(rollback);
            }
            return Err(error.into());
        }
        removed.names.push(file.name.clone());
    }
    let _ = fs::remove_file(pending);
    Ok(ResourceUndo {
        name: first.name.clone(),
        assets: assets.into(),
        before: Some(Backup::Group(removed)),
        after: None,
        additional: vec![],
        restore_name: None,
    })
}
