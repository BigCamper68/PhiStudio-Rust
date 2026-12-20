//! Legacy UI. Preserve the free-flow layout requested by existing SDK widgets.
//! Use the VUI-1 renderer in `vui.rs` for new action rows and page selectors.
use super::Labels;
use egui::Ui;
use phistudio_sdk::UiTab;
use std::ops::RangeInclusive;

pub(super) fn flow(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    ui.horizontal_wrapped(contents);
}

pub(super) fn tab_bar(
    ui: &mut Ui,
    selected: &mut String,
    tabs: &[UiTab],
    labels: Labels<'_>,
) -> bool {
    let mut changed = false;
    flow(ui, |ui| {
        for tab in tabs {
            if ui
                .selectable_label(selected == &tab.id, labels.tr(&tab.title))
                .clicked()
                && selected != &tab.id
            {
                *selected = tab.id.clone();
                changed = true;
            }
        }
    });
    changed
}

pub(super) fn number(
    ui: &mut Ui,
    text: String,
    value: &mut f64,
    range: RangeInclusive<f64>,
) -> bool {
    let mut changed = false;
    flow(ui, |ui| {
        ui.label(text);
        changed = ui
            .add(
                crate::numeric::Value::new(value)
                    .clamp_range(range)
                    .speed(0.1)
                    .max_decimals(6),
            )
            .changed();
    });
    changed
}
