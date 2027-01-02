//! VUI-2. Reference implementation for action rows, pairs and compact tool strips.
use super::*;
use crate::workbench::Panel;

impl Workbench {
    fn edit_status(&mut self, ui: &mut egui::Ui, show_clipboard: bool) -> (bool, bool) {
        let dedicated = self.advanced.right_mode.dedicated();
        let noise = self.advanced.right_mode == crate::advanced_ui::RightMode::NoiseFields;
        if noise {
            self.noise_edit_availability()
        } else if dedicated {
            self.shader_edit_availability()
        } else {
            let counts = self.selection_counts();
            let count = counts.notes + counts.events + counts.story;
            let copied = self.tools.clipboard.as_ref().map_or(0, |c| c.len());
            let (key, events) = if crate::story_grid::active(self) {
                ("{0} notes · {1} storyboard events", counts.story)
            } else {
                ("{0} notes · {1} events", counts.events)
            };
            let status = crate::i18n::format(key, &[counts.notes.to_string(), events.to_string()]);
            if show_clipboard {
                let link = crate::i18n::format("Clipboard · {0}", &[copied.to_string()]);
                let measure = |s: &str| {
                    ui.painter()
                        .layout_no_wrap(
                            s.into(),
                            egui::TextStyle::Small.resolve(ui.style()),
                            caption(),
                        )
                        .size()
                        .x
                };
                let horizontal = measure(&status) + measure(&link) + 16. <= ui.available_width();
                let layout = if horizontal {
                    egui::Layout::left_to_right(egui::Align::Center)
                } else {
                    egui::Layout::top_down(egui::Align::Min)
                };
                ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 32.), layout, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    ui.small(RichText::new(status).color(caption()));
                    let width = ui.available_width();
                    if ui
                        .add_sized([width, 32.], egui::Link::new(RichText::new(link).small()))
                        .clicked()
                    {
                        self.open_panel(Panel::Clipboard);
                    }
                });
            } else {
                ui.small(status);
            }
            (count > 0, copied > 0)
        }
    }

    pub(super) fn quick_edits(&mut self, ui: &mut egui::Ui) {
        use egui::{Key, Modifiers};
        let (selected, paste) = self.edit_status(ui, true);
        let gap =
            ((ui.available_width() - 5. * 32.) / 4.).clamp(1., ui.spacing().item_spacing.x.max(1.));
        let width = ((ui.available_width() - 4. * gap) / 5.).max(32.);
        rows::strip(ui, |ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (key, label) in [
                (Key::C, "Copy"),
                (Key::V, "Paste at cursor"),
                (Key::X, "Cut"),
                (Key::D, "Duplicate"),
                (Key::Delete, "Delete"),
            ] {
                let enabled = if key == Key::V { paste } else { selected };
                if rows::icon(ui, label, enabled, width).clicked() {
                    self.default_tool_key(
                        key,
                        if key == Key::Delete {
                            Modifiers::NONE
                        } else {
                            Modifiers::COMMAND
                        },
                    );
                }
            }
        });
    }

    pub(crate) fn edit_actions(&mut self, ui: &mut egui::Ui) {
        use egui::{Key, Modifiers};
        let dedicated = self.advanced.right_mode.dedicated();
        let noise = self.advanced.right_mode == crate::advanced_ui::RightMode::NoiseFields;
        let (selected, paste) = self.edit_status(ui, false);
        let copy = rows::enabled_row(ui, "Copy", selected);
        let insert = rows::enabled_row(ui, "Paste at cursor", paste);
        let [cut, duplicate] = rows::pair(ui, ("Cut", selected), ("Duplicate", selected));
        if !dedicated {
            if selected && let Ok(offset) = self.duplicate_offset(ui.ctx()) {
                ui.small(crate::i18n::format(
                    "Duplicate offset · +{0} beats",
                    &[offset.to_string()],
                ));
                if rows::link(ui, "Repeat settings").clicked() {
                    self.tools.page = if self.story_selection().is_empty() {
                        Page::Transform
                    } else {
                        Page::Story
                    };
                    self.tools.scroll_to_repeat = true;
                    self.open_panel(Panel::Tools);
                }
            }
            for (key, page) in [
                ("Paste options", Panel::Paste),
                ("Selection", Panel::Selection),
                ("Clipboard history", Panel::Clipboard),
                ("Tools", Panel::Tools),
            ] {
                if rows::link(ui, key).clicked() {
                    self.open_panel(page);
                }
            }
        } else if rows::enabled_row(ui, "Clear selection", selected).clicked() {
            if noise {
                self.select_noise(None, false);
            } else {
                crate::shader_ui::grid::select(self, None);
            }
        }
        ui.separator();
        let delete = rows::enabled_row(ui, "Delete", selected);
        #[cfg(target_os = "android")]
        let keyboard = crate::android::HARDWARE_KEYBOARD.load(std::sync::atomic::Ordering::Relaxed);
        #[cfg(not(target_os = "android"))]
        let keyboard = !cfg!(target_os = "ios");
        for (response, key, label) in [
            (copy, Key::C, "Copy"),
            (insert, Key::V, "Paste at cursor"),
            (cut, Key::X, "Cut"),
            (duplicate, Key::D, "Duplicate"),
            (delete, Key::Delete, "Delete"),
        ] {
            let modifiers = if key == Key::Delete {
                Modifiers::NONE
            } else {
                Modifiers::COMMAND
            };
            if keyboard {
                let default = crate::shortcuts_ui::spelling(key, modifiers);
                let shortcut = self.options.shortcuts.get(&default).unwrap_or(&default);
                let font = egui::TextStyle::Small.resolve(ui.style());
                let painter = ui.painter_at(response.rect);
                let hint = painter.layout_no_wrap(shortcut.to_owned(), font, muted());
                let title = painter.layout_no_wrap(
                    crate::i18n::tr(label),
                    egui::TextStyle::Button.resolve(ui.style()),
                    text(),
                );
                if title.size().x + hint.size().x + 54. <= response.rect.width() {
                    painter.galley(
                        response.rect.right_center()
                            - egui::vec2(hint.size().x + 8., hint.size().y * 0.5),
                        hint,
                        egui::Color32::WHITE,
                    );
                }
            }
            if response.clicked() {
                self.default_tool_key(key, modifiers);
            }
        }
    }

    pub(crate) fn paste_actions(&mut self, ui: &mut egui::Ui) {
        let available = self.tools.clipboard.is_some();
        for (key, original) in [("Paste at cursor", false), ("Paste at original time", true)] {
            if rows::enabled_row(ui, key, available).clicked() {
                self.paste_selection(false, original);
            }
        }
        ui.separator();
        self.mirror_controls(ui, "editor.paste.mirror");
        let enabled = available && !self.tools.mirror_options().is_empty();
        if rows::enabled_row(ui, "Paste mirrored", enabled).clicked() {
            self.paste_selection(true, false);
        }
        if rows::enabled_row(ui, "Paste mirrored at original time", enabled).clicked() {
            self.paste_selection(true, true);
        }
    }

    pub(crate) fn selection_actions(&mut self, ui: &mut egui::Ui) {
        for (label, scope) in [
            ("Select all notes", Scope::Notes),
            ("Select all events", Scope::Events),
            ("Select notes and events", Scope::Both),
        ] {
            if rows::row(ui, label).clicked() {
                self.select_scope(scope, false);
            }
        }
        let [invert, clear] = rows::pair(
            ui,
            ("Invert", true),
            ("Deselect", self.selected_object_count() > 0),
        );
        if invert
            .on_hover_text(crate::i18n::tr("Invert selection"))
            .clicked()
        {
            self.select_scope(self.tools.scope, true);
        }
        if clear
            .on_hover_text(crate::i18n::tr("Clear selection"))
            .clicked()
        {
            self.request_editor_action(phistudio_sdk::EditorAction::ClearSelection);
        }
    }
    pub(crate) fn selection_properties(&mut self, ui: &mut egui::Ui) {
        self.plugin_context_menu(ui, phistudio_sdk::ContextTarget::Selection);
        if !self.selection().notes.is_empty() && crate::theme::rows::row(ui, "Hitsounds…").clicked()
        {
            self.open_sounds();
        }

        let selected = self.selection();
        self.quick_edits(ui);
        ui.vertical(|ui| {
            if rows::caption_button(
                ui,
                "Mirror X around 0",
                self.shortcut_hint("Mirror X around 0"),
                !selected.is_empty(),
                false,
                ui.available_width(),
            )
            .clicked()
            {
                self.request_editor_action(phistudio_sdk::EditorAction::MirrorX);
            }
            if crate::theme::rows::row(ui, "Reverse time").clicked() {
                self.request_editor_action(phistudio_sdk::EditorAction::ReverseTime);
            }
            if crate::theme::rows::row(ui, "Quantize").clicked() {
                self.request_editor_action(phistudio_sdk::EditorAction::Quantize);
            }
        });
        if rows::link(ui, "Transform / arrange").clicked() {
            self.open_panel(Panel::Tools);
            self.tools.page = Page::Transform;
        }
        if !selected.events.is_empty() {
            self.batch_custom_easing_button(ui, true);
        }
        ui.small(crate::i18n::tr(
            "Tap to add or remove objects. Shift or Ctrl also works on desktop.",
        ));
    }
}
