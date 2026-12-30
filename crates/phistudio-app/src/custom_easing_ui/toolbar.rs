//! Tools stay outside the scrolling point inspector.
use super::*;
use crate::{
    i18n::tr,
    theme::{self, curve::tool},
};
use egui::{Ui, vec2};

pub(super) fn caption_width(ui: &Ui, key: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(
            tr(key),
            egui::TextStyle::Button.resolve(ui.style()),
            theme::text(),
        )
        .size()
        .x
        .ceil()
        + 24.
}

/// Return whether the preview controls fit into the top row of a short window.
pub(super) fn show(ui: &mut Ui, state: &mut State, compact: bool, quick_actions: bool) -> bool {
    let width = ui.available_width();
    let gap = if width < 336. { 2. } else { 5. };
    let pan = width >= 7. * 32. + 6. * gap;
    let n = if quick_actions {
        9.
    } else if pan {
        7.
    } else {
        6.
    };
    let mut extra = (width - n * 32. - (n - 1.) * gap - 1.).max(0.);
    let inline_preview = ui.available_height() < 180. && extra >= 32. + gap;
    let mut scrub_width = 0.;
    if inline_preview {
        extra -= 32. + gap;
        if extra >= 96. + gap {
            scrub_width = (extra - gap).min(200.);
            extra -= scrub_width + gap;
        }
    }
    let labels = [
        "Select",
        "Add point",
        "Pan",
        "Fit graph",
        "Multiple selection",
        "Delete point",
    ];
    let mut widths = labels.map(|key| caption_width(ui, key) + 14.);
    for group in [0..3, 3..4, 4..6] {
        if group.start == 4 && !quick_actions {
            break;
        }
        let sum = widths[group.clone()].iter().sum::<f32>() - 32. * group.len() as f32;
        if extra >= sum {
            extra -= sum;
        } else {
            widths[group].fill(32.);
        }
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (i, mode) in [Tool::Edit, Tool::Add, Tool::Pan].into_iter().enumerate() {
            // Panning empty space is also available in Select.
            if mode == Tool::Pan && !pan {
                continue;
            }
            let key = labels[i];
            let response = tool(ui, key, widths[i], state.tool == mode);
            ui.ctx().data_mut(|d| {
                d.insert_temp(egui::Id::unique(("custom-easing-tool", key)), response.rect)
            });
            if response.clicked() {
                state.finish_numeric();
                state.tool = mode;
                if compact {
                    state.details = false;
                }
            }
        }
        if tool(ui, labels[3], widths[3], false).clicked() {
            state.view = graph::Bounds::fit(&state.draft.curve);
            if compact {
                state.details = false;
            }
        }
        if quick_actions {
            if tool(ui, labels[4], widths[4], state.multiple).clicked() {
                state.multiple = !state.multiple;
                state.tool = Tool::Edit;
                if compact {
                    state.details = false;
                }
            }
            if ui
                .add_enabled(state.removable(), |ui: &mut Ui| {
                    tool(ui, labels[5], widths[5], false)
                })
                .clicked()
            {
                state.delete();
            }
        }
        ui.add_space(extra);
        if inline_preview {
            play(ui, state);
            if scrub_width > 0. {
                scrub(ui, state, scrub_width);
            }
        }
        if theme::history_button(ui, false, !state.undo.is_empty()).clicked() {
            state.history(false);
        }
        if theme::history_button(ui, true, !state.redo.is_empty()).clicked() {
            state.history(true);
        }
        let active = if compact {
            state.details
        } else {
            !state.inspector_hidden
        };
        let toggle = theme::Action::Sidebar.button(ui, vec2(32., 32.), active, true);
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::unique("custom-easing-inspector"), toggle.rect));
        if toggle.clicked() {
            state.finish_numeric();
            if compact {
                state.details = !state.details;
            } else {
                state.inspector_hidden = !state.inspector_hidden;
            }
        }
    });
    inline_preview
}

fn play(ui: &mut Ui, state: &mut State) {
    let play = if state.animate { "Pause" } else { "Play" };
    if tool(ui, play, 32., false).clicked() {
        state.animate = !state.animate;
    }
}

fn scrub(ui: &mut Ui, state: &mut State, width: f32) {
    ui.spacing_mut().slider_width = width;
    let response = ui.add(egui::Slider::new(&mut state.preview, 0. ..=1.).show_value(false));
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::unique("custom-easing-preview"), response.rect));
    if response.changed() || response.is_pointer_button_down_on() {
        state.animate = false;
    }
}

pub(super) fn preview(ui: &mut Ui, state: &mut State) {
    let width = ui.available_width();
    ui.horizontal(|ui| {
        play(ui, state);
        if width > 300. {
            ui.label(tr("Preview"));
        }
        let readout = if width >= 360. { 150. } else { 50. };
        scrub(
            ui,
            state,
            (ui.available_width() - readout - ui.spacing().item_spacing.x).max(28.),
        );
        let label = if width >= 360.
            && let Ok(curve) = state.draft.curve.geometry()
        {
            format!(
                "X {:.3}   Y {:.3}",
                state.preview,
                curve.sample(state.preview)
            )
        } else {
            format!("{:.0}%", state.preview * 100.)
        };
        ui.add_sized(
            [readout, 32.],
            egui::Label::new(
                egui::RichText::new(label)
                    .monospace()
                    .color(theme::accent()),
            )
            .truncate(),
        );
    });
}
