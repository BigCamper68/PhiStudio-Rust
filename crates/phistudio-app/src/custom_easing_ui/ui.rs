use super::*;
use crate::{
    i18n::tr,
    theme::{self, ButtonKind},
};

use egui::{Align, Layout, Ui, vec2};

impl Workbench {
    pub(crate) fn custom_easing_window(&mut self, ctx: &egui::Context) {
        let blocked = self.modal_open_except_custom_easing()
            || self.show_projects
            || self.preview.fullscreen
            || self.playtest.active();
        let mut state = std::mem::take(&mut self.custom_easing);
        if !state.open {
            self.custom_easing = state;
            return;
        }
        let Some(request) = state
            .request
            .as_ref()
            .filter(|r| r.owner.stamp() == (self.session, self.editor.revision()))
        else {
            state.close();
            self.error = Some("The chart changed. Reopen custom easing before applying".into());
            self.custom_easing = state;
            return;
        };
        let batch = matches!(&request.owner, Owner::Batch(..));
        let keyframe = matches!(&request.owner, Owner::Noise(_) | Owner::Shader(..));
        let focused = ctx.input(|i| i.raw.focused);
        if blocked || state.input_canceled || !focused {
            state.cancel_gesture();
        }
        if blocked || !focused {
            state.navigation = Default::default();
        }
        let mut open = true;
        let mut cancel = false;
        let mut import = false;
        if !blocked
            && ctx.input(|i| i.key_pressed(egui::Key::Escape))
            && !ctx.egui_wants_keyboard_input()
        {
            if state.library_view {
                state.library_view = false;
                self.curve_templates.confirm = None;
            } else if state.pointer.is_some() {
                state.cancel_gesture();
            } else {
                open = false;
            }
        }
        if !blocked
            && !ctx.egui_wants_keyboard_input()
            && state.pending.is_none()
            && !state.library_view
        {
            let undo = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z));
            let redo = ctx.input_mut(|i| {
                i.consume_key(
                    egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
                    egui::Key::Z,
                ) || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y)
            });
            if redo {
                state.history(true);
            } else if undo {
                state.history(false);
            }
            if ctx
                .input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace))
            {
                state.delete();
            }
        }
        let screen = ctx.viewport_rect();
        let title = if screen.width() < 320. {
            "Curve"
        } else if screen.height() < 480. || screen.width() < 480. {
            "Custom easing"
        } else {
            "Custom easing editor"
        };
        let margin = if screen.height() < 480. {
            vec2(16., 8.)
        } else {
            vec2(24., 36.)
        };
        let maximum = (screen.size() - vec2(12., 8.)).max(vec2(1., 1.));
        let size = (screen.size() - margin).clamp(vec2(1., 1.), vec2(960., 680.));
        let position = egui::pos2(
            screen.center().x - size.x * 0.5,
            screen.top() + ((screen.height() - size.y) * 0.5).min(44.),
        );
        crate::window::Window::new(tr(title), egui::Id::unique("Custom easing editor"))
            .open(&mut open)
            .default_pos(position)
            .default_size(size)
            .resize(|r| r.min_size(vec2(268., 206.).min(size)).max_size(maximum))
            .show(ctx, |ui| {
                ui.take_available_height();
                self.plugin_context_menu(ui, phistudio_sdk::ContextTarget::CustomEasing);
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                if ui.available_height() < 210. {
                    ui.spacing_mut().item_spacing.y = 3.;
                }
                if blocked {
                    ui.disable();
                }
                let gap = ui.spacing().item_spacing.y;
                let show_error = state.error.is_some() && !state.library_view;
                let full = ui.available_size();
                let mut height = full.y - 36. - gap;
                if show_error {
                    height -= 20. + gap;
                }
                let body = vec2(full.x, height.max(1.));
                ui.allocate_ui_with_layout(body, Layout::top_down(Align::Min), |ui| {
                    ui.set_min_size(body);
                    if state.pending.is_some() {
                        ui.disable();
                    }
                    if state.library_view {
                        import = library::draw(ui, &state, &mut self.curve_templates, body.y);
                    } else {
                        workspace(ui, &mut state);
                    }
                });
                if show_error && let Some(message) = &state.error {
                    let text = tr(message);
                    ui.add_sized(
                        [full.x, 20.],
                        egui::Label::new(egui::RichText::new(&text).color(theme::flick()))
                            .truncate(),
                    )
                    .on_hover_text(text);
                }
                cancel = footer(ui, &mut state, &mut self.curve_templates, batch, keyframe);
                if state.animate && !state.library_view && state.pending.is_none() && !blocked {
                    state.preview =
                        (state.preview + f64::from(ctx.input(|i| i.stable_dt).min(0.1)) * 0.4) % 1.;
                    ctx.request_repaint();
                }
            });
        if !open || cancel {
            state.close();
        }
        let applied = if state.open && !blocked && focused {
            state.poll()
        } else {
            None
        };
        self.custom_easing = state;
        if let Some((key, edit)) = applied {
            self.apply_batch_custom_easing(key, edit);
        }
        if import {
            self.open_media_picker(crate::media::MediaKind::CurveTemplates);
        }
    }
}

fn workspace(ui: &mut Ui, state: &mut State) {
    let full = ui.available_size();
    let side = full.x >= 614. && full.y >= 160.;
    let below = !side && full.y >= 390.;
    let compact = !side && !below;
    let quick_actions = full.x >= 306.;
    let inline_preview = toolbar::show(ui, state, compact, quick_actions);
    let size = ui.available_size();
    let gap = ui.spacing().item_spacing;
    if compact && state.details {
        inspector::show(ui, state, size.y, !quick_actions);
    } else if compact || state.inspector_hidden {
        canvas(ui, state, size.y, inline_preview);
    } else if side {
        let inspector = (size.x * 0.32).round().clamp(240., 324.);
        let width = size.x - inspector - gap.x;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(width, size.y), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                canvas(ui, state, size.y, inline_preview);
            });
            ui.vertical(|ui| inspector::show(ui, state, size.y, !quick_actions));
        });
    } else {
        let plot = (size.y * 0.46).max(size.y - 400.).round();
        canvas(ui, state, plot, false);
        inspector::show(ui, state, size.y - plot - gap.y, !quick_actions);
    }
}

fn canvas(ui: &mut Ui, state: &mut State, height: f32, inline_preview: bool) {
    let preview = !inline_preview && height >= 122.;
    let reserve = if preview {
        32. + ui.spacing().item_spacing.y
    } else {
        0.
    };
    graph::canvas(ui, state, (height - reserve).max(1.));
    if preview {
        toolbar::preview(ui, state);
    }
}

fn footer(
    ui: &mut Ui,
    state: &mut State,
    library: &mut library::State,
    batch: bool,
    keyframe: bool,
) -> bool {
    let templates = state.library_view;
    let enabled = state.pending.is_none() && state.pointer.is_none() && !state.navigation.owned;
    let width = ui.available_width();
    let switch = if templates {
        "Back to curve"
    } else {
        "Templates"
    };
    let label = if state.pending.is_some() {
        "Preparing curve…"
    } else if templates {
        "Use template"
    } else if batch {
        "Apply to selection"
    } else {
        "Use curve"
    };
    let mut cancel = false;
    ui.horizontal(|ui| {
        let gap = ui.spacing().item_spacing.x;
        let mut switch_w = toolbar::caption_width(ui, switch).clamp(102., 240.);
        let mut use_w = toolbar::caption_width(ui, label).clamp(125., 245.);
        let mut cancel_w = if templates {
            0.
        } else {
            toolbar::caption_width(ui, "Cancel").max(82.) + gap
        };
        let space = width - gap - 1.;
        let total = switch_w + cancel_w + use_w;
        if total > space {
            switch_w *= space / total;
            cancel_w *= space / total;
            use_w *= space / total;
        }
        let back = ButtonKind::Secondary.sized(ui, switch, vec2(switch_w, 36.), enabled);
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::unique("custom-easing-templates"), back.rect));
        ui.add_space((space - use_w - switch_w - cancel_w).max(0.));
        if !templates {
            cancel = ButtonKind::Ghost
                .sized(ui, "Cancel", vec2(cancel_w - gap, 36.), true)
                .clicked();
        }
        let button = ButtonKind::Primary.sized(
            ui,
            label,
            vec2(use_w, 36.),
            enabled && (!templates || library.can_use()),
        );
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::unique("custom-easing-use"), button.rect));
        if !templates && !keyframe {
            button.clone().on_hover_text(tr(if batch {
                "Apply the curve to the selected events using their current endpoints."
            } else {
                "Use curve updates the inspector draft. Apply the event to save it in the chart."
            }));
        }
        if state.pending.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }
        if button.clicked() {
            if templates {
                if let Some(curve) = library.selected_curve() {
                    state.load_template(curve);
                }
            } else {
                state.prepare();
            }
        }
        if back.clicked() {
            state.finish_numeric();
            state.library_view = !templates;
            library.confirm = None;
            if state.library_view {
                library.open(&state.draft.curve);
            }
        }
    });
    cancel
}
