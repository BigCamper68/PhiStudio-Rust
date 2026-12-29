use super::*;
use crate::{
    i18n::tr,
    scroll::{TouchCombo, TouchScroll as _},
    theme,
};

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
        } else if screen.height() < 480. {
            "Custom easing"
        } else {
            "Custom easing editor"
        };
        let max_width = (screen.width() - 24.).max(1.);
        let max_height = (screen.height() - 8.).max(1.);
        let window =
            crate::window::Window::new(tr(title), egui::Id::unique("Custom easing editor"))
                .open(&mut open)
                .default_pos(
                    screen.min + egui::vec2(8., if screen.height() < 480. { 0. } else { 32. }),
                )
                .default_width((screen.width() - 32.).clamp(1., 840.))
                .default_height((screen.height() - 16.).clamp(1., 680.))
                .resize(|r| {
                    r.min_size([120_f32.min(max_width), 100_f32.min(max_height)])
                        .max_size([max_width, max_height])
                });
        window.show(ctx, |ui| {
            ui.take_available_height();
            self.plugin_context_menu(ui,phistudio_sdk::ContextTarget::CustomEasing);
            let plot_id = ui.scope_id().with("visible-curve-plot");
            let over_plot = ctx
                .data_mut(|d| d.get_temp::<egui::Rect>(plot_id))
                .is_some_and(|rect| !state.library_view && ui.rect_contains_pointer(rect));
            let scroll = egui::ScrollArea::vertical()
                .id_salt("custom-easing-window-scroll")
                .min_scrolled_width(0.)
                .min_scrolled_height(0.)
                .scroll_source(if over_plot { egui::scroll_area::ScrollSource::NONE } else { egui::scroll_area::ScrollSource::SCROLL_BAR | egui::scroll_area::ScrollSource::MOUSE_WHEEL });
            let mut plot = None;
            let output = scroll.touch_show(ui, |ui| {
                let compact = screen.height() < 480. || ui.available_height() < 370.
                    || ui.available_width() < 320.;
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                if compact { ui.spacing_mut().item_spacing.y = 3.; }
                if blocked { ui.disable() };
                ui.add_enabled_ui(state.pending.is_none(), |ui| {
                    if state.library_view {
                        let reserve = if ui.available_width() < 520. { 122. } else { 82. };
                        let height = (ui.available_height() - reserve).max(32.);
                        import = library::draw(ui, &mut state, &mut self.curve_templates, height);
                        return;
                    }
                    toolbar(ui, &mut state, compact);
                    if compact {
                        crate::theme::rows::strip(ui,|ui| {
                            ui.selectable_value(&mut state.details, false, tr("Curve"));
                            ui.selectable_value(&mut state.details, true, tr("Point details"));
                        });
                        let reserve = if ui.available_width() < 360. { 72. } else { 40. };
                        if state.details {
                            point_actions(ui, &mut state);
                            if ui.available_width() < 360. { ui.toggle_value(&mut state.animate, tr("Preview")); }
                            details(ui, &mut state, (ui.available_height() - reserve).max(32.));
                        } else {
                            let height = (ui.available_height() - reserve).max(100.);
                            plot = graph::canvas(ui, &mut state, height);
                        }
                    } else {
                        let details_height = 112.;
                        let row = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
                        let control_rows = if ui.available_width() < 520. { 4. } else { 2. };
                        let reserve = details_height + row * control_rows + ui.spacing().item_spacing.y;
                        let height = (ui.available_height() - reserve).max(110.);
                        plot = graph::canvas(ui, &mut state, height);
                        details(ui, &mut state, details_height);
                        crate::theme::rows::strip(ui,|ui| {
                            ui.toggle_value(&mut state.animate, tr("Preview"));
                            ui.add(egui::Slider::new(&mut state.preview, 0. ..=1.).show_value(false));
                        });
                    }
                });
                if state.animate && state.pending.is_none() && !blocked {
                    state.preview = (state.preview + f64::from(ctx.input(|i| i.stable_dt).min(0.1)) * 0.4) % 1.;
                    ctx.request_repaint();
                }
                if let Some(error) = &state.error {
                    ui.colored_label(theme::flick(), tr(error));
                }
                let footer_width = ui.available_width();
                crate::theme::rows::strip(ui,|ui| {
                    let templates = state.library_view;
                    let usable = !templates || self.curve_templates.can_use();
                    let label = if templates { "Use template" } else if batch { "Apply to selection" } else { "Use curve" };
                    let button = ui.add_enabled(!blocked && usable && state.pending.is_none() && state.pointer.is_none(), egui::Button::new(tr(label)));
                    let button = if templates || keyframe {
                        button
                    } else if batch {
                        button.on_hover_text(tr("Apply the curve to the selected events using their current endpoints."))
                    } else {
                        button.on_hover_text(tr("Use curve updates the inspector draft. Apply the event to save it in the chart."))
                    };
                    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("custom-easing-use"), button.rect));
                    if button.clicked() {
                        if templates {
                            if let Some(curve) = self.curve_templates.selected_curve() { state.load_template(curve); }
                        } else { state.prepare(); }
                    }
                    if !templates && ui.button(tr("Cancel")).clicked() { cancel = true; }
                    let switch = ui.add_enabled(state.pending.is_none(), egui::Button::new(tr(if templates { "Back to curve" } else { "Templates" })));
                    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("custom-easing-templates"), switch.rect));
                    if switch.clicked() {
                        state.finish_numeric();
                        state.library_view = !templates;
                        self.curve_templates.confirm = None;
                        if state.library_view {
                            self.curve_templates.open(&state.draft.curve.name);
                        }
                    }
                    if compact && footer_width >= 360. && !templates {
                        ui.toggle_value(&mut state.animate, tr("Preview"));
                    }
                    if state.pending.is_some() {
                        ui.spinner();
                        ui.label(tr("Preparing curve…"));
                        ctx.request_repaint_after(std::time::Duration::from_millis(16));
                    }
                });
            });
            let plot = plot.unwrap_or(egui::Rect::NOTHING);
            ctx.data_mut(|d| d.insert_temp(plot_id, plot));
            crate::scroll::exclude(ctx, output.id, plot);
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
fn toolbar(ui: &mut egui::Ui, state: &mut State, compact: bool) {
    crate::theme::rows::strip(ui, |ui| {
        for (tool, label) in [
            (Tool::Edit, "Select"),
            (Tool::Add, "Add point"),
            (Tool::Pan, "Pan"),
        ] {
            let response = ui.selectable_value(&mut state.tool, tool, tr(label));
            ui.ctx().data_mut(|d| {
                d.insert_temp(
                    egui::Id::unique(("custom-easing-tool", label)),
                    response.rect,
                )
            });
        }
        if ui.button(tr("Fit")).clicked() {
            state.view = graph::Bounds::fit(&state.draft.curve);
        }
        if theme::history_button(ui, false, !state.undo.is_empty()).clicked() {
            state.history(false);
        }
        if theme::history_button(ui, true, !state.redo.is_empty()).clicked() {
            state.history(true);
        }
        if !compact {
            point_controls(ui, state);
        }
    });
}
fn point_actions(ui: &mut egui::Ui, state: &mut State) {
    ui.vertical(|ui| point_controls(ui, state));
}
fn point_controls(ui: &mut egui::Ui, state: &mut State) {
    let removable = state
        .draft
        .selected
        .iter()
        .any(|i| *i > 0 && *i + 1 < state.draft.curve.nodes.len());
    if ui
        .add_enabled(removable, egui::Button::new(tr("Delete point")))
        .clicked()
    {
        state.delete();
    }
    crate::theme::checkbox(ui, &mut state.multiple, tr("Multiple selection"));
}
fn details(ui: &mut egui::Ui, state: &mut State, height: f32) {
    let before = state.draft.clone();
    let mut next = state.draft.curve.clone();
    let Some(&index) = state
        .draft
        .selected
        .iter()
        .find(|i| **i > 0 && **i + 1 < state.draft.curve.nodes.len())
        .or_else(|| state.draft.selected.first())
    else {
        ui.small(tr("Select a point to edit its position and handles."));
        return;
    };
    let Some(node) = next.nodes.get(index).cloned() else {
        return;
    };
    let mut point = node.point();
    let mut mode = node.mode;
    let fixed = index == 0 || index + 1 == next.nodes.len();
    let mut changed = false;
    let mut failure = None;
    egui::ScrollArea::vertical()
        .id_salt("custom-easing-point-details")
        .min_scrolled_height(0.)
        .max_height(height)
        .touch_show(ui, |ui| {
            TouchCombo::from_id_salt("custom-easing-mode")
                .selected_text(tr(mode.label()))
                .touch_show_ui(ui, |ui| {
                    for value in Mode::ALL {
                        ui.selectable_value(&mut mode, value, tr(value.label()));
                    }
                });
            ui.add_space(ui.spacing().item_spacing.y);
            crate::theme::rows::strip(ui, |ui| changed |= coordinates(ui, &mut point, !fixed));
            if changed {
                match next.move_nodes(&state.indices(), point[0] - node.x, point[1] - node.y) {
                    Ok(curve) => next = curve,
                    Err(error) => failure = Some(error.to_string()),
                }
            }
            if state.draft.selected.len() == 1
                && let Ok(material) = next.materialized()
            {
                for (outgoing, handle, label) in [
                    (false, material.nodes[index].incoming, "Incoming handle"),
                    (true, material.nodes[index].outgoing, "Outgoing handle"),
                ] {
                    let Some(mut handle) = handle else { continue };
                    let mut edited = false;
                    ui.push_id(label, |ui| {
                        crate::theme::rows::strip(ui, |ui| {
                            ui.label(tr(label));
                            edited |= coordinates(ui, &mut handle, true);
                        });
                    });
                    if edited {
                        match next.move_handle(index, outgoing, handle, false) {
                            Ok(curve) => {
                                next = curve;
                                changed = true;
                            }
                            Err(error) => failure = Some(error.to_string()),
                        }
                    }
                }
            }
        });
    if let Some(error) = failure {
        state.error = Some(error);
    }
    if changed && next != state.draft.curve {
        state.numeric_before.get_or_insert(before);
        state.draft.curve = next;
    }
    if !ui.input(|i| i.pointer.any_down()) {
        state.finish_numeric();
    }
    if mode != state.draft.curve.nodes[index].mode {
        state.finish_numeric();
        state.set_mode(mode);
    }
}

fn coordinates(ui: &mut egui::Ui, position: &mut [f64; 2], enabled: bool) -> bool {
    let mut changed = false;
    for (name, value) in ["X", "Y"].into_iter().zip(position) {
        ui.allocate_ui_with_layout(
            egui::vec2(73., ui.spacing().interact_size.y),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(name);
                changed |= ui
                    .add_enabled(
                        enabled,
                        crate::numeric::Value::new(value)
                            .speed(0.002)
                            .max_decimals(6),
                    )
                    .changed();
            },
        );
    }
    changed
}
