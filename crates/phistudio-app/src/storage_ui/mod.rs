//! Storage preferences and background inspection of the private workspace.
mod scan;
use crate::{
    i18n::{format as translate, tr},
    theme::{self, rows},
    workbench::Workbench,
    workspace_ui::{View, size},
};
use phistudio_core::storage_cleanup::Session;
use scan::{Context, Kind, Report, Selection};
use std::{
    path::PathBuf,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

enum Job {
    Scan,
    Automatic,
    Delete(Kind, Selection),
}
enum Outcome {
    Report(Report),
    Removed(Kind, u64),
    Automatic,
}
struct Running {
    result: mpsc::Receiver<anyhow::Result<Outcome>>,
    applying: bool,
    automatic: bool,
    session: u64,
}
#[derive(Default)]
pub(crate) struct Storage {
    lease: Option<Arc<Session>>,
    worker: Option<Running>,
    report: Option<Report>,
    confirm: Option<Kind>,
    released: Option<u64>,
    error: Option<String>,
    due: Option<Instant>,
    in_room: bool,
    last_session: u64,
    draft_open: bool,
}

impl Storage {
    pub fn attach(&mut self, lease: Option<Session>) {
        self.lease = lease.map(Arc::new);
        self.due = Some(Instant::now());
    }
    pub fn applying(&self) -> bool {
        self.worker.as_ref().is_some_and(|job| job.applying)
    }
}

impl Workbench {
    fn storage_context(&self) -> Context {
        let mut protected = vec![];
        protected.extend(self.file.clone());
        protected.extend(self.asset_root().map(PathBuf::from));
        if let Some(location) = self
            .files
            .recovery
            .as_ref()
            .and_then(|r| r.location.as_ref())
        {
            protected.push(location.chart.clone());
            protected.extend(location.assets.clone());
        }
        protected.extend(
            self.workspace
                .resource_undo
                .as_ref()
                .and_then(|r| r.backup_path())
                .map(PathBuf::from),
        );
        protected.extend(
            self.options
                .editor_sounds
                .packs
                .iter()
                .flat_map(|p| p.events.values())
                .flat_map(|r| r.paths())
                .map(PathBuf::from),
        );
        Context {
            protected,
            audio: self.audio_guide.cache_directory(),
            policy: self.options.storage_cleanup,
        }
    }

    fn storage_job(&mut self, job: Job) {
        let Some(root) = self.workspace.root.clone() else {
            return;
        };
        let ctx = self.storage_context();
        let storage = &mut self.workspace.storage;
        let Some(lease) = storage.lease.clone() else {
            return;
        };
        if storage.worker.is_some() {
            return;
        }
        let (sender, result) = mpsc::channel();
        let applying = !matches!(job, Job::Scan);
        let automatic = matches!(job, Job::Automatic);
        if !automatic {
            storage.confirm = None;
            storage.error = None;
            storage.report = None;
        }
        storage.worker = Some(Running {
            result,
            applying,
            automatic,
            session: self.session,
        });
        std::thread::spawn(move || {
            let run = || -> anyhow::Result<Outcome> {
                match job {
                    Job::Scan => Ok(Outcome::Report(scan::scan(&root, &ctx, false)?)),
                    Job::Automatic => {
                        lease.exclusive(|root| scan::apply(root, &ctx, None))??;
                        Ok(Outcome::Automatic)
                    }
                    Job::Delete(kind, selection) => {
                        let bytes = lease
                            .exclusive(|root| scan::apply(root, &ctx, Some((kind, selection))))??;
                        Ok(Outcome::Removed(kind, bytes))
                    }
                }
            };
            let _ = sender.send(run());
        });
    }

    pub(crate) fn poll_storage(&mut self) {
        let active = self.multiplayer.active();
        let state = &mut self.workspace.storage;
        if state.lease.is_none() {
            return;
        }
        if state.in_room && !active {
            state.due = Some(Instant::now());
        }
        state.in_room = active;
        if state.last_session != self.session {
            if state.draft_open {
                state.due = Some(Instant::now() + Duration::from_secs(3));
            }
            state.last_session = self.session;
            state.draft_open = self
                .file
                .as_ref()
                .is_some_and(|p| p.iter().any(|c| c == ".phistudio-vcs-drafts"));
            state.confirm = None;
            state.report = None;
        }
        if let Some(worker) = &state.worker {
            let result = match worker.result.try_recv() {
                Ok(v) => v,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    Err(anyhow::anyhow!("Maintenance interrupted"))
                }
            };
            let automatic = worker.automatic;
            let current = worker.session == self.session;
            state.worker = None;
            match result {
                Ok(Outcome::Report(report)) => state.report = current.then_some(report),
                Ok(Outcome::Automatic) => state.report = None,
                Ok(Outcome::Removed(kind, bytes)) => {
                    if kind == Kind::Cache {
                        self.audio_guide.discard_cache();
                    }
                    state.released = Some(bytes);
                    self.storage_job(Job::Scan);
                    return;
                }
                Err(error) if automatic => {
                    eprintln!("Automatic cleanup: {error:#}");
                    if error
                        .downcast_ref::<std::io::Error>()
                        .is_some_and(|e| e.kind() == std::io::ErrorKind::WouldBlock)
                    {
                        state.due = Some(Instant::now() + Duration::from_secs(60));
                    }
                }
                Err(error) => {
                    eprintln!("Storage maintenance: {error:#}");
                    state.error = Some(tr(
                        if error
                            .downcast_ref::<std::io::Error>()
                            .is_some_and(|e| e.kind() == std::io::ErrorKind::WouldBlock)
                        {
                            "Storage is in use. Try again later."
                        } else {
                            "Storage changed or could not be read. Scan again."
                        },
                    ));
                }
            }
        }
        if !self.windows.settings {
            state.confirm = None;
        }
        if state.due.is_some_and(|d| Instant::now() >= d)
            && !active
            && !self.files.busy
            && !self.workspace.loading
            && self.files.request.is_none()
            && state.confirm.is_none()
            && !self.files.recovery_loading
            && self.files.recovery.is_none()
        {
            state.due = Some(Instant::now() + Duration::from_secs(24 * 3600));
            if self.options.storage_cleanup.automatic {
                self.storage_job(Job::Automatic);
            }
        }
    }

    pub(crate) fn settings_storage(&mut self, ui: &mut egui::Ui) {
        if self.workspace.storage.lease.is_none() {
            ui.label(tr("Storage unavailable"));
            return;
        }
        let state = &self.workspace.storage;
        if state.worker.is_none() && state.report.is_none() && state.error.is_none() {
            self.storage_job(Job::Scan);
        }
        self.ui_region(ui, "editor.settings.storage", |app, ui, id| match id {
            "editor.settings.storage.usage" => app.storage_usage(ui),
            "editor.settings.storage.actions" => app.storage_actions(ui),
            "editor.settings.storage.resources" => {
                let ready =
                    !app.workspace.storage.applying() && !app.files.busy && !app.workspace.loading;
                if rows::enabled_row(
                    ui,
                    "Scan project resources",
                    ready && app.asset_root().is_some(),
                )
                .clicked()
                {
                    app.windows.settings = false;
                    app.open_workspace(View::Resources);
                    let mut browser = std::mem::take(&mut app.workspace.browser);
                    app.begin_review(&mut browser);
                    app.workspace.browser = browser;
                }
                let project = app
                    .current_workspace()
                    .filter(|_| !app.multiplayer.temporary());
                if rows::enabled_row(ui, "Version history", ready && project.is_some()).clicked()
                    && let Some(path) = project
                {
                    app.windows.settings = false;
                    app.open_workspace(View::Versions(path));
                }
            }
            "editor.settings.storage.automatic" => app.storage_policy(ui),
            _ => {}
        });
    }

    fn storage_usage(&mut self, ui: &mut egui::Ui) {
        let state = &self.workspace.storage;
        ui.strong(tr("Storage usage"));
        if let Some(error) = &state.error {
            ui.colored_label(theme::flick(), error);
        }
        if let Some(bytes) = state.released {
            ui.small(translate("Removed {0}", &[size(bytes)]));
        }
        if state.worker.is_some() {
            ui.spinner();
            ui.ctx().request_repaint_after(Duration::from_millis(100));
            return;
        }
        if let Some(report) = &state.report {
            let total = report.sizes.values().sum::<u64>();
            ui.heading(size(total));
            for (&kind, &bytes) in &report.sizes {
                if bytes == 0 {
                    continue;
                }
                ui.label(format!("{} · {}", tr(kind.label()), size(bytes)));
                ui.add(
                    egui::ProgressBar::new(bytes as f32 / total.max(1) as f32)
                        .desired_height(4.)
                        .fill(theme::accent()),
                );
            }
            if report.skipped > 0 {
                ui.small(tr("Some folders were skipped. Sizes may be incomplete."));
            }
        }
        if rows::row(ui, "Refresh").clicked() {
            self.storage_job(Job::Scan);
        }
    }

    fn storage_actions(&mut self, ui: &mut egui::Ui) {
        let state = &mut self.workspace.storage;
        let Some(report) = &mut state.report else {
            return;
        };
        if state.worker.is_some() {
            return;
        }
        let ready = !self.files.busy
            && !self.workspace.loading
            && self.files.request.is_none()
            && !self.multiplayer.active();
        if !ready {
            ui.small(tr("Storage is in use. Try again later."));
        }
        if let Some(kind) = state.confirm {
            let Some(selection) = report.choices.get(&kind) else {
                state.confirm = None;
                return;
            };
            ui.strong(tr(kind.action()));
            ui.label(translate(
                "Delete {0}? This cannot be undone.",
                &[size(selection.bytes())],
            ));
            if kind == Kind::Models {
                ui.small(tr("Separation will download the models again."));
            }
            if kind == Kind::Sounds {
                ui.small(tr(
                    "Imported audio outside all sound packs will be deleted.",
                ));
            }
            let [delete, cancel] = rows::pair(ui, ("Delete", ready), ("Cancel", true));
            if cancel.clicked() {
                state.confirm = None;
            } else if delete.clicked()
                && let Some(selection) = report.choices.remove(&kind)
            {
                self.storage_job(Job::Delete(kind, selection));
            }
            return;
        }
        for kind in Kind::ACTIONS {
            let selection = report.choices.get(&kind).filter(|s| !s.empty());
            if let Some(selection) = selection {
                ui.small(translate("Can free {0}", &[size(selection.bytes())]));
            }
            if rows::enabled_row(ui, kind.action(), ready && selection.is_some()).clicked() {
                state.confirm = Some(kind);
            }
        }
    }

    fn storage_policy(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        let policy = &mut self.options.storage_cleanup;
        let before = *policy;
        theme::checkbox(ui, &mut policy.automatic, tr("Automatic cleanup"));
        ui.small(tr(
            "Keeps saved projects, recovery, models and sound packs.",
        ));
        if policy.automatic {
            let labels = [
                "Room cache limit (MiB)",
                "Keep downloads (days)",
                "Keep partial files (hours)",
                "Keep removed plugins (days)",
            ];
            let form = crate::form::Form::new(ui, &labels);
            for (label, (value, range)) in labels.into_iter().zip([
                (&mut policy.cache_mib, 16..=8192),
                (&mut policy.cache_days, 1..=90),
                (&mut policy.partial_hours, 1..=168),
                (&mut policy.plugin_days, 1..=90),
            ]) {
                form.field(ui, label, |ui| {
                    ui.add(
                        crate::numeric::Value::field(value)
                            .range(range)
                            .unconfigured(),
                    )
                });
            }
        }
        if *policy != before {
            self.workspace.storage.due = Some(Instant::now() + Duration::from_secs(3));
        }
    }
}

#[cfg(test)]
mod tests;
