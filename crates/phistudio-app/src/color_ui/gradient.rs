use super::{Target, Workbench};
use crate::{
    i18n::{format, tr},
    scroll::TouchCombo,
    settings_ui::controls::{pages, percent, slider, slider_form},
    theme::{self, gradient, rows},
};
use egui::{Color32, Sense, Stroke, vec2};
use phistudio_core::{GradientAnimationMode, GradientFill, GradientStop, ThemeGradient};

impl Workbench {
    pub(crate) fn gradient_settings(&mut self, ui: &mut egui::Ui) {
        let options = &mut self.options.theme_gradient;
        let searching = self.windows.settings_navigation.searching();
        let mut edit = None;
        ui.add_enabled_ui(self.palette.is_none(), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong(tr("Background gradient"));
                ui.add_space(6.);
                theme::checkbox(ui, &mut options.enabled, tr("Enable gradient"));
            });
            let (preview, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 72.), Sense::hover());
            // Show the saved gradient even while the editor background is disabled.
            let p = ui.painter_at(preview);
            if options.enabled {
                gradient::paint(&p, preview, options);
            } else {
                let mut sample = options.clone();
                sample.enabled = true;
                sample.animation.enabled = false;
                gradient::paint(&p, preview, &sample);
            }
            p.rect_stroke(
                preview,
                0.,
                Stroke::new(1., theme::border()),
                egui::StrokeKind::Inside,
            );
            if !options.enabled && !searching {
                return;
            }
            ui.add_enabled_ui(options.enabled, |ui| {
                // Search reveals every matching control without changing the active page.
                if searching {
                    animate(ui, options);
                    fill_settings(ui, options);
                    ui.separator();
                    ui.strong(tr("Color stops"));
                    edit = stop_settings(ui, options);
                    ui.separator();
                    animation_settings(ui, options);
                } else {
                    match pages(
                        ui,
                        "gradient-page",
                        ["Gradient fill", "Color stops", "Animation"],
                    ) {
                        0 => fill_settings(ui, options),
                        1 => edit = stop_settings(ui, options),
                        _ => {
                            animate(ui, options);
                            animation_settings(ui, options);
                        }
                    }
                }
            });
        });
        if let Some((index, color)) = edit {
            self.open_color(Target::GradientStop(index), color);
        }
    }
}

fn fill_settings(ui: &mut egui::Ui, options: &mut ThemeGradient) {
    let form = slider_form(
        ui,
        &[
            "Gradient fill",
            "Center X",
            "Center Y",
            "Gradient angle",
            "Gradient opacity",
        ],
    );
    form.field(ui, "Gradient fill", |ui| {
        TouchCombo::from_id_salt("gradient-fill")
            .width(ui.available_width())
            .selected_text(rows::combo(ui, tr(fill_name(options.fill))))
            .touch_show_ui(ui, |ui| {
                for fill in [
                    GradientFill::Linear,
                    GradientFill::Radial,
                    GradientFill::Conic,
                ] {
                    ui.selectable_value(&mut options.fill, fill, tr(fill_name(fill)));
                }
            });
    });
    if options.fill == GradientFill::Radial {
        slider(ui, &form, "Center X", percent(&mut options.center[0]));
        slider(ui, &form, "Center Y", percent(&mut options.center[1]));
    } else {
        slider(
            ui,
            &form,
            "Gradient angle",
            egui::Slider::new(&mut options.angle, 0. ..=360.)
                .step_by(1.)
                .suffix("°")
                .custom_parser(finite_number),
        )
        .on_hover_text(tr("0° points right. Angles increase clockwise."));
    }
    slider(ui, &form, "Gradient opacity", percent(&mut options.opacity));
    theme::checkbox(ui, &mut options.reversed, tr("Reverse gradient direction"));
}

fn stop_settings(ui: &mut egui::Ui, options: &mut ThemeGradient) -> Option<(usize, [u8; 4])> {
    let id = egui::Id::unique("gradient-selected-stop");
    let mut selected = ui
        .data_mut(|d| d.get_temp::<usize>(id))
        .unwrap_or_default()
        .min(options.stops.len() - 1);
    // Keep indices stable for the palette while presenting stops in spatial order.
    let mut order: Vec<_> = (0..options.stops.len()).collect();
    order.sort_by(|&a, &b| {
        options.stops[a]
            .position
            .total_cmp(&options.stops[b].position)
    });
    let gap = ui.spacing().item_spacing.x;
    let columns =
        (((ui.available_width() + gap) / (60. + gap)).floor() as usize).clamp(1, order.len());
    let width = ((ui.available_width() + gap) / columns as f32 - gap).floor();
    ui.horizontal_wrapped(|ui| {
        for index in order {
            let stop = options.stops[index];
            let [r, g, b, _] = stop.color;
            let label = egui::RichText::new(format!("{:.0}%", stop.position * 100.))
                .color(contrast([r, g, b]));
            let stroke = if selected == index {
                Stroke::new(2., theme::accent())
            } else {
                Stroke::new(1., theme::border())
            };
            let response = ui
                .add_sized(
                    [width, 36.],
                    egui::Button::new(label)
                        .fill(Color32::from_rgb(r, g, b))
                        .stroke(stroke),
                )
                .on_hover_text(format("Color stop {0}", &[(index + 1).to_string()]));
            if response.clicked() {
                selected = index;
            }
            if index == selected {
                ui.painter().line_segment(
                    [response.rect.left_bottom(), response.rect.right_bottom()],
                    Stroke::new(2., theme::accent()),
                );
            }
        }
    });
    let stop = &mut options.stops[selected];
    let form = slider_form(ui, &["Stop position", "Stop opacity", "Color"]);
    let edit = form.field(ui, "Color", |ui| {
        let [r, g, b, _] = stop.color;
        let caption = format!("{}   {}", tr("Edit stop color…"), super::hex(stop.color));
        super::swatch_button(ui, [r, g, b], caption, vec2(ui.available_width(), 32.)).clicked()
    });
    slider(ui, &form, "Stop position", percent(&mut stop.position));
    let mut alpha = f32::from(stop.color[3]) / 255.;
    if slider(ui, &form, "Stop opacity", percent(&mut alpha)).changed() {
        stop.color[3] = (alpha * 255.).round() as u8;
    }
    let choice = edit.then_some((selected, stop.color));
    let [add, remove] = rows::pair(
        ui,
        (
            "Add color stop",
            options.stops.len() < ThemeGradient::MAX_STOPS,
        ),
        ("Remove color stop", options.stops.len() > 2),
    );
    if add.clicked() {
        add_stop(&mut options.stops);
        selected = options.stops.len() - 1;
    } else if remove.clicked() {
        options.stops.remove(selected);
        selected = selected.min(options.stops.len() - 1);
    }
    ui.data_mut(|d| d.insert_temp(id, selected));
    choice
}

fn animate(ui: &mut egui::Ui, options: &mut ThemeGradient) {
    let label = if options.animation.enabled {
        "Stop gradient animation"
    } else {
        "Animate gradient"
    };
    if rows::row(ui, label).clicked() {
        options.animation.enabled = !options.animation.enabled;
        gradient::update_clock(ui.ctx(), options);
    }
}
fn animation_settings(ui: &mut egui::Ui, options: &mut ThemeGradient) {
    let form = slider_form(ui, &["Color animation", "Cycle duration", "Hue range"]);
    let animation = &mut options.animation;
    form.field(ui, "Color animation", |ui| {
        TouchCombo::from_id_salt("gradient-animation-mode")
            .width(ui.available_width())
            .selected_text(rows::combo(ui, tr(animation_name(animation.mode))))
            .touch_show_ui(ui, |ui| {
                for mode in [
                    GradientAnimationMode::Cycle,
                    GradientAnimationMode::Oscillate,
                ] {
                    ui.selectable_value(&mut animation.mode, mode, tr(animation_name(mode)));
                }
            });
    });
    slider(
        ui,
        &form,
        "Cycle duration",
        egui::Slider::new(&mut animation.seconds, 1. ..=120.)
            .step_by(0.5)
            .suffix(" s")
            .custom_parser(finite_number),
    );
    if animation.mode == GradientAnimationMode::Oscillate {
        slider(
            ui,
            &form,
            "Hue range",
            egui::Slider::new(&mut animation.hue_swing, 0. ..=180.)
                .step_by(1.)
                .suffix("°")
                .custom_parser(finite_number),
        );
    }
    theme::checkbox(ui, &mut animation.reversed, tr("Reverse color animation"));
}
fn finite_number(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok().filter(|n| n.is_finite())
}

fn fill_name(fill: GradientFill) -> &'static str {
    match fill {
        GradientFill::Linear => "Linear gradient",
        GradientFill::Radial => "Radial",
        GradientFill::Conic => "Conic",
    }
}

fn animation_name(mode: GradientAnimationMode) -> &'static str {
    match mode {
        GradientAnimationMode::Cycle => "Full hue cycle",
        GradientAnimationMode::Oscillate => "Back and forth",
    }
}

fn contrast([r, g, b]: [u8; 3]) -> Color32 {
    if u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114 >= 128_000 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

fn add_stop(stops: &mut Vec<GradientStop>) {
    let mut sorted = stops.clone();
    sorted.sort_by(|a, b| a.position.total_cmp(&b.position));
    sorted.insert(
        0,
        GradientStop {
            position: 0.,
            ..sorted[0]
        },
    );
    let last = sorted[sorted.len() - 1];
    sorted.push(GradientStop {
        position: 1.,
        ..last
    });
    let range = sorted
        .windows(2)
        .max_by(|a, b| (a[1].position - a[0].position).total_cmp(&(b[1].position - b[0].position)))
        .expect("gradient has two or more stops");
    stops.push(GradientStop {
        position: (range[0].position + range[1].position) * 0.5,
        color: std::array::from_fn(|i| {
            (u16::from(range[0].color[i]) + u16::from(range[1].color[i])).div_ceil(2) as u8
        }),
    });
}
