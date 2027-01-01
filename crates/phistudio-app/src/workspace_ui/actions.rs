use super::*;

impl Workbench {
    pub(crate) fn current_workspace(&self) -> Option<PathBuf> {
        let root = self.workspace.root.as_ref()?.join("projects");
        let relative = self.file.as_ref()?.strip_prefix(&root).ok()?;
        Some(root.join(relative.components().next()?))
    }

    pub(crate) fn workspace_request(&mut self, job: WorkspaceJob) {
        if matches!(
            job,
            WorkspaceJob::ImportResources(_) | WorkspaceJob::ImportResource { .. }
        ) && !self.multiplayer.may_upload()
        {
            self.line_tools.importing = false;
            self.error = Some(crate::i18n::tr("Resource uploads are disabled"));
            return;
        }
        self.transport.playing = false;
        self.files.request = Some(FileRequest::Workspace(job));
    }

    pub(crate) fn open_workspace(&mut self, view: View) {
        let target = view.clone();
        if self.guard_inspector(move |app| app.open_workspace(target)) {
            return;
        }
        self.transport.playing = false;
        self.workspace.confirm_delete = None;
        self.workspace.confirm_restore = false;
        self.workspace.line = self.line;
        self.workspace.layer = self.events.layer;
        let job = match &view {
            View::Patterns => Some(WorkspaceJob::Patterns),
            View::Resources => Some(WorkspaceJob::Resources),
            View::Versions(p) => {
                self.workspace.repository = Default::default();
                Some(WorkspaceJob::Repository {
                    workspace: p.clone(),
                    revision: None,
                    action: repository::Action::Refresh,
                })
            }
            View::Project(_) => None,
        };
        self.workspace.view = Some(view);
        self.workspace.loading = job.as_ref().is_some_and(WorkspaceJob::read_only);
        if let Some(job) = job {
            self.workspace_request(job);
        }
    }

    pub(crate) fn accept_resource_file(&mut self, file: MediaFile) {
        let replace = self.workspace.resource_target.take();
        self.workspace_request(WorkspaceJob::ImportResource { file, replace });
    }

    pub(crate) fn workspace_result(&mut self, session: u64, result: WorkspaceResult) {
        use WorkspaceResult::*;
        if session != self.session && !matches!(&result, Patterns(_) | Library(_)) {
            return;
        }
        self.error = None;
        match result {
            Repository {
                workspace,
                status,
                notice,
            } => {
                if self.workspace.view == Some(View::Versions(workspace)) {
                    self.accept_repository(status);
                    self.workspace.repository.notice = notice;
                }
            }
            ConfirmRestore(workspace, id) => {
                let state = &mut self.workspace.repository;
                if self.workspace.view == Some(View::Versions(workspace))
                    && state
                        .entries
                        .get(state.selected)
                        .is_some_and(|v| v.snapshot.id == id)
                {
                    state.current = None;
                    state.page = repository::Page::Restore;
                }
            }
            RepositoryWorking {
                workspace,
                copy,
                status,
            } => {
                if self.current_workspace().as_ref() != Some(&workspace) {
                    self.offer_version_copy(*copy);
                    return;
                }
                let view = self.workspace.view.clone();
                self.replace_document(
                    copy.document,
                    Some(copy.location.chart),
                    copy.location.assets,
                );
                self.editor = core::Editor::recovered(self.editor.document().clone());
                self.project_options = copy.options;
                self.workspace.view = view.or(Some(View::Versions(workspace)));
                self.accept_repository(status);
                self.workspace.repository.notice =
                    "Version loaded as unsaved work; press Save to keep it in the project".into();
                self.show_projects = false;
            }
            Comparison(workspace, comparison) => {
                let state = &mut self.workspace.repository;
                if self.workspace.view == Some(View::Versions(workspace))
                    && state
                        .entries
                        .get(state.selected)
                        .is_some_and(|e| e.snapshot.id == comparison.from)
                {
                    state.comparison = Some(*comparison);
                    state.page = repository::Page::Compare;
                }
            }
            HistoryStorage(workspace, revision, usage) => {
                if self.workspace.view == Some(View::Versions(workspace)) {
                    let state = &mut self.workspace.repository;
                    state.revision = Some(revision);
                    state.storage = Some(usage);
                    state.page = repository::Page::Archive;
                }
            }
            RepositoryExport(_) => unreachable!("History exports are handled by FileManager"),
            Patterns(entries) => {
                self.workspace.patterns = entries;
                self.status = "Pattern library updated".into();
            }
            Insert(clipboard, settings) => match self.editor.insert_pattern(
                &clipboard,
                settings.line,
                settings.layer,
                settings.beat,
                settings.mirror,
            ) {
                Ok(selected) => {
                    self.line = settings.line;
                    self.set_object_selection(selected.normal, selected.story);
                    self.status = "Pattern inserted · Undo removes the whole insertion".into();
                    self.workspace.view = None;
                }
                Err(e) => self.error = Some(e.to_string()),
            },
            Resources {
                entries,
                undo,
                changed,
            } => {
                self.workspace.resources = entries;
                let imported = undo.as_ref().map(|u| u.name().to_owned());
                if changed {
                    self.workspace.renamed_state = None;
                    if let Some(change) = &undo {
                        self.multiplayer.imported(change);
                    }
                    self.workspace.resource_undo = undo.map(Arc::new);
                    self.asset_revision = self.asset_revision.wrapping_add(1);
                    self.sync_plugin_project();
                    self.project_covers = None;
                    self.workspace.audition = Some(None);
                }
                if self.workspace.view == Some(View::Resources) {
                    if !changed {
                        self.line_tools.invalidate_thumbnails();
                    }
                    let reveal = self
                        .workspace
                        .browser
                        .reveal_name
                        .take()
                        .or_else(|| imported.clone());
                    self.workspace
                        .browser
                        .refresh(&self.workspace.resources, reveal.as_deref());
                } else {
                    self.workspace.browser = Default::default();
                }
                self.workspace.confirm_delete = None;
                if std::mem::take(&mut self.line_tools.importing)
                    && let Some(name) = imported
                {
                    self.stage_line_texture(name);
                }
                self.status = "Project resources updated".into();
            }
            Reviewed(revision, review) => {
                if self.workspace.view == Some(View::Resources)
                    && revision == self.editor.revision()
                {
                    self.workspace.browser.accept_review(review);
                }
            }
            Inspected {
                name,
                revision,
                usages,
                preview,
            } => {
                self.workspace
                    .browser
                    .accept(&name, revision, usages, preview);
            }
            ResourceRename(change) => {
                let name = change.name().to_owned();
                let anchor = self.anchor();
                match self.editor.rename_resource(*change) {
                    Ok(undo) => {
                        self.workspace.renamed_state =
                            undo.is_none().then(|| self.editor.current_state_id());
                        if undo.is_none() {
                            self.after_external_edit(anchor);
                        }
                        self.workspace.resource_undo = undo.map(Arc::new);
                        self.asset_revision = self.asset_revision.wrapping_add(1);
                        self.sync_plugin_project();
                        self.project_covers = None;
                        self.workspace.audition = Some(None);
                        if self.workspace.view == Some(View::Resources) {
                            self.workspace.browser.dismiss_review();
                            self.workspace.browser.reveal_name = Some(name);
                            self.workspace_request(WorkspaceJob::Resources);
                        }
                    }
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
            ResourceExport(package) => {
                #[cfg(any(target_os = "android", target_os = "ios"))]
                {
                    self.files.request = Some(FileRequest::ReadyFileExport(package));
                }
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                {
                    self.files.export_path = package.name.clone();
                    self.files.export_package = Some(package);
                }
            }
            Library(library) => {
                self.library = Some(library);
                self.workspace.view = None;
                self.show_projects = true;
                self.status = "Project library updated".into();
            }
        }
    }
}
