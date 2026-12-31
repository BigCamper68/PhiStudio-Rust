//! Selection handles use the same pointer capture and cancellation as ordinary grid edits.
mod motion;
mod settings;
mod visual;
pub(crate) use motion::{PositionDrag, active, preview_line, released, tick};
use phistudio_core::handles::{Anchor, HandleStyle, Handles};
pub(crate) use settings::{button, window};
mod gestures;
mod layout;
use crate::{
    grid_input::{Gesture, Grid},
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
    pending: Option<PositionDrag>,
    pub(super) previous_pointer: Option<Pos2>,
    pub open: bool,
    page: usize,
    name: String,
    last_input: f64,
    last_selection: Selection,
    appeared: f64,
    pub(crate) clock: f64,
    returns: [Option<ReturnMotion>; 2],
    values: BTreeMap<AxisKey, f64>,
}

const RETURN_SECONDS: f64 = 0.18;

struct ReturnMotion {
    start: Option<f64>,
    from: Pos2,
    action: Action,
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
    Position(bool),
}

fn enabled(app: &Workbench, grid: Grid) -> bool {
    grid.placement.is_none()
        && app.options.selection_handles
        && !app.editor.read_only()
        && !app.plugin_tool_active()
        && !app.advanced.right_mode.dedicated()
        && !app.noise_note_picker_active()
        && (app.options.handles.general.playback
            || !app.transport.playing
            || app.timeline.drag.is_some())
        && match app.timeline.tool {
            Tool::Select => app.options.handles.general.select,
            Tool::BoxSelect => app.options.handles.general.box_select,
            _ => false,
        }
}

#[cfg(test)]
pub(crate) use layout::positions;

impl Axes {
    pub(crate) fn settings(&mut self, ui: &mut egui::Ui, selection: &Selection) {
        if selection.events.is_empty() {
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
