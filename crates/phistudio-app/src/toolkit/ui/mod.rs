//! VUI-1. Reference implementation for page selectors and resizable panel content.
mod events;
mod generators;
mod selection;
mod transform;
use super::*;
use crate::scroll::TouchCombo as _;
use std::fmt::Debug;

pub(crate) fn choice<T: Copy + PartialEq + Debug>(
    ui: &mut egui::Ui,
    id: &str,
    value: &mut T,
    options: &[(T, &str)],
) {
    egui::ComboBox::from_id_source(id)
        .width(ui.available_width().min(300.))
        .selected_text(crate::theme::rows::combo(
            ui,
            crate::i18n::tr(
                options
                    .iter()
                    .find(|o| o.0 == *value)
                    .map_or("Choose", |o| o.1),
            ),
        ))
        .touch_show_ui(ui, |ui| {
            for (option, label) in options {
                ui.selectable_value(value, *option, crate::i18n::tr(*label));
            }
        });
}
fn beat_position(ui: &mut egui::Ui, label: &str, value: &mut String, cursor: f64) {
    ui.vertical(|ui| {
        ui.label(crate::i18n::tr(label));
        crate::beat_input::sized(ui, value, cursor, 130.);
    });
}
fn beat_field(ui: &mut egui::Ui, label: &str, value: &mut String) {
    ui.vertical(|ui| {
        ui.label(crate::i18n::tr(label));
        ui.add(egui::TextEdit::singleline(value).desired_width(130.));
    });
}
fn number(ui: &mut egui::Ui, label: &str, value: &mut f64) {
    ui.vertical(|ui| {
        ui.label(crate::i18n::tr(label));
        ui.add(crate::numeric::Value::new(value).speed(1.).max_decimals(5));
    });
}
fn easing(ui: &mut egui::Ui, value: &mut i32) {
    ui.vertical(|ui| {
        ui.label(crate::i18n::tr("Easing"));
        egui::ComboBox::from_id_source("tool-easing")
            .width(ui.available_width().min(300.))
            .selected_text(crate::theme::rows::combo(
                ui,
                crate::i18n::tr(crate::authoring_ui::EASINGS[(*value - 1).clamp(0, 28) as usize]),
            ))
            .touch_show_ui(ui, |ui| {
                for (i, label) in crate::authoring_ui::EASINGS.iter().enumerate() {
                    ui.selectable_value(
                        value,
                        i as i32 + 1,
                        format!("{} · {}", i + 1, crate::i18n::tr(label)),
                    );
                }
            });
    });
}
const KINDS: [(NoteKind, &str); 4] = [
    (NoteKind::Tap, "Tap"),
    (NoteKind::Hold, "Hold"),
    (NoteKind::Flick, "Flick"),
    (NoteKind::Drag, "Drag"),
];
impl Workbench {
    pub(crate) fn tools_content(&mut self, ui: &mut egui::Ui) {
        self.plugin_context_menu(ui, phistudio_sdk::ContextTarget::Timeline);
        let story = crate::story_grid::active(self)
            && (self.tools.scope == Scope::Events || !self.story_selection().is_empty());
        if self.tools.nav_context != Some(story) {
            if story && !matches!(self.tools.page, Page::Configurations | Page::Clipboard) {
                self.tools.page = Page::Story;
            } else if !story && self.tools.page == Page::Story {
                self.tools.page = Page::Selection;
            }
            self.tools.nav_context = Some(story);
        }

        self.ui_region(ui, "editor.tools", |app, ui, id| match id {
            "editor.tools.selector" => {
                let pages = [
                    ("editor.tools.pages.selection", Page::Selection, "Selection"),
                    (
                        "editor.tools.pages.transform",
                        Page::Transform,
                        "Transform / arrange",
                    ),
                    ("editor.tools.pages.values", Page::Values, "Batch values"),
                    ("editor.tools.pages.notes", Page::Notes, "Note generator"),
                    ("editor.tools.pages.events", Page::Events, "Event tools"),
                    (
                        "editor.tools.pages.motion",
                        Page::Motion,
                        "Motion generator",
                    ),
                    (
                        "editor.tools.pages.text",
                        Page::Text,
                        "Text from notes / lines",
                    ),
                    (
                        "editor.tools.pages.configurations",
                        Page::Configurations,
                        "Tool configurations",
                    ),
                    (
                        "editor.tools.pages.clipboard",
                        Page::Clipboard,
                        "Clipboard history",
                    ),
                    ("editor.tools.pages.story", Page::Story, "Storyboard tools"),
                ];
                let selected = pages
                    .iter()
                    .find(|p| p.1 == app.tools.page)
                    .map(|p| app.ui_section_title(p.0, p.2))
                    .unwrap_or_default();
                egui::ComboBox::from_id_source("tools-page")
                    .width(ui.available_width().min(300.))
                    .selected_text(crate::theme::rows::combo(ui, selected))
                    .touch_show_ui(ui, |ui| {
                        app.ui_region(ui, "editor.tools.pages", |app, ui, id| {
                            if let Some((_, page, label)) = pages.iter().find(|p| p.0 == id) {
                                let title = app.ui_section_title(id, label);
                                ui.selectable_value(&mut app.tools.page, *page, title);
                            }
                        });
                    });
            }
            "editor.tools.plugins" => app.plugin_tools(ui),
            "editor.tools.body" => app.tools_page_body(ui),
            _ => {}
        });
    }
    fn tools_page_body(&mut self, ui: &mut egui::Ui) {
        if !matches!(self.tools.page, Page::Configurations | Page::Clipboard) {
            self.tools.last_page = self.tools.page;
        }
        if !matches!(
            self.tools.page,
            Page::Configurations | Page::Clipboard | Page::Motion
        ) {
            self.quick_edits(ui);
            if rows::link(ui, "Edit").clicked() {
                self.open_panel(crate::workbench::Panel::Edit);
            }
        }
        ui.separator();
        ui.push_id(self.tools.page as u8, |ui| {
            match self.tools.page {
                Page::Selection => self.selection_tools_ui(ui),
                Page::Transform => self.transform_tools_ui(ui),
                Page::Values => self.value_tools_ui(ui),
                Page::Notes => self.note_generator_ui(ui),
                Page::Events => self.event_tools_ui(ui),
                Page::Motion => self.motion_generator_ui(ui),
                Page::Text => self.text_composition_ui(ui),
                Page::Configurations => self.tool_presets_ui(ui),
                Page::Clipboard => self.clipboard_history_ui(ui),
                Page::Story => self.story_tools_ui(ui),
            }
            if let Some(error) = &self.error {
                ui.separator();
                ui.colored_label(flick(), crate::i18n::tr(error));
            }
        });
    }
}
fn pattern_preview(ui: &mut egui::Ui, notes: &[phistudio_core::Note]) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 80.), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3., base());
    let Some(first) = notes.first() else {
        return;
    };
    let last = notes.last().unwrap();
    let lo = notes.iter().map(|n| n.x).fold(-675., f64::min);
    let hi = notes.iter().map(|n| n.x).fold(675., f64::max);
    let start = first.start_time.as_f64();
    let duration = (last.start_time.as_f64() - start).max(0.01);
    for note in notes.iter().step_by((notes.len() / 180).max(1)) {
        let x = rect.left() + 8. + ((note.x - lo) / (hi - lo)) as f32 * (rect.width() - 16.);
        let y = rect.bottom()
            - 6.
            - ((note.start_time.as_f64() - start) / duration) as f32 * (rect.height() - 12.);
        p.circle_filled(egui::pos2(x, y), 2., accent());
    }
}
