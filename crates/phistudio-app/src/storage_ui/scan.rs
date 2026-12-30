use crate::files::cleanup::RUNTIME_OWNER;
use anyhow::{Result, ensure};
use phistudio_core::storage_cleanup::{Policy, generated, unused_drafts};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum Kind {
    Projects,
    History,
    Cache,
    Temporary,
    Drafts,
    Plugins,
    Models,
    Sounds,
    Other,
}
use Kind::*;
impl Kind {
    pub const ACTIONS: [Self; 6] = [Cache, Temporary, Drafts, Plugins, Models, Sounds];
    pub fn label(self) -> &'static str {
        match self {
            Projects => "Projects",
            History => "Version history",
            Cache => "Cache",
            Temporary => "Temporary files",
            Drafts => "Unused working copies",
            Plugins => "Removed plugins",
            Models => "Separation models",
            Sounds => "Editor sounds",
            Other => "Other workspace data",
        }
    }
    pub fn action(self) -> &'static str {
        match self {
            Cache => "Clear cache",
            Temporary => "Delete temporary files",
            Drafts => "Clean working copies",
            Plugins => "Purge removed plugins",
            Models => "Delete downloaded models",
            Sounds => "Unused editor sounds",
            _ => unreachable!(),
        }
    }
}

#[derive(Default)]
pub(super) struct Context {
    pub protected: Vec<PathBuf>,
    pub audio: Option<PathBuf>,
    pub policy: Policy,
}
#[derive(Default, Debug, PartialEq, Eq)]
pub(super) struct Selection {
    files: BTreeMap<PathBuf, Stamp>,
    audio: u64,
}
impl Selection {
    pub fn bytes(&self) -> u64 {
        self.files.values().map(|s| s.bytes).sum::<u64>() + self.audio
    }
    pub fn empty(&self) -> bool {
        self.files.is_empty() && self.audio == 0
    }
}
#[derive(Default)]
pub(super) struct Report {
    pub sizes: BTreeMap<Kind, u64>,
    pub choices: BTreeMap<Kind, Selection>,
    pub skipped: usize,
}
#[derive(Debug, PartialEq, Eq)]
struct Stamp {
    bytes: u64,
    modified: SystemTime,
    directory: bool,
    entries: u64,
}

fn entries(dir: &Path) -> io::Result<Vec<fs::DirEntry>> {
    match dir.symlink_metadata() {
        Ok(meta) if meta.is_dir() => fs::read_dir(dir)?.collect(),
        Ok(_) => Ok(vec![]),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e),
    }
}
fn measure(path: &Path, depth: u32, strict: bool) -> io::Result<Stamp> {
    let meta = path.symlink_metadata()?;
    if depth > 80 || !(meta.is_dir() || meta.is_file()) {
        return Err(io::Error::other("Unsupported storage entry"));
    }
    let mut stamp = Stamp {
        bytes: if meta.is_file() { meta.len() } else { 0 },
        modified: meta.modified()?,
        directory: meta.is_dir(),
        entries: 1,
    };
    if meta.is_dir() {
        for e in fs::read_dir(path)? {
            let item = e?;
            if !strict && item.file_type()?.is_symlink() {
                continue;
            }
            let child = measure(&item.path(), depth + 1, strict)?;
            stamp.bytes = stamp.bytes.saturating_add(child.bytes);
            stamp.modified = stamp.modified.max(child.modified);
            stamp.entries += child.entries;
        }
    }
    Ok(stamp)
}
fn regular(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| m.is_file())
}
fn directory(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| m.is_dir())
}

impl Report {
    fn offer(&mut self, ctx: &Context, kind: Kind, path: PathBuf) {
        if ctx.protected.iter().any(|p| p.starts_with(&path)) {
            return;
        }
        let Ok(stamp) = measure(&path, 0, true) else {
            self.skipped += 1;
            return;
        };
        self.choices
            .entry(kind)
            .or_default()
            .files
            .insert(path, stamp);
    }

    fn room(&mut self, root: &Path, ctx: &Context, automatic: bool) -> Result<()> {
        let mut files = vec![];
        for entry in entries(&root.join("room-cache"))? {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if !entry.file_type()?.is_file()
                || name.len() != 64
                || !name
                    .bytes()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
            {
                continue;
            }
            let path = entry.path();
            if ctx.protected.contains(&path) {
                continue;
            }
            let stamp = measure(&path, 0, true)?;
            files.push((stamp.modified, path, stamp));
        }
        files.sort_by_key(|e| std::cmp::Reverse(e.0));
        let policy = ctx.policy;
        let mut retained = 0;
        for (time, path, stamp) in files {
            let age = time.elapsed().unwrap_or_default();
            if automatic && stamp.bytes <= u64::from(policy.cache_mib) * 1024 * 1024 - retained {
                let full = Duration::from_secs(u64::from(policy.cache_days) * 86400);
                let partial = Duration::from_secs(u64::from(policy.partial_hours) * 3600);
                // Only hash files whose age lies between the two retention limits.
                if age < full.min(partial)
                    || (age < full.max(partial) && complete(&path)? == (age < full))
                {
                    retained += stamp.bytes;
                    continue;
                }
            }
            self.choices
                .entry(Cache)
                .or_default()
                .files
                .insert(path, stamp);
        }
        Ok(())
    }

    fn projects(&mut self, root: &Path, ctx: &Context) -> Result<()> {
        for entry in entries(&root.join("projects"))? {
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let path = entry.path();
            if generated(&entry.file_name().to_string_lossy(), ".importing-")
                && directory(&path.join("source"))
            {
                self.offer(ctx, Temporary, path);
            } else if directory(&path.join(".phistudio-vcs-drafts")) {
                match unused_drafts(root, &path, &ctx.protected) {
                    Ok(paths) => {
                        for draft in paths {
                            self.offer(ctx, Drafts, draft);
                        }
                    }
                    Err(e) => {
                        eprintln!("Skipped draft cleanup: {e}");
                        self.skipped += 1;
                    }
                }
            }
        }
        for entry in entries(&root.join(".runtime"))? {
            let path = entry.path();
            let marker = path.join(".owner");
            if entry.file_type()?.is_dir()
                && generated(&entry.file_name().to_string_lossy(), "session-")
                && path != tempfile::env::temp_dir()
                && marker
                    .symlink_metadata()
                    .is_ok_and(|m| m.is_file() && m.len() == RUNTIME_OWNER.len() as u64)
                && fs::read(marker)? == RUNTIME_OWNER
            {
                self.offer(ctx, Temporary, path);
            }
        }
        for entry in entries(&root.join("staging"))? {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if entry.file_type()?.is_dir()
                && ["project-", "generation-", "vcs-merge-"]
                    .iter()
                    .any(|prefix| generated(&name, prefix))
            {
                self.offer(ctx, Temporary, entry.path());
            }
        }
        // An interrupted download cannot be resumed. Completed checkpoints use
        // their published names and are only eligible for explicit removal.
        if directory(&root.join("audio-stems-v1")) {
            for entry in entries(&root.join("audio-stems-v1/open-unmix"))? {
                if entry.file_type()?.is_file()
                    && generated(&entry.file_name().to_string_lossy(), ".phistudio-download-")
                {
                    self.offer(ctx, Temporary, entry.path());
                }
            }
        }
        for entry in entries(&root.join("resource-undo"))? {
            let path = entry.path();
            if generated(&entry.file_name().to_string_lossy(), "undo-")
                && (regular(&path)
                    || (directory(&path)
                        && entries(&path)?.iter().all(|e| {
                            regular(&e.path())
                                && e.file_name().to_string_lossy().parse::<usize>().is_ok()
                        })))
            {
                self.offer(ctx, Temporary, path);
            }
        }
        Ok(())
    }

    fn retired(&mut self, root: &Path, ctx: &Context, automatic: bool) -> Result<()> {
        if !directory(&root.join("plugins")) {
            return Ok(());
        }
        for entry in entries(&root.join("plugins/.removed"))? {
            let path = entry.path();
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let items = entries(&path)?;
            let [package] = items.as_slice() else {
                continue;
            };
            let id = package.file_name();
            let Some(id) = id.to_str() else { continue };
            if !generated(&entry.file_name().to_string_lossy(), id)
                || !package.file_type()?.is_dir()
                || !phistudio_plugins::Package::open(&package.path())
                    .is_ok_and(|p| p.manifest.id == id)
            {
                continue;
            }
            if automatic
                && entry.metadata()?.modified()?.elapsed().unwrap_or_default()
                    < Duration::from_secs(u64::from(ctx.policy.plugin_days) * 86400)
            {
                continue;
            }
            self.offer(ctx, Plugins, path);
        }
        Ok(())
    }

    fn sounds(&mut self, root: &Path, ctx: &Context) -> Result<()> {
        use phistudio_core::resources::ResourceKind;
        let saved = phistudio_core::load_editor_preferences(root)?;
        let mut used = BTreeSet::new();
        for path in saved
            .options
            .editor_sounds
            .packs
            .iter()
            .flat_map(|p| p.events.values())
            .flat_map(|r| r.paths())
            .map(PathBuf::from)
            .chain(ctx.protected.iter().cloned())
        {
            used.insert(path.canonicalize().unwrap_or(path));
        }
        for entry in entries(&root.join("editor-sounds"))? {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let path = entry.path();
            if used.iter().any(|p| p.starts_with(&path)) {
                continue;
            }
            let pack = entry.file_type()?.is_dir()
                && generated(name, "pack-")
                && entries(&path)?.iter().all(|e| {
                    regular(&e.path())
                        && e.file_name()
                            .to_string_lossy()
                            .strip_suffix(".audio")
                            .is_some_and(|s| s.parse::<usize>().is_ok())
                });
            if pack
                || (entry.file_type()?.is_file()
                    && name.rsplit_once('-').is_some_and(|(original, id)| {
                        generated(id, "")
                            && ResourceKind::from_name(original) == Some(ResourceKind::Audio)
                    }))
            {
                self.offer(ctx, Sounds, path);
            }
        }
        Ok(())
    }

    fn manual(&mut self, root: &Path, ctx: &Context) -> Result<()> {
        use phistudio_audio::stems::Profile;
        for file in ["release-notes.json", "community-catalog.json"] {
            let path = root.join(file);
            if regular(&path) {
                self.offer(ctx, Cache, path);
            }
        }
        if let Some(audio) = &ctx.audio
            && directory(audio)
        {
            self.choices.entry(Cache).or_default().audio = measure(audio, 0, true)?.bytes;
        }
        if directory(&root.join("audio-stems-v1"))
            && directory(&root.join("audio-stems-v1/open-unmix"))
        {
            for spec in Profile::Vocals
                .checkpoints()
                .iter()
                .chain(Profile::FourStems.checkpoints())
            {
                let path = root.join("audio-stems-v1/open-unmix").join(spec.file);
                if regular(&path) {
                    self.offer(ctx, Models, path);
                }
            }
        }
        if let Err(error) = self.sounds(root, ctx) {
            self.choices.remove(&Sounds);
            self.skipped += 1;
            eprintln!("Skipped sound cleanup: {error}");
        }
        Ok(())
    }

    fn usage(&mut self, root: &Path) -> Result<()> {
        for entry in entries(root)? {
            if entry.file_type()?.is_symlink() {
                continue;
            }
            let kind = match entry.file_name().to_str().unwrap_or("") {
                "projects" => Projects,
                "versions" => History,
                "room-cache" | "release-notes.json" | "community-catalog.json" => Cache,
                "resource-undo"
                | "staging"
                | "export-cache"
                | "audio-analysis-cache"
                | "phistudio-room-sessions"
                | ".tmp"
                | ".runtime" => Temporary,
                "editor-sounds" => Sounds,
                _ => Other,
            };
            match measure(&entry.path(), 0, false) {
                Ok(s) => *self.sizes.entry(kind).or_default() += s.bytes,
                Err(_) => self.skipped += 1,
            }
        }
        for (&kind, selection) in &self.choices {
            for (path, stamp) in &selection.files {
                let from = if path.starts_with(root.join("projects")) {
                    Projects
                } else if matches!(kind, Plugins | Models)
                    || path.starts_with(root.join("audio-stems-v1"))
                {
                    Other
                } else {
                    continue;
                };
                let old = self.sizes.entry(from).or_default();
                *old = old.saturating_sub(stamp.bytes);
                *self.sizes.entry(kind).or_default() += stamp.bytes;
            }
            if selection.audio > 0 {
                if tempfile::env::temp_dir().starts_with(root) {
                    let old = self.sizes.entry(Temporary).or_default();
                    *old = old.saturating_sub(selection.audio);
                }
                *self.sizes.entry(Cache).or_default() += selection.audio;
            }
        }
        Ok(())
    }
}

fn complete(path: &Path) -> Result<bool> {
    use ring::digest::{Context, SHA256};
    use std::io::Read;
    let mut file = fs::File::open(path)?;
    if file.metadata()?.len() > 128 * 1024 * 1024 {
        return Ok(false);
    }
    let mut hash = Context::new(&SHA256);
    let mut bytes = [0; 65536];
    loop {
        let n = file.read(&mut bytes)?;
        if n == 0 {
            break;
        }
        hash.update(&bytes[..n]);
    }
    let name: String = hash
        .finish()
        .as_ref()
        .iter()
        .map(|n| format!("{n:02x}"))
        .collect();
    Ok(path.file_name() == Some(name.as_ref()))
}

pub(super) fn scan(root: &Path, ctx: &Context, automatic: bool) -> Result<Report> {
    let mut report = Report::default();
    report.room(root, ctx, automatic)?;
    report.projects(root, ctx)?;
    report.retired(root, ctx, automatic)?;
    if !automatic {
        report.manual(root, ctx)?;
        report.usage(root)?;
    }
    Ok(report)
}

pub(super) fn apply(
    root: &Path,
    ctx: &Context,
    approval: Option<(Kind, Selection)>,
) -> Result<u64> {
    let mut report = Report::default();
    match approval.as_ref().map(|(kind, _)| *kind) {
        None => {
            // A corrupt preferences file must not enable cleanup via fallback defaults.
            if !ctx.policy.automatic
                || !phistudio_core::load_editor_preferences(root)?
                    .options
                    .storage_cleanup
                    .automatic
            {
                return Ok(0);
            }
            report = scan(root, ctx, true)?;
        }
        Some(Cache) => {
            report.room(root, ctx, false)?;
            report.manual(root, ctx)?;
        }
        Some(Models | Sounds) => report.manual(root, ctx)?,
        Some(Temporary | Drafts) => report.projects(root, ctx)?,
        Some(Plugins) => report.retired(root, ctx, false)?,
        _ => anyhow::bail!("Invalid cleanup selection"),
    }
    if let Some((kind, selection)) = approval {
        ensure!(
            report.choices.get(&kind) == Some(&selection),
            "Storage changed. Scan again."
        );
        report.choices.retain(|k, _| *k == kind);
    }
    let mut bytes = 0;
    for choice in report.choices.into_values() {
        for (path, stamp) in choice.files {
            ensure!(
                path.canonicalize()? == path
                    && path.starts_with(root)
                    && measure(&path, 0, true)? == stamp,
                "Storage changed. Scan again."
            );
            if stamp.directory {
                fs::remove_dir_all(path)?;
            } else {
                fs::remove_file(path)?;
            }
            bytes += stamp.bytes;
        }
        bytes += choice.audio;
    }
    Ok(bytes)
}
