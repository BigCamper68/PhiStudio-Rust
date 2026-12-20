//! Execute button targets in the activation that registered them.
use super::*;
use phistudio_sdk::{ButtonTarget, EditorAction};

impl Workbench {
    pub(crate) fn plugin_tree_button(
        &mut self,
        ui: &mut egui::Ui,
        plugin: &str,
        title: &str,
        target: &ButtonTarget,
        menu: bool,
    ) {
        let Some(origin) = self
            .plugins
            .registry
            .plugins
            .iter()
            .find(|p| p.manifest.id == plugin)
            .and_then(|p| p.origin.as_ref())
        else {
            return;
        };
        let Some(runtime) = &self.plugins.runtime else {
            return;
        };
        let enabled = !self.modal_open()
            && match target {
                ButtonTarget::Command { .. } => !self.plugins.busy(),
                ButtonTarget::Panel { id } => self
                    .plugins
                    .panels
                    .get(&(origin.plugin.clone(), id.clone()))
                    .is_some_and(|panel| &panel.origin == origin),
                ButtonTarget::Tool { .. } => !self.preview.placement.enabled,
                _ => true,
            };
        let selected = matches!(target, ButtonTarget::Tool { id }
                if self.plugin_tool_selected(origin, id));

        let title = widgets::Labels::new(&self.plugins.registry, origin).tr(title);
        let hit = if matches!(target, ButtonTarget::Tool { .. }) {
            ui.add_enabled(enabled, egui::SelectableLabel::new(selected, title))
                .clicked()
        } else {
            ui.add_enabled(enabled, egui::Button::new(title)).clicked()
        };
        if !hit || !runtime.is_current(origin) {
            return;
        }
        let origin = origin.clone();
        if menu {
            ui.close_menu();
        }
        match target.clone() {
            ButtonTarget::Editor { id } => self.open_custom_editor(origin, &id),
            ButtonTarget::Command { id } => self.plugin_command(&origin.plugin, &id, Value::Null),
            ButtonTarget::Panel { id } => self.open_plugin_panel(&origin, &id),
            ButtonTarget::Track { id } => self.open_plugin_track(&origin, &id),
            ButtonTarget::Tool { id } => {
                self.select_plugin_tool(&origin, (!selected).then_some(id.as_str()))
            }
            ButtonTarget::Navigate { page } => {
                self.request_editor_action(EditorAction::Navigate { page })
            }
        }
    }
}
