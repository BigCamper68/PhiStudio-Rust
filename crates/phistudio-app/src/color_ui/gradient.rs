use super::{Target, Workbench};
use crate::scroll::TouchCombo;
use crate::{
    i18n::{format, tr},
    theme::gradient,
};
use egui::{Color32, Sense, Stroke, vec2};
use phistudio_core::{GradientAnimationMode, GradientFill, GradientStop, ThemeGradient};

impl Workbench {
    pub(crate) fn gradient_settings(&mut self, ui: &mut egui::Ui) {
        let options = &mut self.options.theme_gradient;
        ui.strong(tr("Background gradient"));
        ui.add_enabled_ui(self.palette.is_none(), |ui| {
            crate::theme::checkbox(ui, &mut options.enabled, tr("Enable gradient"));
        });

        let (preview, _) = ui.allocate_exact_size(vec2(ui.available_width(), 60.), Sense::hover());
        gradient::paint(ui.painter(), preview, options);
        ui.painter().rect_stroke(
            preview,
            0.,
            Stroke::new(1_f32, crate::theme::border()),
            egui::StrokeKind::Middle,
        );

        let mut edit = None;
        ui.add_enabled_ui(options.enabled && self.palette.is_none(), |ui| {
            let animation = &mut options.animation;
            let name = if animation.enabled {
                "Stop gradient animation"
            } else {
                "Animate gradient"
            };
            if ui.button(tr(name)).clicked() {
                animation.enabled = !animation.enabled;
                gradient::update_clock(ui.ctx(), options);
            }
            ui.label(tr("Gradient fill"));
            TouchCombo::from_id_salt("gradient-fill")
                .selected_text(tr(fill_name(options.fill)))
                .touch_show_ui(ui, |ui| {
                    for fill in [
                        GradientFill::Linear,
                        GradientFill::Radial,
                        GradientFill::Conic,
                    ] {
                        ui.selectable_value(&mut options.fill, fill, tr(fill_name(fill)));
                    }
                });
            if options.fill == GradientFill::Radial {
                percentage(ui, &mut options.center[0], "Center X");
                percentage(ui, &mut options.center[1], "Center Y");
            } else {
                ui.label(tr("Gradient angle"));
                ui.add(
                    egui::Slider::new(&mut options.angle, 0. ..=360.)
                        .step_by(1.)
                        .suffix("°")
                        .custom_parser(finite_number),
                )
                .on_hover_text(tr("0° points right. Angles increase clockwise."));
            }
            crate::theme::checkbox(ui, &mut options.reversed, tr("Reverse gradient direction"));
            percentage(ui, &mut options.opacity, "Gradient opacity");
            ui.separator();

            let id = ui.scope_id().with("gradient-selected-stop");
            let mut selected = ui
                .ctx()
                .data_mut(|data| data.get_temp::<usize>(id))
                .unwrap_or(0)
                .min(options.stops.len() - 1);
            ui.label(tr("Color stops"));
            crate::theme::rows::strip(ui, |ui| {
                for (index, stop) in options.stops.iter().enumerate() {
                    let [r, g, b, _] = stop.color;
                    let label =
                        egui::RichText::new((index + 1).to_string()).color(contrast([r, g, b]));
                    let border = if index == selected {
                        Stroke::new(2_f32, crate::theme::accent())
                    } else {
                        Stroke::new(1_f32, crate::theme::border())
                    };
                    if ui
                        .add(
                            egui::Button::new(label)
                                .fill(Color32::from_rgb(r, g, b))
                                .stroke(border)
                                .min_size(vec2(32., 32.)),
                        )
                        .on_hover_text(format("Color stop {0}", &[(index + 1).to_string()]))
                        .clicked()
                    {
                        selected = index;
                    }
                }
            });
            let stop = &mut options.stops[selected];
            percentage(ui, &mut stop.position, "Stop position");
            let mut opacity = f32::from(stop.color[3]) / 255.;
            if percentage(ui, &mut opacity, "Stop opacity").changed() {
                stop.color[3] = (opacity * 255.).round() as u8;
            }
            let color = stop.color;
            ui.vertical(|ui| {
                if crate::theme::rows::row(ui, "Edit stop color…").clicked() {
                    edit = Some((selected, color));
                }
                if crate::theme::rows::enabled_row(
                    ui,
                    "Add color stop",
                    options.stops.len() < ThemeGradient::MAX_STOPS,
                )
                .clicked()
                {
                    add_stop(&mut options.stops);
                    selected = options.stops.len() - 1;
                }
                if crate::theme::rows::enabled_row(ui, "Remove color stop", options.stops.len() > 2)
                    .clicked()
                {
                    options.stops.remove(selected);
                    selected = selected.min(options.stops.len() - 1);
                }
            });
            ui.ctx().data_mut(|data| data.insert_temp(id, selected));
            ui.separator();

            let animation = &mut options.animation;
            ui.label(tr("Color animation"));
            TouchCombo::from_id_salt("gradient-animation-mode")
                .selected_text(tr(animation_name(animation.mode)))
                .touch_show_ui(ui, |ui| {
                    for mode in [
                        GradientAnimationMode::Cycle,
                        GradientAnimationMode::Oscillate,
                    ] {
                        ui.selectable_value(&mut animation.mode, mode, tr(animation_name(mode)));
                    }
                });
            ui.label(tr("Cycle duration"));
            ui.add(
                egui::Slider::new(&mut animation.seconds, 1. ..=120.)
                    .step_by(0.5)
                    .suffix(" s")
                    .custom_parser(finite_number),
            );
            if animation.mode == GradientAnimationMode::Oscillate {
                ui.label(tr("Hue range"));
                ui.add(
                    egui::Slider::new(&mut animation.hue_swing, 0. ..=180.)
                        .step_by(1.)
                        .suffix("°")
                        .custom_parser(finite_number),
                );
            }
            crate::theme::checkbox(ui, &mut animation.reversed, tr("Reverse color animation"));
        });
        if let Some((index, color)) = edit {
            self.open_color(Target::GradientStop(index), color);
        }
    }
}

fn percentage(ui: &mut egui::Ui, value: &mut f32, label: &str) -> egui::Response {
    ui.label(tr(label));
    ui.add(
        egui::Slider::new(value, 0. ..=1.)
            .custom_formatter(|value, _| format!("{:.0}%", value * 100.))
            .custom_parser(|text| {
                finite_number(text.trim().trim_end_matches('%')).map(|n| n / 100.)
            }),
    )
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
