use super::*;

impl Workbench {
    pub(crate) fn workspace_selector(&mut self, ui: &mut egui::Ui) {
        let before = self.advanced.right_mode;
        let mut next = before;
        let width = if before == RightMode::Events && ui.clip_rect().width() < 202. {
            (ui.clip_rect().width() - 56.).clamp(54., 104.)
        } else {
            104.
        };
        TouchCombo::from_id_salt("right-grid-mode")
            .width(width)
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
        self.change_grid_mode(next);
    }
    pub(crate) fn change_grid_mode(&mut self, next: RightMode) {
        if next != self.advanced.right_mode {
            if self.guard_inspector(move |app| app.change_grid_mode(next)) {
                return;
            }
            self.close_workspace_panels();
            self.reset_dedicated_form();
            self.shaders.selection.clear();
            self.advanced.right_mode = next;
            if next.dedicated() {
                self.retain_dedicated_panels();
            }
            self.select(None);
            self.timeline.cancel_gesture();
            self.shaders.track = None;
            self.shaders.page = ShaderPage::Effect;
            self.shaders.animation = None;
            if next == RightMode::Storyboard {
                self.open_storyboard();
            }
            if next == RightMode::NoiseFields {
                self.set_tool_now(crate::workbench::Tool::Select);
                self.refresh_noise();
            }
            if next == RightMode::Shaders {
                self.set_tool_now(crate::workbench::Tool::Select);
                self.refresh_shaders();
            }
        }
    }

    pub(crate) fn shader_toolbar(
        &mut self,
        ui: &mut egui::Ui,
        face: crate::workbench::ui_tree::Face,
        title: Option<&str>,
    ) {
        self.refresh_shaders();
        let page = crate::workbench::Panel::ShaderLibrary;
        let visible = self.windows.sidebar && self.windows.dock.current() == Some(page);
        if face
            .select(
                ui,
                crate::i18n::tr(title.unwrap_or("GLSL library")),
                true,
                visible,
            )
            .clicked()
        {
            self.toggle_panel(page);
        }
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
