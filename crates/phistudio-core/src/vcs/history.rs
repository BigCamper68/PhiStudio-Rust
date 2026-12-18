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
    pub fn automatic(&self) -> bool {
        self.snapshot.kind == "automatic" && self.details.automatic && !self.details.pinned
    }
}

pub struct HistoryEntry {
    pub snapshot: Commit,
    pub details: VersionDetails,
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
            entries.push(HistoryEntry {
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

    pub fn restore_version(
        &mut self,
        id: &str,
        working: &Working<'_>,
        name: &str,
    ) -> Result<(WorkingCopy, String), ChartError> {
        let source = self.selected_version(id)?;
        let restored = details(name, "", false)?;
        let mut backup = tree::capture(&self.root, &self.workspace, working, "checkpoint")?;
        backup.system_name = Some("Backup before restore".into());
        objects::write_version(&self.root, &self.workspace, &backup)?;
        let copy = worktree::create(&self.root, &self.workspace, &source, working)?;
        let mut next = objects::copy_version(&self.root, &self.workspace, &source)?;
        next.parents.clear();
        next.kind = "checkpoint".into();
        next.system_name = None;
        next.created_ms = next.created_ms.max(backup.created_ms.saturating_add(1));
        objects::write_version(&self.root, &self.workspace, &next)?;
        // Publish the backup and restored version together before returning any work.
        let mut after = self.state.clone();
        after.history.insert(backup.id, VersionDetails::default());
        after.history.insert(next.id.clone(), restored);
        self.save(after)?;
        Ok((copy, next.id))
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
