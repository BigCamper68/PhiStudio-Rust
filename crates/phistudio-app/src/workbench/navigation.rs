use super::*;

impl Workbench {
    pub fn modal_open(&self) -> bool {
        self.show_projects || self.modal_open_except_projects()
    }

    pub(crate) fn modal_open_except_projects(&self) -> bool {
        self.plugin_editor_action_modal() || self.workflow_modal_open()
    }

    pub(crate) fn modal_open_except_editor_action(&self) -> bool {
        self.show_projects || self.workflow_modal_open()
    }

    fn workflow_modal_open(&self) -> bool {
        self.plugin_dialog_modal() || self.workflow_modal_open_without_plugin_dialogs()
    }

    pub(crate) fn workflow_modal_open_without_plugin_dialogs(&self) -> bool {
        self.release_notes_open() || self.workflow_modal_open_without_release_notes()
    }
    pub(crate) fn modal_open_except_release_notes(&self) -> bool {
        self.plugin_editor_action_modal()
            || self.plugin_dialog_modal()
            || self.workflow_modal_open_without_release_notes()
    }
    pub(crate) fn modal_open_except_editor_sounds(&self) -> bool {
        self.release_notes_open()
            || self.plugin_editor_action_modal()
            || self.plugin_dialog_modal()
            || self.workflow_modal_open_without_sound_manager()
    }
    fn workflow_modal_open_without_release_notes(&self) -> bool {
        self.sounds.open || self.workflow_modal_open_without_sound_manager()
    }
    pub(crate) fn modal_open_except_speed_curve(&self) -> bool {
        self.custom_easing.open || self.modal_open_except_graphs()
    }
    pub(crate) fn modal_open_except_custom_easing(&self) -> bool {
        self.speed_curve.captures_input() || self.modal_open_except_graphs()
    }
    pub(crate) fn modal_open_except_graphs(&self) -> bool {
        self.release_notes_open()
            || self.sounds.open
            || self.plugin_editor_action_modal()
            || self.plugin_dialog_modal()
            || self.workflow_modal_open_without_curve()
    }
    fn workflow_modal_open_without_sound_manager(&self) -> bool {
        self.custom_easing.open
            || self.speed_curve.captures_input()
            || self.workflow_modal_open_without_curve()
    }
    fn workflow_modal_open_without_curve(&self) -> bool {
        self.windows.dock.leave.is_some()
            || self.multiplayer.open
            || self.plugins.permissions_open()
            || self.plugin_provider_modal()
            || self.plugin_file_hook_modal()
            || self.workspace.view.is_some()
            || self.line_tools.show
            || self.video.open
            || self.playtest.setup
            || self.playtest.active()
            || self.palette.is_some()
            || self.files.modal_open()
            || self.close_requested
    }

    pub(crate) fn preferences(&self) -> phistudio_core::EditorPreferences {
        phistudio_core::EditorPreferences {
            docked_plugins: self.plugins.docked.clone(),
            multi_line: self
                .multi_line
                .preferences(self.editor.document().line_count()),
            version: 1,
            video: self.video.settings.clone(),
            lanes: self.timeline.lanes,
            division: self.timeline.division,
            zoom: self.timeline.zoom,
            timeline_split: self.timeline.split,
            sidebar: self.windows.sidebar,
            floating_preview: self.preview.floating,
            floating_properties: self.windows.floating_properties,
            grid_window: self.windows.grid,
            music_volume: self.transport.music_volume,
            hitsound_volume: self.transport.hitsound_volume,
            options: self.options.clone(),
        }
        .normalized()
    }

    pub(crate) fn apply_preferences(&mut self, value: &phistudio_core::EditorPreferences) {
        let value = value.clone().normalized();
        self.multi_line
            .apply_preferences(&value.multi_line, self.editor.document().line_count());
        self.plugins.docked = value.docked_plugins;
        self.video.settings = value.video;
        self.timeline.lanes = value.lanes;
        self.timeline.division = value.division;
        self.timeline.zoom = value.zoom;
        self.timeline.split = value.timeline_split;
        self.windows.sidebar = value.sidebar;
        self.preview.floating = value.floating_preview;
        self.windows.floating_properties = value.floating_properties;
        self.windows.grid = value.grid_window;
        self.transport.music_volume = value.music_volume;
        self.transport.hitsound_volume = value.hitsound_volume;
        self.options = value.options;
    }

    #[cfg(any(target_os = "android", test))]
    pub(crate) fn android_back(&mut self, ctx: &egui::Context) {
        if egui::Popup::is_any_open(ctx) {
            egui::Popup::close_all(ctx);
            return;
        }
        if self.windows.header_menu == state::HeaderMenu::Open && !self.modal_open() {
            self.windows.header_menu = state::HeaderMenu::Dismiss;
            return;
        }
        self.back();
    }

    pub fn back(&mut self) {
        if self.windows.dock.leave.take().is_some() {
            return;
        }
        if self.plugins.devtools.open && !self.modal_open() {
            self.plugins.devtools.close();
            self.plugins.composition.original = false;
            self.plugins.composition.refresh_layout();
            return;
        }
        if self.multiplayer.chat.open {
            self.multiplayer.chat.open = false;
            return;
        }
        if self.multiplayer.open {
            self.cancel_room_dialog();
            if self.show_projects {
                self.leave_room();
            }
            self.multiplayer.open = false;
            return;
        }
        if self.release_notes_back() {
            return;
        }
        if self.sounds.open && !self.modal_open_except_editor_sounds() {
            self.sounds.open = false;
            return;
        }
        if self.custom_easing.open && !self.modal_open_except_custom_easing() {
            self.custom_easing_back();
            return;
        }
        if self.speed_curve.open && !self.modal_open_except_speed_curve() {
            if !self.speed_curve.dismiss_context() {
                self.speed_curve.close();
            }
            return;
        }
        if self.cancel_plugin_editor_action() {
            return;
        }
        self.cancel_plugin_input();
        if self.cancel_plugin_file_hook() {
            return;
        }
        if self.cancel_plugin_provider_ui() {
            return;
        }
        if self.video_back() {
            return;
        }
        if self.playtest_back() {
            return;
        }
        if self.preview.expanded() {
            if self.preview.in_workspace && self.panel_escape() {
                return;
            }
            if self.preview.placement.enabled {
                self.close_direct_placement();
            } else {
                self.close_expanded_preview();
            }
            return;
        }
        if std::mem::take(&mut self.windows.problems) {
            self.numeric_reset = None;
            return;
        }
        self.timeline.cancel_gesture();
        let was_playing = self.transport.playing;
        self.transport.playing = false;
        if self.files.busy {
            return;
        }
        if self.files.recovery.is_some() {
            return;
        }
        if self.files.media.take().is_some() || self.files.delete_project.take().is_some() {
            return;
        }
        if std::mem::take(&mut self.line_tools.show) {
            return;
        }
        if self.files.export_package.take().is_some() || self.files.new_chart.take().is_some() {
            return;
        }
        if matches!(
            self.workspace.view,
            Some(crate::workspace_ui::View::Versions(_))
        ) && self.workspace.repository.back()
        {
            return;
        }
        if self.workspace.view == Some(crate::workspace_ui::View::Resources) && self.resource_back()
        {
            return;
        }
        if self.workspace.view.take().is_some() {
            self.workspace.audition = Some(None);
            return;
        }
        if self.show_projects && !self.files.modal_open() && self.plugins.close_top(false) {
            return;
        }
        if self.show_projects && self.lobby.open {
            self.lobby.back();
            return;
        }
        if std::mem::take(&mut self.show_projects) {
            return;
        }
        if std::mem::take(&mut self.files.package_dialog)
            || self.files.imported_project.take().is_some()
        {
            return;
        }
        if self.files.cancel_pending_open() {
            return;
        }
        if self.close_advanced_window() || self.windows.creation_defaults.take().is_some() {
            return;
        }
        if self.windows.edit {
            self.windows.edit = false;
            return;
        }
        if self.close_shader_source()
            || self.finish_noise_note_pick(None)
            || self.close_detached_panel()
        {
            return;
        }
        if self.audio_notes.show {
            self.audio_notes.close();
            return;
        }
        if self.tools.show {
            self.tools.show = false;
            return;
        }
        if std::mem::take(&mut self.audio_guide.show) {
            return;
        }
        if std::mem::take(&mut self.tools.axes.open) {
            return;
        }
        if std::mem::take(&mut self.multi_line.show) {
            return;
        }
        if self.windows.floating_properties
            && !self.windows.settings
            && !self.windows.help
            && !self.windows.bpm
            && !self.windows.line_properties
            && self.guard_inspector(|app| app.windows.floating_properties = false)
        {
            return;
        }
        if self.windows.close_auxiliary() {
            return;
        }
        if self.plugins.close_top(true) {
            return;
        }
        if self.reset_editor_layout() {
            return;
        }
        if self.panel_back() {
            self.transport.playing = was_playing;
            return;
        }
        if self.preview.floating {
            self.preview.floating = false;
        } else if !self.noise_back() && !self.shader_back() {
            self.plugins.macros.stop();
            let hidden = std::mem::take(&mut self.plugins.macros.hide_toolbar);
            if self.plugins.composition.restore() || hidden {
                self.transport.playing = was_playing;
                return;
            }
            self.close_requested = true;
        }
    }
}
