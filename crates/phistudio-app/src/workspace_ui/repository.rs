use super::*;
use phistudio_core::vcs::{HistoryEntry, Repository, Working};

#[derive(Default, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Page {
    #[default]
    Browse,
    Create,
    Edit,
    Restore,
    Copy,
    Delete,
    Archive,
    Compare,
    Choose,
    Clean,
}

pub(super) fn local_time(ms: u64) -> Option<chrono::DateTime<chrono::Local>> {
    let utc = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(i64::try_from(ms).ok()?)?;
    Some(utc.with_timezone(&chrono::Local))
}

pub(super) const ROW: f32 = 52.;
pub(super) const HEADER: f32 = 24.;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Group {
    #[default]
    Manual,
    Automatic,
    Backups,
}
impl Group {
    fn of(entry: &HistoryEntry) -> Self {
        if entry.automatic() {
            Self::Automatic
        } else if entry.backup() {
            Self::Backups
        } else {
            Self::Manual
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Manual => "Version history",
            Self::Automatic => "Automatic versions",
            Self::Backups => "Backups",
        }
    }
}

#[derive(Default)]
pub(crate) struct State {
    pub revision: Option<u64>,
    pub other: Vec<HistoryEntry>,
    pub(super) group: Group,
    pub counts: [usize; 3],
    pub current: Option<String>,
    pub base: Option<String>,
    pub comparison: Option<Comparison>,
    pub storage: Option<core::vcs::HistoryStorage>,
    pub entries: Vec<HistoryEntry>,
    pub offsets: Vec<f32>,
    pub selected: usize,
    pub page: Page,
    pub compact_detail: bool,
    pub active_project: bool,
    pub name: String,
    pub description: String,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub import_path: String,
    pub notice: String,
    pub import_requested: bool,
    pub reveal: bool,
}

pub(crate) struct Comparison {
    pub from: String,
    pub to: Option<String>,
    pub stats: [core::vcs::VersionStats; 2],
}

impl State {
    pub fn back(&mut self) -> bool {
        if self.page != Page::Browse {
            self.page = match self.page {
                Page::Choose => Page::Compare,
                Page::Clean => Page::Archive,
                _ => Page::Browse,
            };
            true
        } else {
            std::mem::take(&mut self.compact_detail)
        }
    }
}

pub(crate) enum Action {
    Refresh,
    Compare(String, Option<String>),
    Storage,
    Clean,
    Create(String, String),
    Edit(String, String, String, bool),
    Delete(String),
    Copy(String, String),
    Restore { id: String, confirmed: bool },
    Export,
    Import(PathBuf, bool),
}

pub(crate) struct History {
    pub revision: u64,
    pub entries: Vec<HistoryEntry>,
    pub selected: Option<String>,
    pub current: Option<String>,
    pub base: Option<String>,
}

impl WorkspaceContext {
    pub(super) fn repository_job(
        &self,
        workspace: PathBuf,
        revision: Option<u64>,
        action: Action,
    ) -> Result<WorkspaceResult, ChartError> {
        let (doc, location, options, _) = self.snapshot(&workspace)?;
        let working = Working {
            document: &doc,
            location: &location,
            options: &options,
        };
        let mut repo = Repository::open(&self.root, &workspace, &working)?;
        if revision.is_some_and(|r| r != repo.state.revision) && !matches!(action, Action::Refresh)
        {
            return Err(invalid("Repository changed; refresh before retrying"));
        }
        let selecting = matches!(action, Action::Create(..) | Action::Restore { .. });
        let mut copy = None;
        let mut notice = String::new();
        let selected = match action {
            Action::Refresh => None,
            Action::Compare(from, to) => {
                let a = repo.version_stats(&from)?;
                let b = match &to {
                    Some(id) => repo.version_stats(id)?,
                    None => repo.working_stats(&working)?,
                };
                return Ok(WorkspaceResult::Comparison(
                    workspace,
                    Box::new(Comparison {
                        from,
                        to,
                        stats: [a, b],
                    }),
                ));
            }
            Action::Storage | Action::Clean => {
                if matches!(action, Action::Clean) {
                    repo.collect_unused()?;
                }
                return Ok(WorkspaceResult::HistoryStorage(
                    workspace,
                    repo.state.revision,
                    repo.history_storage()?,
                ));
            }
            Action::Create(name, description) => {
                notice = "Version created".into();
                Some(repo.create_version(&working, &name, &description)?)
            }
            Action::Edit(id, name, description, pinned) => {
                repo.edit_version(&id, &name, &description, pinned)?;
                Some(id)
            }
            Action::Delete(id) => {
                repo.delete_version(&id)?;
                None
            }
            Action::Copy(id, name) => {
                repo.copy_version_to_project(&id, &name)?;
                return Ok(WorkspaceResult::Library(core::list_projects(&self.root)?));
            }
            Action::Restore { id, confirmed } => {
                let Some(draft) = repo.restore_checked(&id, &working, confirmed)? else {
                    return Ok(WorkspaceResult::ConfirmRestore(workspace, id));
                };
                copy = Some(Box::new(draft));
                Some(id)
            }
            Action::Export => {
                return Ok(WorkspaceResult::RepositoryExport(core::vcs::export_bundle(
                    &repo,
                )?));
            }
            Action::Import(path, remove) => {
                let result = core::vcs::import_bundle(&mut repo, &path);
                if remove {
                    let _ = std::fs::remove_file(path);
                }
                result?;
                notice = "History imported".into();
                None
            }
        };
        let entries = repo.history()?;
        let current = if selecting {
            selected.clone()
        } else {
            repo.matching_version(&working, &entries)?
        };
        let status = History {
            revision: repo.state.revision,
            entries,
            selected,
            current,
            base: repo.state.history_base.clone(),
        };
        if let Some(copy) = copy {
            Ok(WorkspaceResult::RepositoryWorking {
                workspace,
                copy,
                status,
            })
        } else {
            Ok(WorkspaceResult::Repository {
                workspace,
                status,
                notice,
            })
        }
    }
}

impl Workbench {
    pub(crate) fn repository_request(&mut self, workspace: PathBuf, action: Action) {
        self.workspace_request(WorkspaceJob::Repository {
            workspace,
            revision: self.workspace.repository.revision,
            action,
        });
    }
    pub(super) fn accept_repository(&mut self, status: History) {
        let state = &mut self.workspace.repository;
        state.revision = Some(status.revision);
        state.page = Page::Browse;
        state.current = status.current;
        state.base = status.base;
        state.counts = [0; 3];
        for e in &status.entries {
            state.counts[Group::of(e) as usize] += 1;
        }
        let preferred = status
            .selected
            .as_ref()
            .or(state.current.as_ref())
            .or(state.base.as_ref());
        let target = preferred.and_then(|id| status.entries.iter().find(|e| &e.snapshot.id == id));
        let group = if target.is_some() {
            target.map(Group::of).unwrap_or_default()
        } else if state.counts[state.group as usize] > 0 {
            state.group
        } else {
            status.entries.first().map(Group::of).unwrap_or_default()
        };
        state.entries = status.entries;
        state.other.clear();
        state.switch_group(group);
        state.compact_detail = status.selected.is_some();
        state.comparison = None;
        state.storage = None;
        if let Some(id) = status.selected
            && let Some(i) = state.entries.iter().position(|v| v.snapshot.id == id)
        {
            state.selected = i;
        }
    }
}

impl State {
    pub(super) fn switch_group(&mut self, group: Group) {
        self.group = group;
        let entries = std::mem::take(&mut self.entries);
        (self.entries, self.other) = entries
            .into_iter()
            .chain(std::mem::take(&mut self.other))
            .partition(|e| Group::of(e) == group);
        let preferred = self.current.as_ref().or(self.base.as_ref());
        self.selected = self
            .entries
            .iter()
            .position(|e| Some(&e.snapshot.id) == preferred)
            .unwrap_or_default();
        self.notice.clear();
        self.layout();
    }
    fn layout(&mut self) {
        self.offsets.clear();
        let mut y = 0.;
        let mut previous = None;
        for entry in &self.entries {
            let day = if entry.details.pinned {
                None
            } else {
                Some(local_time(entry.snapshot.created_ms).map(|d| d.date_naive()))
            };
            if previous != Some(day) {
                y += HEADER;
            }
            self.offsets.push(y);
            previous = Some(day);
            y += ROW;
        }

        self.reveal = true;
    }
}
