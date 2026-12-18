//! Linear history over immutable snapshots. Legacy references stay intact.
use super::*;
use crate::{library, package, versions::objects};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VersionDetails {
    pub name: String,
    pub description: String,
    pub pinned: bool,
    pub automatic: bool,
    pub(super) removed: bool,
}

impl VersionDetails {
    pub(super) fn valid(&self) -> bool {
        self.name.len() <= 512 && self.description.len() <= 4096
    }
}

impl HistoryEntry {
    pub fn backup(&self) -> bool {
        !self.details.pinned
            && self.details.name.is_empty()
            && (self.snapshot.kind == "backup"
                || self.snapshot.system_name.as_deref() == Some("Backup before restore"))
    }

    pub fn automatic(&self) -> bool {
        self.snapshot.kind == "automatic" && self.details.automatic && !self.details.pinned
    }
}

pub struct HistoryEntry {
    pub snapshot: Commit,
    pub details: VersionDetails,
    chart_hash: Option<String>,
}

impl Repository {
    pub(super) fn visible(&self, v: &Version) -> bool {
        if let Some(details) = self.state.history.get(&v.id) {
            return !details.removed;
        }
        match v.kind.as_str() {
            "automatic" | "checkpoint" | "merge-input" | "stash-result" => false,
            "stage" => v.id == self.state.index,
            "stash" => self.state.stash.iter().any(|s| s.snapshot == v.id),
            _ => true,
        }
    }

    pub fn history(&self) -> Result<Vec<HistoryEntry>, ChartError> {
        let mut entries = Vec::new();
        for entry in fs::read_dir(versions::folder(&self.root, &self.workspace)?)? {
            let id = entry?.file_name().to_string_lossy().into_owned();
            if !id.starts_with("version-") {
                continue;
            }
            let Ok(mut v) = versions::load(&self.root, &self.workspace, &id) else {
                continue;
            };
            if !self.visible(&v) {
                continue;
            }
            if v.kind == "stage" {
                v.system_name = Some("Staged changes".into());
            }
            if let Some(stash) = self.state.stash.iter().find(|s| s.snapshot == id) {
                v.name.clone_from(&stash.message);
            }
            let chart = v.chart.to_string_lossy().replace('\\', "/");
            entries.push(HistoryEntry {
                chart_hash: v.blobs.get(&chart).cloned(),
                details: self.state.history.get(&id).cloned().unwrap_or_default(),
                snapshot: v.into(),
            });
            if entries.len() > 8192 {
                return Err(invalid("Repository history exceeds 8192 entries"));
            }
        }
        entries.sort_by(|a, b| {
            b.details
                .pinned
                .cmp(&a.details.pinned)
                .then_with(|| b.snapshot.created_ms.cmp(&a.snapshot.created_ms))
                .then_with(|| a.snapshot.id.cmp(&b.snapshot.id))
        });
        Ok(entries)
    }

    pub(super) fn selected_version(&self, id: &str) -> Result<Version, ChartError> {
        let v = versions::load(&self.root, &self.workspace, id)?;
        if !self.visible(&v) {
            return Err(invalid("Version not found"));
        }
        Ok(v)
    }

    pub fn create_version(
        &mut self,
        working: &Working<'_>,
        name: &str,
        description: &str,
    ) -> Result<String, ChartError> {
        let details = details(name, description, false)?;
        let snapshot = tree::capture(&self.root, &self.workspace, working, "checkpoint")?;
        let mut after = self.state.clone();
        after.history_base = Some(snapshot.id.clone());
        after.history.insert(snapshot.id.clone(), details);
        self.save(after)?;
        Ok(snapshot.id)
    }

    pub fn edit_version(
        &mut self,
        id: &str,
        name: &str,
        description: &str,
        pinned: bool,
    ) -> Result<(), ChartError> {
        self.selected_version(id)?;
        let mut after = self.state.clone();
        after
            .history
            .insert(id.into(), details(name, description, pinned)?);
        self.save(after)
    }

    pub fn delete_version(&mut self, id: &str) -> Result<(), ChartError> {
        let v = self.selected_version(id)?;
        let mut after = self.state.clone();
        if after.history_base.as_deref() == Some(id) {
            after.history_base = None;
        }
        if matches!(v.kind.as_str(), "checkpoint" | "automatic") {
            // Release our reference. Objects shared with other versions must survive.
            after.history.remove(id);
            after.retained.retain(|other| other != id);
        } else {
            // Old commits may still be ancestors, branch tips or stash bases.
            after.history.insert(
                id.into(),
                VersionDetails {
                    removed: true,
                    ..Default::default()
                },
            );
        }
        self.save(after)
    }

    /// Match the full workspace, including unsaved edits, rather than its dirty flag.
    /// Prefer a durable match over a rotating one and the last selected version
    /// over other identical snapshots. Fingerprint current resources only once.
    pub fn matching_version(
        &self,
        working: &Working<'_>,
        history: &[HistoryEntry],
    ) -> Result<Option<String>, ChartError> {
        // A chart edit alone rules out unrelated snapshots without opening
        // their manifests again or hashing all the project's media files.
        let fingerprint = tree::chart_fingerprint(working)?;
        let mut candidates: Vec<_> = history
            .iter()
            .filter(|e| {
                e.chart_hash
                    .as_ref()
                    .is_none_or(|hash| hash == &fingerprint.1)
            })
            .collect();
        if candidates.is_empty() {
            return Ok(None);
        }
        let current = tree::working_with_chart(&self.workspace, working, fingerprint)?;
        candidates.sort_by_key(|e| {
            (
                e.automatic(),
                self.state.history_base.as_ref() != Some(&e.snapshot.id),
                std::cmp::Reverse(e.snapshot.created_ms),
            )
        });
        for entry in candidates {
            let v = self.selected_version(&entry.snapshot.id)?;
            if v.chart != current.chart
                || v.assets != current.assets
                || v.options != current.options
            {
                continue;
            }
            if v.version == 2 && v.folders != current.folders {
                continue;
            }
            let saved = tree::read(&self.root, &self.workspace, &v)?;
            if tree::same(&saved, &current)? {
                return Ok(Some(v.id));
            }
        }
        Ok(None)
    }

    /// The label argument is retained for callers of the old API. Restoring
    /// selects the existing snapshot and never creates a second copy of it.
    pub fn restore_version(
        &mut self,
        id: &str,
        working: &Working<'_>,
        _name: &str,
    ) -> Result<(WorkingCopy, String), ChartError> {
        let copy = self
            .restore_checked(id, working, true)?
            .ok_or_else(|| invalid("Version not found"))?;
        Ok((copy, id.into()))
    }

    /// Return None if the user must first confirm a newly required backup.
    pub fn restore_checked(
        &mut self,
        id: &str,
        working: &Working<'_>,
        allow_backup: bool,
    ) -> Result<Option<WorkingCopy>, ChartError> {
        let source = self.selected_version(id)?;
        let history = self.history()?;
        let matched = self.matching_version(working, &history)?;
        let mut after = self.state.clone();
        if let Some(current) = matched {
            let existing = self.selected_version(&current)?;
            // A manifest alone is not evidence that the files remain recoverable.
            // Verify stored objects before allowing an unsaved draft to be replaced.
            if existing.version == 2 {
                for hash in existing.blobs.values().collect::<BTreeSet<_>>() {
                    let path = objects::object_path(&self.root, &self.workspace, hash)?;
                    let (_, actual) = objects::fingerprint(&mut fs::File::open(path)?)?;
                    if &actual != hash {
                        return Err(invalid("Version object checksum mismatch"));
                    }
                }
            }
            if let Some(details) = after.history.get_mut(&current) {
                details.automatic = false;
            }
        } else {
            if !allow_backup {
                return Ok(None);
            }
            let mut backup = tree::capture(&self.root, &self.workspace, working, "checkpoint")?;
            backup.system_name = Some("Backup before restore".into());
            objects::write_version(&self.root, &self.workspace, &backup)?;
            after.history.insert(backup.id, VersionDetails::default());
        }
        let copy = worktree::create(&self.root, &self.workspace, &source, working)?;
        // The restored source is now an explicit base for future edits.
        if let Some(details) = after.history.get_mut(id) {
            details.automatic = false;
        }
        after.history_base = Some(id.into());
        if self.state != after {
            self.save(after)?;
        }
        Ok(Some(copy))
    }

    pub fn copy_version_to_project(&self, id: &str, name: &str) -> Result<(), ChartError> {
        let v = self.selected_version(id)?;
        let stage = tempfile::Builder::new()
            .prefix("project-")
            .tempdir_in(library::projects_root(&self.root)?)?;
        versions::expand(&self.root, &self.workspace, &v, stage.path())?;
        package::generation_description(stage.path(), &v.chart, &v.assets, v.options)?;
        crate::load_chart(&stage.path().join(v.chart))?;
        library::rename_project(&self.root, stage.path(), name)?;
        let _ = stage.keep();
        Ok(())
    }
}

fn details(name: &str, description: &str, pinned: bool) -> Result<VersionDetails, ChartError> {
    let value = VersionDetails {
        name: name.trim().into(),
        description: description.trim().into(),
        pinned,
        automatic: false,
        removed: false,
    };
    if value.name.is_empty() || !value.valid() {
        return Err(invalid(
            "Use a name of 1–512 bytes and a description up to 4096 bytes",
        ));
    }
    Ok(value)
}
