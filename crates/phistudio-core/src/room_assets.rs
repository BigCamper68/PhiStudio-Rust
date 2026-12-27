//! Immutable file inventory for a room. Never serve paths supplied by a peer.
pub mod storage;

use crate::{ChartDocument, ChartError, ProjectLocation, ProjectOptions, package, resources};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub const BLOCK: usize = 1024 * 1024;
const MAX_SIZE: u64 = 128 * 1024 * 1024;
fn invalid() -> ChartError {
    ChartError::Invalid("Invalid multiplayer resource".into())
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    pub hash: [u8; 32],
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub title: String,
    pub options: ProjectOptions,
    pub files: Vec<Asset>,
}

fn allowed(name: &str) -> bool {
    resources::ResourceKind::from_name(name).is_some()
        || name
            .rsplit_once('.')
            .is_some_and(|(_, ext)| matches!(ext, "glsl" | "frag" | "vert"))
}

fn validate_name(name: &str) -> Result<(), ChartError> {
    if !allowed(name)
        || package::project_entry_path(name)? != name
        || name.split('/').any(|p| {
            p.starts_with('.') || p.ends_with(['.', ' ']) || p.chars().any(char::is_control)
        })
    {
        return Err(invalid());
    }
    Ok(())
}

impl Manifest {
    pub fn total(&self) -> Result<u64, ChartError> {
        if self.files.len() > package::MAX_PROJECT_ENTRIES
            || self.title.len() > 4096
            || serde_json::to_vec(&self.options)?.len() > 1024 * 1024
        {
            return Err(invalid());
        }
        let mut names = BTreeSet::new();
        let mut total = 0;
        for file in &self.files {
            validate_name(&file.name)?;
            if file.size > MAX_SIZE || !names.insert(file.name.to_lowercase()) {
                return Err(invalid());
            }
            total += file.size;
        }
        for reference in [&self.options.music, &self.options.illustration]
            .into_iter()
            .flatten()
        {
            validate_name(reference)?;
            if !self.files.iter().any(|f| &f.name == reference) {
                return Err(invalid());
            }
        }
        if total > package::MAX_PROJECT_BYTES {
            return Err(invalid());
        }
        Ok(total)
    }
}

#[derive(Clone)]
pub struct Bundle {
    pub manifest: Manifest,
    sources: Vec<std::sync::Arc<tempfile::TempPath>>,
}

impl Bundle {
    pub fn capture(
        doc: &ChartDocument,
        options: ProjectOptions,
        assets: Option<&Path>,
    ) -> Result<Self, ChartError> {
        let mut refs = BTreeSet::new();
        if let Some(root) = assets {
            refs.extend(resources::references(doc, &options)?.into_keys());
            // Include earlier imports even if no line uses them yet. Avoid
            // enumerating arbitrary files beside a standalone chart.
            let folder = root.join("phistudio-media");
            if folder.is_dir() && !folder.is_symlink() {
                for entry in fs::read_dir(folder)? {
                    let entry = entry?;
                    if entry.file_type()?.is_file()
                        && let Some(name) = entry.file_name().to_str()
                        && resources::ResourceKind::from_name(name).is_some()
                    {
                        refs.insert(format!("phistudio-media/{name}"));
                    }
                }
            }
        }
        Self::stage(doc.name().to_owned(), options, assets, refs)
    }

    pub fn imports(root: &Path, names: BTreeSet<String>) -> Result<Self, ChartError> {
        let count = names.len();
        let delta = Self::stage(String::new(), ProjectOptions::default(), Some(root), names)?;
        if delta.manifest.files.len() != count {
            return Err(invalid());
        }
        Ok(delta)
    }

    fn stage(
        title: String,
        mut options: ProjectOptions,
        assets: Option<&Path>,
        refs: BTreeSet<String>,
    ) -> Result<Self, ChartError> {
        let mut sources = Vec::new();
        let mut files = Vec::new();
        if let Some(root) = assets {
            for reference in [&mut options.music, &mut options.illustration]
                .into_iter()
                .flatten()
            {
                *reference = package::project_entry_path(reference)?;
            }
            let root = root.canonicalize()?;

            let mut total = 0;
            let mut names = BTreeSet::new();
            for name in refs.iter().filter(|n| allowed(n)) {
                let Ok(name) = package::project_entry_path(name) else {
                    continue;
                };
                if !names.insert(name.clone()) || validate_name(&name).is_err() {
                    continue;
                }
                let mut path = root.clone();
                for part in Path::new(&name).components() {
                    path.push(part);
                    if path.is_symlink() {
                        return Err(invalid());
                    }
                }
                if !path.is_file() {
                    continue;
                }
                if !path.canonicalize()?.starts_with(&root) {
                    return Err(invalid());
                }
                let mut source = fs::File::open(path)?;
                let size = source.metadata()?.len();
                if size > MAX_SIZE
                    || files.len() >= package::MAX_PROJECT_ENTRIES
                    || total + size > package::MAX_PROJECT_BYTES
                {
                    return Err(invalid());
                }
                total += size;
                let mut output = tempfile::NamedTempFile::new()?;
                let mut digest = Sha256::new();
                let mut buf = vec![0; 64 * 1024];
                let mut remaining = size;
                while remaining > 0 {
                    let n = buf.len().min(remaining as usize);
                    source.read_exact(&mut buf[..n])?;
                    digest.update(&buf[..n]);
                    output.write_all(&buf[..n])?;
                    remaining -= n as u64;
                }
                sources.push(std::sync::Arc::new(output.into_temp_path()));
                files.push(Asset {
                    name,
                    size,
                    hash: digest.finalize().into(),
                });
            }
        } else {
            options.music = None;
            options.illustration = None;
        }
        let manifest = Manifest {
            title,
            options,
            files,
        };
        manifest.total()?;
        Ok(Self { manifest, sources })
    }

    pub fn open(&self, index: usize) -> Result<fs::File, ChartError> {
        self.manifest.files.get(index).ok_or_else(invalid)?;
        Ok(fs::File::open(
            self.sources.get(index).ok_or_else(invalid)?.as_ref(),
        )?)
    }

    /// Retain the immutable bytes of earlier imports for peers joining later.
    pub fn merged(&self, delta: &Self) -> Result<Self, ChartError> {
        let mut next = self.clone();
        for (file, source) in delta.manifest.files.iter().zip(&delta.sources) {
            if let Some(i) = next.manifest.files.iter().position(|f| f.name == file.name) {
                next.manifest.files[i] = file.clone();
                next.sources[i] = source.clone();
            } else {
                next.manifest.files.push(file.clone());
                next.sources.push(source.clone());
            }
        }
        next.manifest.total()?;
        Ok(next)
    }

    /// A live connection already has its last inventory. Avoid re-reading
    /// the entire music and image cache for each new texture.
    pub fn changes_since(&self, previous: &Self) -> Self {
        let known: std::collections::BTreeMap<_, _> = previous
            .manifest
            .files
            .iter()
            .map(|file| (&file.name, file.hash))
            .collect();
        let mut files = Vec::new();
        let mut sources = Vec::new();
        for (file, source) in self.manifest.files.iter().zip(&self.sources) {
            if known.get(&file.name) != Some(&file.hash) {
                files.push(file.clone());
                sources.push(source.clone());
            }
        }
        Self {
            manifest: Manifest {
                title: String::new(),
                options: ProjectOptions::default(),
                files,
            },
            sources,
        }
    }

    /// Guest paths may only create imported media or replace an already shared resource.
    pub fn prepare_upload(
        &self,
        upload: &Manifest,
        cache: &Path,
        assets: &Path,
    ) -> Result<Upload, ChartError> {
        upload.total()?;
        if assets.is_symlink() || upload.files.is_empty() {
            return Err(invalid());
        }
        let mut delta = Self {
            manifest: upload.clone(),
            sources: Vec::new(),
        };
        let mut staged = Vec::new();
        for file in &upload.files {
            let target = file.target(assets)?;
            let existing = self.manifest.files.iter().find(|f| f.name == file.name);
            if resources::ResourceKind::from_name(&file.name).is_none() || file.size == 0 {
                return Err(invalid());
            }
            if existing.is_none()
                && !file
                    .name
                    .strip_prefix("phistudio-media/")
                    .is_some_and(|s| !s.contains('/'))
            {
                return Err(invalid());
            }
            let input = file.cache_path(cache)?;
            if !file.verified(&input)? {
                return Err(invalid());
            }
            let mut immutable = tempfile::NamedTempFile::new()?;
            std::io::copy(&mut fs::File::open(&input)?, &mut immutable)?;
            delta
                .sources
                .push(std::sync::Arc::new(immutable.into_temp_path()));
            if file.verified(&target)? {
                continue;
            }
            if target.exists()
                && !existing.is_some_and(|old| old.verified(&target).unwrap_or(false))
            {
                return Err(invalid());
            }
            let parent = target.parent().ok_or_else(invalid)?;
            fs::create_dir_all(parent)?;
            if !parent.canonicalize()?.starts_with(assets.canonicalize()?) {
                return Err(invalid());
            }
            let mut temp = tempfile::NamedTempFile::new_in(parent)?;
            std::io::copy(&mut fs::File::open(input)?, &mut temp)?;
            staged.push((temp, target, existing.is_some()));
        }
        let merged = self.merged(&delta)?;
        Ok(Upload { merged, staged })
    }
}
pub struct Upload {
    merged: Bundle,
    staged: Vec<(tempfile::NamedTempFile, PathBuf, bool)>,
}

impl Upload {
    pub fn publish(self) -> Result<Bundle, ChartError> {
        for (temp, target, replace) in self.staged {
            if replace {
                temp.persist(target)
            } else {
                temp.persist_noclobber(target)
            }
            .map_err(|e| e.error)?;
        }
        Ok(self.merged)
    }
}

impl Asset {
    pub fn cache_path(&self, root: &Path) -> Result<PathBuf, ChartError> {
        let dir = root.join("room-cache");
        fs::create_dir_all(&dir)?;
        if dir.is_symlink() || !dir.canonicalize()?.starts_with(root.canonicalize()?) {
            return Err(invalid());
        }
        let name = self
            .hash
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let path = dir.join(name);
        if path.is_symlink() {
            return Err(invalid());
        }
        Ok(path)
    }

    pub fn verified(&self, path: &Path) -> Result<bool, ChartError> {
        if !path.is_file() || path.metadata()?.len() != self.size {
            return Ok(false);
        }
        let mut hash = Sha256::new();
        std::io::copy(&mut fs::File::open(path)?.take(self.size + 1), &mut hash)?;
        Ok(<[u8; 32]>::from(hash.finalize()) == self.hash)
    }
}

pub struct Download {
    stage: tempfile::TempDir,
}

impl Download {
    pub fn prepare(
        root: &Path,
        doc: &ChartDocument,
        manifest: &Manifest,
    ) -> Result<Self, ChartError> {
        manifest.total()?;
        let projects = crate::library::projects_root(root)?;
        let stage = tempfile::Builder::new()
            .prefix("room-")
            .tempdir_in(projects)?;
        let assets = stage.path().join("assets");
        fs::create_dir(&assets)?;
        for file in &manifest.files {
            let target = assets.join(&file.name);
            fs::create_dir_all(target.parent().ok_or_else(invalid)?)?;
            let mut output = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&target)?;
            std::io::copy(
                &mut fs::File::open(file.cache_path(root)?)?.take(file.size),
                &mut output,
            )?;
            if !file.verified(&target)? {
                return Err(invalid());
            }
        }
        crate::save_chart(doc, &stage.path().join("chart.json"))?;
        package::generation_description(
            stage.path(),
            Path::new("chart.json"),
            Path::new("assets"),
            manifest.options.clone(),
        )?;
        Ok(Self { stage })
    }

    pub fn assets_path(&self) -> PathBuf {
        self.stage.path().join("assets")
    }

    pub fn publish(self) -> ProjectLocation {
        let dir = self.stage.keep();
        ProjectLocation {
            chart: dir.join("chart.json"),
            assets: Some(dir.join("assets")),
        }
    }
}

impl Asset {
    fn target(&self, assets: &Path) -> Result<PathBuf, ChartError> {
        let mut target = assets.to_owned();
        for component in Path::new(&self.name).components() {
            target.push(component);
            if target.is_symlink() {
                return Err(invalid());
            }
        }

        Ok(target)
    }
}

impl Manifest {
    pub fn matches_installed(&self, assets: &Path) -> Result<bool, ChartError> {
        self.total()?;
        if assets.is_symlink() {
            return Err(invalid());
        }
        for file in &self.files {
            if !file.verified(&file.target(assets)?)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Stage changed files next to their targets. Keep unrelated guest files.
    pub fn refresh(&self, root: &Path, assets: &Path) -> Result<(), ChartError> {
        self.total()?;
        let projects = crate::library::projects_root(root)?.canonicalize()?;
        if assets.is_symlink() || !assets.canonicalize()?.starts_with(projects) {
            return Err(invalid());
        }
        let mut staged = Vec::new();
        for file in &self.files {
            let target = file.target(assets)?;
            if file.verified(&target)? {
                continue;
            }
            let parent = target.parent().ok_or_else(invalid)?;
            fs::create_dir_all(parent)?;
            if !parent.canonicalize()?.starts_with(assets.canonicalize()?) {
                return Err(invalid());
            }
            let mut temp = tempfile::NamedTempFile::new_in(parent)?;
            std::io::copy(
                &mut fs::File::open(file.cache_path(root)?)?.take(file.size),
                &mut temp,
            )?;
            if !file.verified(temp.path())? {
                return Err(invalid());
            }
            staged.push((temp, target));
        }
        for (temp, target) in staged {
            temp.persist(target).map_err(|e| e.error)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_are_shared_without_exposing_other_files_or_overwriting_local_changes() {
        let root = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let doc = ChartDocument::empty("Room", 120.).unwrap();
        let file = root.path().join("unrelated.png");
        fs::write(&file, b"private").unwrap();
        let (name, _) = resources::add(root.path(), &file, "import.png").unwrap();
        let room = Bundle::capture(&doc, Default::default(), Some(root.path())).unwrap();
        assert_eq!(room.manifest.files.len(), 1);
        assert_eq!(room.manifest.files[0].name, name);
        let mut update = room.manifest.clone();
        let bytes = b"replacement";
        update.files[0].size = bytes.len() as u64;
        update.files[0].hash = Sha256::digest(bytes).into();
        fs::write(update.files[0].cache_path(cache.path()).unwrap(), bytes).unwrap();
        let prepare =
            |manifest: &Manifest| room.prepare_upload(manifest, cache.path(), root.path());
        update.files[0].name = "unrelated.png".into();
        assert!(prepare(&update).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"private");
        update.files[0].name = "phistudio-media/nested/file.png".into();
        assert!(prepare(&update).is_err());
        update.files[0].name = name.clone();
        let target = root.path().join(&name);
        fs::write(&target, b"local edit").unwrap();
        assert!(prepare(&update).is_err());
        fs::write(&target, b"private").unwrap();
        let prepared = prepare(&update).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"private");
        let next = prepared.publish().unwrap();
        assert_eq!(fs::read(&target).unwrap(), bytes);
        assert!(next.changes_since(&next).manifest.files.is_empty());
        assert_eq!(next.changes_since(&room).manifest.files.len(), 1);
    }

    #[test]
    fn rejects_escape_duplicates_and_corrupt_cache_before_publication() {
        let root = tempfile::tempdir().unwrap();
        let doc = ChartDocument::empty("Safe", 120.).unwrap();
        let mut manifest = Manifest {
            title: "Safe".into(),
            options: Default::default(),
            files: vec![Asset {
                name: "../cover.png".into(),
                size: 3,
                hash: Sha256::digest(b"abc").into(),
            }],
        };
        assert!(manifest.total().is_err());
        manifest.files[0].name = "cover.png".into();
        manifest.files.push(manifest.files[0].clone());
        assert!(manifest.total().is_err());
        manifest.files.pop();
        let path = manifest.files[0].cache_path(root.path()).unwrap();
        fs::write(&path, b"bad").unwrap();
        assert!(Download::prepare(root.path(), &doc, &manifest).is_err());
        assert_eq!(
            fs::read_dir(root.path().join("projects")).unwrap().count(),
            0
        );
        fs::write(&path, b"abc").unwrap();
        let transfer = Download::prepare(root.path(), &doc, &manifest).unwrap();
        drop(transfer);
        assert_eq!(
            fs::read_dir(root.path().join("projects")).unwrap().count(),
            0
        );
    }
}
