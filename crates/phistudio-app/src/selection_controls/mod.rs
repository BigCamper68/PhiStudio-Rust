//! Selection handles use the same pointer capture and cancellation as ordinary grid edits.
mod gestures;
mod layout;
use crate::{
    grid_input::{Gesture, Grid},
    selection_scaling::Anchor,
    workbench::{Tool, Workbench},
};
use egui::{Pos2, Rect, pos2, vec2};
pub(crate) use gestures::{Drag, Scale, begin, key};
pub(crate) use layout::paint;
use phistudio_core::{
    Beat, EventId, LineEvent,
    tools::{AxisKey, BatchChange, Selection},
};
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct Axes {
    visible: bool,
    values: BTreeMap<AxisKey, f64>,
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    MoveNotes,
    ScaleNotes,
    Lines,
    MoveEvents,
    End,
    Start,
    Values,
    Axis(AxisKey),
}

fn enabled(app: &Workbench, grid: Grid) -> bool {
    grid.placement.is_none()
        && app.options.selection_handles
        && !app.editor.read_only()
        && !app.plugin_tool_active()
        && !app.advanced.right_mode.dedicated()
        && !app.noise_note_picker_active()
        && matches!(app.timeline.tool, Tool::Select | Tool::BoxSelect)
}

#[cfg(test)]
pub(crate) use layout::positions;

impl Axes {
    pub(crate) fn settings(&mut self, ui: &mut egui::Ui, selection: &Selection) {
        if selection.events.is_empty() {
            return;
        }
        crate::theme::checkbox(ui, &mut self.visible, crate::i18n::tr("Event scaling axes"));
        if !self.visible {
            return;
        }
        let form = crate::form::Form::new(ui, &["Move X", "Move Y", "Rotate", "Alpha", "Speed"]);
        let mut previous = None;
        // The normalized selection is sorted by line, layer, kind and source index.
        for id in &selection.events {
            let key = (id.line, id.layer, id.kind);
            if previous == Some(key) {
                continue;
            }
            if previous.is_none_or(|(line, layer, _)| (line, layer) != (id.line, id.layer)) {
                ui.label(format!(
                    "L{} · {} {}",
                    id.line,
                    crate::i18n::tr("Layer"),
                    id.layer
                ));
            }
            previous = Some(key);
            ui.push_id((id.line, id.layer, id.kind.key()), |ui| {
                form.field(ui, id.kind.label(), |ui| {
                    let (lo, hi) = id.kind.range();
                    ui.add(
                        crate::numeric::Value::field(self.values.entry(key).or_default())
                            .range(lo..=hi)
                            .speed(0.1)
                            .max_decimals(5),
                    )
                });
            });
        }
    }
}
