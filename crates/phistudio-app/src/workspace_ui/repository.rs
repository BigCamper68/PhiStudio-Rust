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

#[derive(Default)]
pub(crate) struct State {
    pub revision: Option<u64>,
    pub other: Vec<HistoryEntry>,
    pub automatic: bool,
    pub comparison: Option<Comparison>,
    pub storage: Option<core::vcs::HistoryStorage>,
    pub entries: Vec<HistoryEntry>,
    pub offsets: Vec<f32>,
    pub selected: usize,
    pub page: Page,
    pub compact_detail: bool,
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
    Restore(String, String),
    Export,
    Import(PathBuf, bool),
}

pub(crate) struct History {
    pub revision: u64,
    pub entries: Vec<HistoryEntry>,
    pub selected: Option<String>,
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
            Action::Restore(id, name) => {
                let (draft, version) = repo.restore_version(&id, &working, &name)?;
                copy = Some(Box::new(draft));
                Some(version)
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
        let status = History {
            revision: repo.state.revision,
            entries: repo.history()?,
            selected,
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
        let (manual, auto): (Vec<_>, Vec<_>) =
            status.entries.into_iter().partition(|e| !e.automatic());
        state.automatic = !auto.is_empty()
            && (manual.is_empty() || (state.automatic && status.selected.is_none()));
        (state.entries, state.other) = if state.automatic {
            (auto, manual)
        } else {
            (manual, auto)
        };
        state.selected = state
            .entries
            .iter()
            .position(|v| Some(&v.snapshot.id) == status.selected.as_ref())
            .unwrap_or_default();
        state.compact_detail = status.selected.is_some();
        state.comparison = None;
        state.storage = None;
        state.layout();
    }
}

impl State {
    pub fn switch_group(&mut self) {
        std::mem::swap(&mut self.entries, &mut self.other);
        self.automatic = !self.automatic;
        self.selected = 0;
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
