//! Draw only buttons bound to the current native location, across active plugins.
use super::*;
use phistudio_sdk::{ButtonLocation, ButtonTarget, EditorAction};

impl Workbench {
    pub(crate) fn plugin_buttons(&mut self, ui: &mut egui::Ui, location: ButtonLocation) {
        let Some(runtime) = &self.plugins.runtime else {
            return;
        };
        let mut entries = Vec::new();
        for info in &self.plugins.registry.plugins {
            let (Some(origin), Some(buttons)) = (&info.origin, info.editor_buttons()) else {
                continue;
            };
            if runtime.is_current(origin) {
                for button in buttons.iter().filter(|b| b.location == location) {
                    entries.push((origin, button));
                }
            }
        }
        if entries.is_empty() {
            return;
        }
        entries.sort_by_key(|(_, button)| button.order);
        let menu = matches!(location, ButtonLocation::File | ButtonLocation::Windows);
        if menu {
            ui.separator();
        }
        let mut clicked = None;
        for (origin, button) in entries {
            let enabled = !self.modal_open()
                && match &button.target {
                    ButtonTarget::Command { .. } => !self.plugins.busy(),
                    ButtonTarget::Panel { id } => self
                        .plugins
                        .panels
                        .get(&(origin.plugin.clone(), id.clone()))
                        .is_some_and(|panel| &panel.origin == origin),
                    ButtonTarget::Tool { .. } => !self.preview.placement.enabled,
                    _ => true,
                };
            let selected = matches!(&button.target, ButtonTarget::Tool { id }
                if self.plugin_tool_selected(origin, id));
            let hit = ui
                .push_id(
                    (
                        "plugin-button",
                        &origin.plugin,
                        origin.generation,
                        &button.id,
                    ),
                    |ui| {
                        let title = crate::i18n::tr(&button.title);
                        if matches!(button.target, ButtonTarget::Tool { .. }) {
                            ui.add_enabled(enabled, egui::SelectableLabel::new(selected, title))
                                .clicked()
                        } else {
                            ui.add_enabled(enabled, egui::Button::new(title)).clicked()
                        }
                    },
                )
                .inner;
            if hit {
                clicked = Some((origin.clone(), button.target.clone(), selected));
            }
        }
        let Some((origin, target, selected)) = clicked else {
            return;
        };
        if !runtime.is_current(&origin) {
            return;
        }
        if menu {
            ui.close_menu();
        }
        match target {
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
