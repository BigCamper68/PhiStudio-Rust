use super::*;

impl Workbench {
    pub(crate) fn workspace_selector(&mut self, ui: &mut egui::Ui) {
        let before = self.advanced.right_mode;
        let mut next = before;
        egui::ComboBox::from_id_source("right-grid-mode")
            .width(104.)
            .selected_text(crate::i18n::tr(match before {
                RightMode::Events => "Events",
                RightMode::Storyboard => "Storyboard",
                RightMode::Shaders => "Shaders",
                RightMode::NoiseFields => "Noise Fields",
            }))
            .touch_show_ui(ui, |ui| {
                ui.selectable_value(&mut next, RightMode::Events, crate::i18n::tr("Events"));
                ui.selectable_value(
                    &mut next,
                    RightMode::Storyboard,
                    crate::i18n::tr("Storyboard"),
                );
                ui.selectable_value(&mut next, RightMode::Shaders, crate::i18n::tr("Shaders"));
                ui.selectable_value(
                    &mut next,
                    RightMode::NoiseFields,
                    crate::i18n::tr("Noise Fields"),
                );
            });
        if next != before {
            if !self.flush_shader_draft() {
                return;
            }
            self.advanced.right_mode = next;
            self.select(None);
            self.timeline.cancel_gesture();
            self.shaders.track = None;
            self.shaders.page = ShaderPage::Effect;
            self.shaders.animation = None;
            if next == RightMode::Storyboard {
                self.open_storyboard();
            }
            if next == RightMode::NoiseFields {
                self.windows.sidebar = true;
                self.windows.edit = false;
                self.windows.floating_properties = false;
                self.set_tool_now(crate::workbench::Tool::Select);
                self.refresh_noise();
            }
            if next == RightMode::Shaders {
                self.windows.sidebar = true;
                self.windows.edit = false;
                self.windows.floating_properties = false;
                self.set_tool_now(crate::workbench::Tool::Select);
                self.refresh_shaders();
            }
        }
    }

    pub(crate) fn shader_toolbar(&mut self, ui: &mut egui::Ui) {
        self.refresh_shaders();
        let valid = self.shaders.error.is_none();
        ui.add_enabled_ui(valid, |ui| {
            let keys = self.shaders.animation_track().is_some();
            if ui
                .add_enabled(
                    !keys || self.shaders.selected.is_some(),
                    egui::Button::new(crate::i18n::tr(if keys {
                        "Add key at cursor"
                    } else {
                        "Add shader at cursor"
                    })),
                )
                .clicked()
            {
                self.add_shader();
            }
            if ui.button(crate::i18n::tr("Import GLSL")).clicked() {
                self.open_media_picker(MediaKind::Shader);
            }
            if ui.button(crate::i18n::tr("New GLSL")).clicked() {
                self.new_shader_code(TEMPLATE.into());
            }
            if ui
                .selectable_label(self.shaders.code_view, crate::i18n::tr("GLSL"))
                .clicked()
            {
                self.shaders.code_view = !self.shaders.code_view;
            }
            if ui
                .selectable_label(self.windows.sidebar, crate::i18n::tr("Properties"))
                .clicked()
            {
                self.windows.sidebar = !self.windows.sidebar;
            }
        });
    }

    pub(crate) fn shader_edit_availability(&mut self) -> (bool, bool) {
        self.refresh_shaders();
        if self.shaders.error.is_some() {
            return (false, false);
        }
        let keys = self.shaders.animation_track().is_some();
        let selected = self
            .shaders
            .selection
            .iter()
            .any(|id| id.parameter.is_some() == keys)
            || if keys {
                self.shaders.animation.is_some()
            } else {
                self.shaders.selected.is_some()
            };
        let group = self.shaders.selection_clipboard.len() >= 2
            && self
                .shaders
                .selection_clipboard
                .iter()
                .all(|(name, _)| name.is_some() == keys);
        let paste = group
            || if keys {
                self.shaders.keyframe_clipboard.is_some()
            } else {
                self.shaders.clipboard.is_some()
            };
        (
            selected,
            paste && (!keys || self.shaders.selected.is_some()),
        )
    }
}
