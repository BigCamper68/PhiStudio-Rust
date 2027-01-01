use super::*;

impl Workbench {
    pub fn restore_recovery(&mut self) {
        let Some(snapshot) = self.files.recovery.take() else {
            return;
        };
        let (file, assets) = snapshot
            .location
            .map_or((None, None), |p| (Some(p.chart), p.assets));
        self.replace_document(snapshot.document, file, assets);
        self.editor = Editor::recovered(self.editor.document().clone());
        self.transport.beat = snapshot.beat;
        self.line = snapshot.line;
        self.status = "Unsaved changes restored; save to keep them in the project".into();
    }

    pub fn accept_saved_workspace(
        &mut self,
        location: phistudio_core::ProjectLocation,
        point: phistudio_core::SavePoint,
    ) {
        if !self.editor.mark_saved_at(point) {
            return;
        }
        let previous_assets = self.asset_root().map(Path::to_path_buf);
        self.files.working_copy = false;
        self.file = Some(location.chart);
        self.asset_directory = location.assets;
        if previous_assets.as_deref() != self.asset_root() {
            self.asset_revision = self.asset_revision.wrapping_add(1);
        }
        self.sync_plugin_project();
        self.plugins.macros.saved();
        self.sounds.emit(phistudio_core::EditorSoundEvent::Save);
        self.error = None;
        self.status = if !self.editor.is_dirty() {
            "Project saved in the library"
        } else {
            "Project saved; newer edits are still unsaved"
        }
        .into();
    }

    pub fn asset_root(&self) -> Option<&Path> {
        if let Some(root) = &self.asset_directory {
            return Some(root);
        }
        self.file.as_deref().and_then(Path::parent).map(|p| {
            if p.as_os_str().is_empty() {
                Path::new(".")
            } else {
                p
            }
        })
    }

    pub fn open(&mut self, path: PathBuf) {
        if self.inspector_dirty() {
            let assets = self.files.pending_asset_directory.take();
            self.guard_inspector(move |app| {
                app.files.pending_asset_directory = assets;
                app.open(path);
            });
            return;
        }
        if self.editor.is_dirty() || self.files.saving {
            self.files.pending_open = Some(path);
            return;
        }
        self.load(path);
    }

    pub fn discard_and_open(&mut self, path: PathBuf) {
        self.files.pending_open = None;
        self.load_now(path);
    }

    pub(super) fn load(&mut self, path: PathBuf) {
        if let Some(path) = self.plugin_before_load(path) {
            self.load_now(path);
        }
    }
    pub(crate) fn load_now(&mut self, path: PathBuf) {
        match load_chart(&path) {
            Ok(document) => {
                let assets = self.files.pending_asset_directory.take();
                self.replace_document(document, Some(path), assets);
                self.status = "Project opened".into();
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    pub(crate) fn replace_document(
        &mut self,
        document: ChartDocument,
        file: Option<PathBuf>,
        assets: Option<PathBuf>,
    ) {
        self.install_document(document, file, assets, Default::default());
    }

    pub(crate) fn install_document(
        &mut self,
        document: ChartDocument,
        file: Option<PathBuf>,
        assets: Option<PathBuf>,
        multiplayer: crate::multiplayer::State,
    ) {
        let mut workspace = std::mem::take(&mut self.workspace);
        self.note_creation.clear_project();
        let mut audio_guide = std::mem::take(&mut self.audio_guide);
        audio_guide.clear_project();
        let mut audio_notes = std::mem::take(&mut self.audio_notes);
        audio_notes.clear_project();
        workspace.view = None;
        workspace.resources.clear();
        workspace.resource_undo = None;
        workspace.renamed_state = None;
        workspace.browser = Default::default();
        workspace.resource_target = None;
        workspace.audition = Some(None);
        let session = self.session + 1;
        let texture = self.preview.texture;
        let skin = self.skin.clone();
        let skins = std::mem::take(&mut self.skins);
        let sounds = std::mem::take(&mut self.sounds);
        let updates = std::mem::take(&mut self.updates);
        let presets = std::mem::take(&mut self.presets);
        let mut curve_templates = std::mem::take(&mut self.curve_templates);
        curve_templates.clear_confirmation();
        let clipboard_history = std::mem::take(&mut self.clipboard_history);
        let preferences = self.preferences();
        let plugins = std::mem::take(&mut self.plugins);
        let clipboard = self.tools.clipboard.clone();
        let last_deleted = self.files.last_deleted.clone();
        let floating = self.preview.floating;
        let show_context = self.windows.sidebar;
        let managed_storage = self.managed_storage;
        let background_saves = self.files.background_saves;
        let timeline_split = self.timeline.split;
        let video_media_root = self.video.media_root.take();
        let lobby = std::mem::take(&mut self.lobby);
        *self = Self::new(document, file);
        self.files.background_saves = background_saves;
        self.multiplayer = multiplayer;
        self.lobby = lobby;
        self.video.media_root = video_media_root;
        self.plugins = plugins;
        if self
            .file
            .as_deref()
            .is_some_and(phistudio_core::vcs::is_working_copy)
        {
            self.files.working_copy = true;
            self.editor = Editor::recovered(self.editor.document().clone());
        }
        self.session = session;
        self.workspace = workspace;
        self.audio_guide = audio_guide;
        self.audio_notes = audio_notes;
        self.multi_line.lines = vec![self.line];
        self.preview.texture = texture;
        self.skin = skin;
        self.skins = skins;
        self.sounds = sounds;
        self.updates = updates;
        self.presets = presets;
        self.curve_templates = curve_templates;
        self.clipboard_history = clipboard_history;
        self.preview.floating = floating;
        self.windows.sidebar = show_context;
        self.asset_directory = assets;
        self.reload_project_options();
        self.managed_storage = managed_storage;
        self.timeline.split = timeline_split;
        self.apply_preferences(&preferences);
        self.files.last_deleted = last_deleted;
        self.tools.clipboard = clipboard;
        self.room_project_loaded();
        self.sync_plugin_project();
    }

    pub(super) fn reload_project_options(&mut self) {
        let Some(path) = &self.file else {
            return;
        };
        match phistudio_core::load_project_options_with_assets(
            path,
            self.asset_directory.as_deref(),
        ) {
            Ok(options) => self.project_options = options,
            Err(error) => self.error = Some(format!("Could not load package settings: {error}")),
        }
    }

    pub(crate) fn offer_version_copy(&mut self, copy: phistudio_core::vcs::WorkingCopy) {
        self.workspace.view = None;
        self.show_projects = false;
        self.files.pending_asset_directory = copy.location.assets;
        self.open(copy.location.chart);
    }

    pub fn offer_project(&mut self, project: phistudio_core::ImportedProject) {
        self.show_projects = false;
        if let Some(index) = project.suggested {
            self.files.pending_asset_directory = Some(project.assets);
            self.open(project.charts[index].path.clone());
        } else {
            self.files.imported_project = Some(project);
        }
    }

    pub fn save(&mut self, path: PathBuf) {
        let target = path.clone();
        if !self.guard_draft(true, move |app| app.save_resolved(target)) {
            self.save_resolved(path);
        }
    }

    fn save_resolved(&mut self, path: PathBuf) {
        if self.multiplayer.temporary() {
            self.save_action_resolved();
            return;
        }
        if let Some(path) = self.plugin_before_save(path) {
            self.save_now(path);
        }
    }
    pub(crate) fn save_now(&mut self, path: PathBuf) {
        if self.multiplayer.temporary() {
            self.save_action_resolved();
            return;
        }
        if self.files.saving {
            return;
        }
        let write = crate::files::ChartSave::capture(self, path);
        if self.files.background_saves {
            self.files.saving = true;
            self.files.write = Some(Box::new(write));
        } else {
            // Standalone Workbench callers have no FileManager to poll.
            write.run().finish(self);
        }
    }

    pub(crate) fn chart_saved(&mut self, path: PathBuf, point: phistudio_core::SavePoint) {
        if !self.editor.mark_saved_at(point) {
            return;
        }
        self.plugins.macros.saved();
        self.sounds.emit(phistudio_core::EditorSoundEvent::Save);
        self.file = Some(path);
        self.files.working_copy = false;
        self.status = if !self.editor.is_dirty() {
            "Chart saved"
        } else {
            "Project saved; newer edits are still unsaved"
        }
        .into();
        self.error = None;
    }

    pub(crate) fn save_action(&mut self) {
        if !self.files.busy
            && !self.files.saving
            && !self.guard_draft(true, Self::save_action_resolved)
        {
            self.save_action_resolved();
        }
    }

    fn save_action_resolved(&mut self) {
        if self.files.busy {
            return;
        }
        if !self.multiplayer.copies_allowed() {
            self.error = Some(crate::i18n::tr("Local copies are disabled"));
        } else if self.multiplayer.temporary() {
            self.files.request = Some(if self.workspace.root.is_some() {
                crate::files::FileRequest::SaveWorkspace
            } else {
                crate::files::FileRequest::ExportCurrent
            });
        } else if let Some(path) = self.file.clone() {
            self.save_resolved(path);
        } else {
            self.files.request = Some(crate::files::FileRequest::SaveWorkspace);
        }
    }

    pub(crate) fn open_package_action(&mut self) {
        if self.files.busy {
            return;
        }
        self.transport.playing = false;
        self.timeline.cancel_gesture();
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            self.files.request = Some(crate::files::FileRequest::Package);
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            self.files.path_input.clear();
            self.files.package_dialog = true;
        }
    }
}
