//! Shared by the docked point editor and the long-press window.
use super::*;
use crate::{
    form::Form,
    i18n::{format, tr},
    numeric::Value,
    scroll::{TouchCombo, TouchScroll as _},
    theme::{self, rows},
};
use egui::{RichText, Ui};

pub(super) fn docked(ui: &mut Ui, state: &mut State, cursor: f64, height: f32) {
    // The long-press window can be open alongside the dock. Only one panel should edit the draft.
    ui.add_enabled_ui(state.context.is_none(), |ui| {
        show(ui, state, cursor, height)
    });
}

pub(super) fn show(ui: &mut Ui, state: &mut State, cursor: f64, height: f32) {
    let width = ui.available_width();
    let top = ui.cursor().min.y;
    ui.horizontal(|ui| {
        let tab = (width - ui.spacing().item_spacing.x) * 0.5;
        for (view, key) in [(false, "Point details"), (true, "Graph view")] {
            if theme::tab(ui, tr(key), tab, state.view_settings == view).clicked() {
                state.view_settings = view;
            }
        }
    });
    let remaining = (height - (ui.cursor().min.y - top)).max(1.);
    egui::ScrollArea::vertical()
        .id_salt(("curve-panel", state.view_settings))
        .min_scrolled_height(0.)
        .max_height(remaining)
        .touch_show_y(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.;
            ui.add_enabled_ui(!state.commit_pending && state.pointer.is_none(), |ui| {
                layer(ui, state);
            });
            ui.separator();
            if state.view_settings {
                graph_settings(ui, state, cursor);
            } else {
                point_settings(ui, state, cursor);
            }
            ui.separator();
            egui::CollapsingHeader::new(tr("Help")).show(ui, |ui| {
                ui.label(tr("Speed events belong to the judge line and affect all its notes."));
                ui.label(tr("Drag empty space to pan. Pinch to zoom distance; spread horizontally to zoom time. Drag the white playhead to seek. Drag the bottom range handles to set playback bounds."));
            });
        });
}

fn layer(ui: &mut Ui, state: &mut State) {
    let old = state.layer;
    Form::new(ui, &["Layer", "Distance", "Beat"]).field(ui, "Layer", |ui| {
        TouchCombo::from_id_salt("speed-curve-layer")
            .width(ui.available_width())
            .selected_text(state.layer.to_string())
            .touch_show_ui(ui, |ui| {
                for layer in 0..4 {
                    ui.selectable_value(&mut state.layer, layer, layer.to_string());
                }
            });
    });
    if old != state.layer {
        state.selected = None;
        if let Some(source) = &state.source {
            super::ui::expand_nonlinear_range(source, state.layer, &mut state.range);
            state.range_text = state.range.map(|b| b.to_string());
        }
        state.load();
    }
}

fn point_settings(ui: &mut Ui, state: &mut State, cursor: f64) {
    if let Some(index) = state.selected.filter(|i| *i < state.points.len()) {
        ui.push_id(("curve-point", index), |ui| {
            ui.add_enabled_ui(!state.busy() && state.pointer.is_none(), |ui| {
                edit_point(ui, state, index, cursor)
            });
        });
        ui.separator();
    } else {
        ui.label(tr(
            "Select a point. Add or delete points with the graph tools.",
        ));
    }
    let mut select = None;
    ui.add_enabled_ui(!state.busy(), |ui| {
        ui.horizontal(|ui| {
            ui.strong(format("Points: {0}", &[state.points.len().to_string()]));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.small(format!("{}  /  {}", tr("Beat"), tr("Distance")));
            });
        });
        for (i, p) in state.points.iter().enumerate() {
            let color = if p.fixed {
                theme::muted()
            } else {
                theme::accent()
            };
            let tag = if p.fixed {
                tr("Fixed")
            } else {
                format!("#{}", i + 1)
            };
            let label = format!("{}   /   {:.2}", p.beat, p.distance);
            let button = egui::Button::selectable(
                state.selected == Some(i),
                (RichText::new(tag).color(color), egui::Atom::grow(), label),
            )
            .truncate();
            if ui.add_sized([ui.available_width(), 32.], button).clicked() {
                select = Some(i);
            }
        }
    });
    if let Some(index) = select {
        let p = &state.points[index];
        let beat = p.beat.as_f64();
        if beat < state.start || beat > state.start + state.span {
            state.start = beat - state.span * 0.5;
            state.start = state.start.clamp(
                state.range[0].as_f64(),
                (state.range[1].as_f64() - state.span).max(state.range[0].as_f64()),
            );
        }
        if p.distance.abs() > state.limit {
            state.limit = p.distance.abs() * 1.15;
        }
        state.selected = Some(index);
        state.mode = Mode::Edit;
        ui.scroll_to_rect(ui.min_rect(), Some(egui::Align::Min));
    }
}

fn edit_point(ui: &mut Ui, state: &mut State, index: usize, cursor: f64) {
    let original = state.points[index].clone();
    let mut value = original.clone();
    let form = Form::new(ui, &["Layer", "Distance", "Beat"]);
    let mut beat = value.beat.as_f64();
    let r = form.field(ui, "Beat", |ui| {
        ui.add_enabled(
            !value.fixed,
            Value::field(&mut beat).speed(0.25).max_decimals(6),
        )
    });
    let filled = crate::beat_input::position(ui, &r, cursor);
    if !value.fixed
        && (filled.is_some() || r.changed())
        && let Ok(beat) = Beat::from_grid(filled.unwrap_or(beat), 1920)
        && (index == 0 || beat > state.points[index - 1].beat)
        && state.points.get(index + 1).is_none_or(|p| beat < p.beat)
    {
        value.beat = beat;
    }
    let mut commit = filled.is_some() || r.drag_stopped() || r.lost_focus();
    let r = form.field(ui, "Distance", |ui| {
        ui.add_enabled(
            !value.fixed,
            Value::field(&mut value.distance)
                .speed(5.)
                .range(-1e9..=1e9)
                .max_decimals(3),
        )
    });
    commit |= r.drag_stopped() || r.lost_focus();
    let enabled = index + 1 < state.points.len()
        && state.source.as_ref().is_none_or(|s| {
            s.note.kind != phistudio_core::NoteKind::Hold || value.beat < s.note.start_time
        });
    ui.add_enabled_ui(enabled, |ui| {
        ui.label(RichText::new(tr("Outgoing distance easing")).color(theme::caption()));
        let label = value
            .easing
            .and_then(|e| crate::authoring_ui::EASINGS.get((e - 1) as usize))
            .map_or_else(|| tr("Original curve"), tr);
        TouchCombo::from_id_salt("speed-distance-easing")
            .width(ui.available_width())
            .selected_text(rows::combo(ui, label))
            .touch_show_list(ui, crate::authoring_ui::EASING_LIST_WIDTH, |ui| {
                ui.selectable_value(&mut value.easing, None, tr("Original curve"));
                let mut id = value.easing.unwrap_or_default();
                crate::authoring_ui::easing_options(ui, &mut id, true);
                value.easing = (id != 0).then_some(id);
            });
    });
    if let Some(profile) = state.preview.as_ref().or(state.profile.as_deref())
        && let Some((_, total, layer)) = profile.speeds.iter().find(|p| p.0 == value.beat)
    {
        ui.columns(2, |cols| {
            for (ui, (key, speed)) in cols
                .iter_mut()
                .zip([("Line speed", total), ("Layer speed", layer)])
            {
                ui.small(tr(key));
                ui.label(
                    RichText::new(format!("{speed:.3}"))
                        .monospace()
                        .color(theme::accent()),
                );
            }
        });
    }
    if rows::enabled_row(ui, "Delete point", !value.fixed).clicked() {
        state.delete_selected();
        return;
    }
    if !ui.is_enabled() {
        return;
    }
    commit |= original.easing != value.easing;
    if original != value {
        if state.drag.is_none() {
            state.drag = Some(state.points.clone());
        }
        state.points[index] = value;
        if !commit {
            state.request_fit(false);
        }
    }
    if commit && state.pointer.is_none() && state.drag.take().is_some() {
        state.request_fit(true);
    }
}

fn graph_settings(ui: &mut Ui, state: &mut State, cursor: f64) {
    theme::checkbox(ui, &mut state.snap, tr("Snap distance"));
    let form = Form::new(ui, &["Distance step", "Distance range"]);
    ui.add_enabled_ui(state.snap, |ui| {
        form.field(ui, "Distance step", |ui| {
            ui.add(
                Value::field(&mut state.snap_step)
                    .speed(1.)
                    .range(0.001..=1e6),
            )
        });
    });
    form.field(ui, "Distance range", |ui| {
        ui.add(Value::field(&mut state.limit).speed(50.).range(1. ..=1e9))
    });
    ui.separator();
    let low = state.range[0].as_f64();
    let high = state.range[1].as_f64();
    let span = high - low;
    ui.horizontal(|ui| {
        ui.label(tr("Time range"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for (key, factor, enabled) in [
                ("+", 1. / 1.5, state.span > 0.05),
                ("−", 1.5, state.span < span),
            ] {
                if theme::ButtonKind::Secondary
                    .sized(ui, key, egui::vec2(38., 32.), enabled)
                    .clicked()
                {
                    let center = state.start + state.span * 0.5;
                    state.span = (state.span * factor).clamp(0.05_f64.min(span), span);
                    state.start =
                        (center - state.span * 0.5).clamp(low, (high - state.span).max(low));
                    state.clamp_view();
                }
            }
        });
    });
    ui.small(tr("Pan graph"));
    ui.spacing_mut().slider_width = ui.available_width();
    let end = (high - state.span).max(low);
    let mut pan = state.start;
    if ui
        .add_enabled(
            end > low,
            egui::Slider::new(&mut pan, low..=end).show_value(false),
        )
        .changed()
    {
        state.start = pan;
        state.clamp_view();
    }
    ui.separator();
    ui.strong(tr("Work range"));
    ui.columns(2, |cols| {
        for ((ui, text), key) in cols
            .iter_mut()
            .zip(&mut state.range_text)
            .zip(["Start beat", "End beat"])
        {
            ui.small(tr(key));
            crate::beat_input::sized(ui, text, cursor, ui.available_width());
        }
    });
    let (ready, available) = (!state.commit_pending, state.source.is_some());
    let [load, reload] = rows::pair(ui, ("Load range", ready && available), ("Reload", ready));
    if load.clicked() {
        match (
            state.range_text[0].parse::<Beat>(),
            state.range_text[1].parse::<Beat>(),
        ) {
            (Ok(a), Ok(b)) if a >= Beat::ZERO && b > a => {
                state.range = [a, b];
                state.play_range = [a, b];
                state.fit_view = true;
                state.selected = None;
                state.load();
            }
            _ => state.error = Some("Choose an ordered, nonnegative work range".into()),
        }
    }
    if reload.clicked() {
        if available {
            state.load();
        } else {
            state.target = None;
        }
    }
}
