//! Worker-side statistics, automatic snapshots and storage accounting.
use super::*;
use crate::{package, versions::objects};

#[derive(Debug, PartialEq)]
pub struct VersionStats {
    pub notes: usize,
    pub kinds: [usize; 4],
    pub events: usize,
    pub story: usize,
    pub lines: usize,
    pub resources: usize,
    pub bpm: (f64, f64),
    pub tempo_points: usize,
}

impl VersionStats {
    fn new(doc: &ChartDocument, resources: usize) -> Self {
        let (notes, events, story) = versions::stats(doc);
        let mut kinds = [0; 4];
        for line in 0..doc.line_count() {
            for (_, note) in doc.iter_notes(line) {
                kinds[note.kind as usize - 1] += 1;
            }
        }
        let changes = doc.bpm_changes();
        let bpm = changes.iter().fold(
            (f64::INFINITY, f64::NEG_INFINITY),
            |(low, high), (_, change)| (low.min(change.bpm), high.max(change.bpm)),
        );
        Self {
            notes,
            kinds,
            events,
            story,
            lines: doc.line_count(),
            resources,
            bpm,
            tempo_points: changes.len(),
        }
    }
}

#[derive(Default, Debug)]
pub struct HistoryStorage {
    pub bytes: u64,
    pub reclaimable: u64,
    pub automatic: usize,
}

#[derive(Default)]
struct Plan {
    usage: HistoryStorage,
    snapshots: Vec<PathBuf>,
    objects: Vec<PathBuf>,
}

impl Repository {
    pub fn version_stats(&self, id: &str) -> Result<VersionStats, ChartError> {
        let v = self.selected_version(id)?;
        let chart = v.chart.to_string_lossy().replace('\\', "/");
        let bytes = objects::read_file(&self.root, &self.workspace, &v, &chart)?;
        let doc = ChartDocument::parse(
            std::str::from_utf8(&bytes).map_err(|_| invalid("Invalid version chart text"))?,
        )?;
        let resources = v
            .files
            .keys()
            .filter(|n| **n != chart && n.as_str() != ".phistudio-workspace.json")
            .count();
        Ok(VersionStats::new(&doc, resources))
    }

    pub fn working_stats(&self, w: &Working<'_>) -> Result<VersionStats, ChartError> {
        let base = tree::base(&self.workspace, w)?;
        let chart = w.location.chart.canonicalize()?;
        let resources = package::inventory(&base)?
            .into_iter()
            .filter(|p| base.join(p) != chart && p != Path::new(".phistudio-workspace.json"))
            .count();
        Ok(VersionStats::new(w.document, resources))
    }

    /// The initial snapshot should represent the saved chart even when the
    /// first ever visit to history is initiated by the background timer.
    pub fn scheduled_version(
        root: &Path,
        workspace: &Path,
        w: &Working<'_>,
        limit: usize,
    ) -> Result<(), ChartError> {
        if versions::folder(root, workspace)?
            .join("repository.json")
            .try_exists()?
        {
            return Self::open(root, workspace, w)?.save_automatic(w, limit);
        }
        let saved = crate::load_chart(&w.location.chart)?;
        let options = crate::load_project_options_with_assets(
            &w.location.chart,
            w.location.assets.as_deref(),
        )?;
        let mut repo = Self::open(
            root,
            workspace,
            &Working {
                document: &saved,
                location: w.location,
                options: &options,
            },
        )?;
        repo.save_automatic(w, limit)
    }

    fn save_automatic(&mut self, w: &Working<'_>, limit: usize) -> Result<(), ChartError> {
        self.idle()?;
        let history = self.history()?;
        let latest = history.iter().max_by_key(|v| v.snapshot.created_ms);
        let changed = if let Some(latest) = latest {
            let version = self.selected_version(&latest.snapshot.id)?;
            !tree::same(
                &tree::read(&self.root, &self.workspace, &version)?,
                &tree::working(&self.workspace, w)?,
            )?
        } else {
            true
        };
        let mut after = self.state.clone();
        if changed {
            let mut v = tree::capture(&self.root, &self.workspace, w, "automatic")?;
            v.system_name = Some("Automatic version".into());
            objects::write_version(&self.root, &self.workspace, &v)?;
            after.history.insert(
                v.id,
                VersionDetails {
                    automatic: true,
                    ..Default::default()
                },
            );
        }
        let keep = limit.clamp(1, 100) - usize::from(changed);
        let mut expired = BTreeSet::new();
        for entry in history.iter().filter(|e| e.automatic()).skip(keep) {
            expired.insert(entry.snapshot.id.clone());
            after.history.remove(&entry.snapshot.id);
        }
        if changed || !expired.is_empty() {
            self.save(after)?;
        }
        if !expired.is_empty() {
            self.plan(Some(&expired))?.apply()?;
        }
        Ok(())
    }

    pub fn history_storage(&self) -> Result<HistoryStorage, ChartError> {
        Ok(self.plan(None)?.usage)
    }

    pub fn collect_unused(&mut self) -> Result<CollectionSummary, ChartError> {
        self.idle()?;
        let plan = self.plan(None)?;
        let mut after = self.state.clone();
        Self::log(
            &mut after,
            "Collect unused objects",
            self.state.head_id().map(str::to_owned),
            self.state.head_id().map(str::to_owned),
        );
        self.save(after)?;
        plan.apply()
    }

    // Share one validation pass between the estimate and deletion. Automatic
    // expiration may only reclaim data belonging to the expired snapshots.
    fn plan(&self, only: Option<&BTreeSet<String>>) -> Result<Plan, ChartError> {
        let keep = self.reachable()?;
        let mut hashes = BTreeSet::new();
        let mut candidates = BTreeSet::new();
        let mut plan = Plan::default();
        for entry in fs::read_dir(versions::folder(&self.root, &self.workspace)?)? {
            let entry = entry?;
            let id = entry.file_name().to_string_lossy().into_owned();
            if !id.starts_with("version-") {
                if entry.file_type()?.is_file() {
                    plan.usage.bytes += entry.metadata()?.len();
                }
                continue;
            }
            // Never remove blobs if even one snapshot cannot be read.
            let remove = !keep.contains_key(&id) && only.is_none_or(|ids| ids.contains(&id));
            let extra;
            let v = if let Some(v) = keep.get(&id) {
                v
            } else {
                extra = versions::load(&self.root, &self.workspace, &id)?;
                &extra
            };
            let mut bytes = 0;
            for file in fs::read_dir(entry.path())? {
                let file = file?;
                if !file.file_type()?.is_file() {
                    return Err(invalid("Invalid version directory"));
                }
                bytes += file.metadata()?.len();
            }
            plan.usage.bytes += bytes;
            if remove {
                plan.usage.reclaimable += bytes;
                plan.snapshots.push(entry.path());
                candidates.extend(v.blobs.values().cloned());
            } else {
                hashes.extend(v.blobs.values().cloned());
                if v.kind == "automatic"
                    && self
                        .state
                        .history
                        .get(&id)
                        .is_some_and(|d| d.automatic && !d.pinned)
                {
                    plan.usage.automatic += 1;
                }
            }
        }
        for file in fs::read_dir(objects::objects(&self.root, &self.workspace)?)? {
            let file = file?;
            let name = file.file_name().to_string_lossy().into_owned();
            if !objects::valid_hash(&name) {
                continue;
            }
            if !file.file_type()?.is_file() {
                return Err(invalid("Invalid version object"));
            }
            let bytes = file.metadata()?.len();
            plan.usage.bytes += bytes;
            if !hashes.contains(&name) && (only.is_none() || candidates.contains(&name)) {
                plan.usage.reclaimable += bytes;
                plan.objects.push(file.path());
            }
        }
        Ok(plan)
    }
}

impl Plan {
    fn apply(self) -> Result<CollectionSummary, ChartError> {
        let result = CollectionSummary {
            bytes: self.usage.reclaimable,
            snapshots: self.snapshots.len(),
            objects: self.objects.len(),
        };
        for path in self.snapshots {
            fs::remove_dir_all(path)?;
        }
        for path in self.objects {
            fs::remove_file(path)?;
        }
        Ok(result)
    }
}
