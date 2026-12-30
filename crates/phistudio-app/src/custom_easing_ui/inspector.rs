//! Point selection, tangent modes and coordinate editing share the graph's draft.
use super::*;
use crate::{
    i18n::{format, tr},
    numeric::Value,
    scroll::{TouchCombo, TouchScroll as _},
    theme::{self, rows},
};
use egui::{RichText, Ui};

pub(super) fn show(ui: &mut Ui, state: &mut State, height: f32, show_actions: bool) {
    let mut scroll = egui::ScrollArea::vertical()
        .id_salt("custom-easing-point-details")
        .min_scrolled_height(0.)
        .min_scrolled_width(0.)
        .max_height(height);
    // Keep the list in place during multi-select. A single pick reveals the fields.
    if std::mem::take(&mut state.reveal_point) {
        scroll = scroll.vertical_scroll_offset(0.);
    }
    let list = scroll.touch_show_y(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.;
        let index = state.active_index();
        let selected = state.draft.selected.len();
        let short = height < 145.;
        if show_actions && short {
            actions(ui, state);
        }
        if let Some(i) = index {
            ui.horizontal(|ui| {
                let tag = if selected > 1 {
                    format!("{} ×{selected}", tr("Selected"))
                } else {
                    format!("{}  #{}", tr("Point details"), i + 1)
                };
                ui.add(egui::Label::new(RichText::new(tag).strong()).truncate());
            });
            ui.push_id(("point", i), |ui| fields(ui, state, i));
        } else {
            ui.label(tr("Select a point to edit its position and handles."));
        }
        if show_actions && !short {
            actions(ui, state);
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.strong(format(
                "Points: {0}",
                &[state.draft.curve.nodes.len().to_string()],
            ));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.small("X   /   Y");
            });
        });
        let last = state.draft.curve.nodes.len() - 1;
        let mut clicked = None;
        for (i, node) in state.draft.curve.nodes.iter().enumerate() {
            let selected = state.draft.selected.contains(&i);
            let tag = if i == 0 || i == last {
                tr("Fixed")
            } else {
                format!("#{}", i + 1)
            };
            let color = if selected {
                theme::accent()
            } else {
                theme::caption()
            };
            let label = format!("{:.3}   /   {:.3}", node.x, node.y);
            let button = egui::Button::selectable(
                selected,
                (
                    RichText::new(tag).color(color),
                    egui::Atom::grow(),
                    RichText::new(label).monospace(),
                ),
            )
            .truncate();
            let response = ui.add_sized([ui.available_width(), 32.], button);
            if response.clicked() {
                clicked = Some(i);
            }
        }
        if let Some(i) = clicked {
            state.finish_numeric();
            state.select_point(i, ui.input(|s| s.modifiers.shift));
            state.tool = Tool::Edit;
            let p = state.draft.curve.nodes[i].point();
            for (axis, value) in p.into_iter().enumerate() {
                let lo = state.view.lo[axis];
                let span = state.view.span[axis];
                if !(lo..=lo + span).contains(&value) {
                    state.view.lo[axis] = value - span * 0.5;
                }
            }
        }
    });
    ui.ctx().data_mut(|d| {
        d.insert_temp(
            egui::Id::unique("custom-easing-point-viewport"),
            list.inner_rect,
        )
    });
}

fn actions(ui: &mut Ui, state: &mut State) {
    let enabled = state.removable();
    if rows::enabled_row(ui, "Delete point", enabled).clicked() {
        state.delete();
    }
    theme::checkbox(ui, &mut state.multiple, tr("Multiple selection"));
}

fn coordinates(
    ui: &mut Ui,
    key: &str,
    color: egui::Color32,
    point: &mut [f64; 2],
    enabled: bool,
) -> bool {
    let mut changed = false;
    ui.push_id(key, |ui| {
        ui.colored_label(color, tr(key));
        ui.columns(2, |cols| {
            for ((ui, axis), value) in cols.iter_mut().zip(["X", "Y"]).zip(point) {
                ui.horizontal(|ui| {
                    ui.colored_label(theme::caption(), axis);
                    let response =
                        ui.add_enabled(enabled, Value::field(value).speed(0.002).max_decimals(6));
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(
                            egui::Id::unique(("custom-easing-field", key, axis)),
                            response.rect,
                        )
                    });
                    changed |= response.changed();
                });
            }
        });
    });
    changed
}

fn fields(ui: &mut Ui, state: &mut State, index: usize) {
    let Some(node) = state.draft.curve.nodes.get(index) else {
        return;
    };
    let node_mode = node.mode;
    let mut mode = node_mode;
    let mut point = node.point();
    let mut next = None;
    TouchCombo::from_id_salt("custom-easing-mode")
        .width(ui.available_width())
        .selected_text(rows::combo(ui, tr(mode.label())))
        .touch_show_ui(ui, |ui| {
            for value in Mode::ALL {
                ui.selectable_value(&mut mode, value, tr(value.label()));
            }
        });
    let enabled = index != 0 && index + 1 < state.draft.curve.nodes.len();
    if coordinates(ui, "Position", theme::accent(), &mut point, enabled) {
        next = Some(state.draft.curve.move_nodes(
            &state.indices(),
            point[0] - node.x,
            point[1] - node.y,
        ));
    }
    if state.draft.selected.len() == 1
        && let Ok(material) = state.draft.curve.materialized()
    {
        let n = &material.nodes[index];
        for (outgoing, handle, label) in [
            (false, n.incoming, "Incoming handle"),
            (true, n.outgoing, "Outgoing handle"),
        ] {
            if let Some(mut handle) = handle
                && coordinates(ui, label, graph::handle_color(outgoing), &mut handle, true)
            {
                next = Some(
                    state
                        .draft
                        .curve
                        .move_handle(index, outgoing, handle, false),
                );
            }
        }
    }
    if let Some(result) = next {
        match result {
            Ok(curve) if curve != state.draft.curve => {
                state
                    .numeric_before
                    .get_or_insert_with(|| state.draft.clone());
                state.draft.curve = curve;
            }
            Err(error) => state.error = Some(error.to_string()),
            _ => {}
        }
    }
    if !ui.input(|i| i.pointer.any_down()) {
        state.finish_numeric();
    }
    if mode != node_mode {
        state.finish_numeric();
        state.set_mode(mode);
    }
}
