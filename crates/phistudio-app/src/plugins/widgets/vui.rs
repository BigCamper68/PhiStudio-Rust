//! VUI-1 plugin controls. Share the editor's width and touch rules with Tools.
use super::Labels;
use crate::{scroll::TouchCombo as _, theme::rows};
use phistudio_sdk::Widget;

pub(super) fn action_row(
    ui: &mut egui::Ui,
    children: &[Widget],
    labels: Labels<'_>,
) -> Option<String> {
    let mut hit = None;
    ui.horizontal(|ui| {
        let count = children.len().max(1) as f32;
        let width = (ui.available_width() - ui.spacing().item_spacing.x * (count - 1.)) / count;
        for child in children {
            if let Widget::Button { id, text, enabled } = child
                && rows::caption_button(ui, text, labels.tr(text), *enabled, false, width).clicked()
            {
                hit = Some(id.clone());
            }
        }
    });
    hit
}

pub(super) fn choice(
    ui: &mut egui::Ui,
    id: &str,
    text: &str,
    value: &mut String,
    options: &[(String, String)],
    labels: Labels<'_>,
) -> bool {
    let old = value.clone();
    ui.label(labels.tr(text));
    let caption = labels.tr(options
        .iter()
        .find(|(k, _)| k == value)
        .map_or(value.as_str(), |(_, s)| s.as_str()));
    let width = if ui.layout().main_dir().is_horizontal() {
        ui.spacing().combo_width
    } else {
        ui.available_width().clamp(1., 360.)
    };
    egui::ComboBox::from_id_source(id)
        .width(width)
        .selected_text(rows::combo(ui, &caption))
        .touch_show_ui(ui, |ui| {
            for (key, label) in options {
                ui.selectable_value(value, key.clone(), labels.tr(label.as_str()));
            }
        });
    *value != old
}
