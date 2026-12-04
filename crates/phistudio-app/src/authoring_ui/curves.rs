use super::*;

pub(crate) fn draw_curve(ui: &mut egui::Ui, kind: EventType, event: &LineEvent) {
    let curve = phistudio_prpr::EventCurve::new(kind, event);
    draw_sampled_curve(ui, |t| curve.sample(t as f32));
}
pub(crate) fn draw_sampled_curve(ui: &mut egui::Ui, sample: impl Fn(f64) -> f32) {
    let rect = crate::plot::square(ui);
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 2., base());
    let inner = rect.shrink(8.);
    let values: Vec<_> = (0..=96).map(|i| sample(i as f64 / 96.)).collect();
    let lo = values
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(0., f32::min);
    let hi = values
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(1., f32::max);
    let map = crate::plot::Cartesian::fit(inner, [0., f64::from(lo)], [1., f64::from(hi)]);
    let points: Vec<_> = values
        .iter()
        .enumerate()
        .filter(|(_, v)| v.is_finite())
        .map(|(i, v)| map.point([i as f64 / 96., f64::from(*v)]))
        .collect();
    p.line_segment(
        [inner.left_bottom(), inner.right_bottom()],
        egui::Stroke::new(1_f32, border()),
    );
    p.add(egui::Shape::line(
        points,
        egui::Stroke::new(1.5_f32, accent()),
    ));
}

/// Existing Beziers open in the node workspace; ordinary edits retain their data.
pub(crate) fn event_easing_fields(ui: &mut egui::Ui, event: &mut LineEvent) {
    if event.custom_easing.is_none() && event.bezier != 0 {
        ui.strong(crate::i18n::tr("Bezier"));
        if ui
            .add(egui::Button::new(crate::i18n::tr("Use standard easing")).wrap(true))
            .clicked()
        {
            event.bezier = 0;
            event.easing_type = 1;
            event.easing_left = 0.;
            event.easing_right = 1.;
        }
    } else {
        easing_fields_impl(ui, event);
    }
}

pub(crate) fn speed_easing_fields(ui: &mut egui::Ui, event: &mut LineEvent) {
    if event.custom_easing.is_some() {
        event_easing_fields(ui, event);
        return;
    }
    let mut bezier = event.bezier != 0 && event.easing_type > 1;
    if ui
        .checkbox(&mut bezier, crate::i18n::tr("Bezier"))
        .changed()
    {
        event.bezier = u8::from(bezier);
        if bezier {
            event.easing_type = event.easing_type.max(2);
            if event.bezier_points == [0.; 4] {
                event.bezier_points = [0.25, 0.1, 0.25, 1.];
            }
        } else {
            event.easing_type = 1;
        }
    }
    if !bezier {
        if event.easing_type == 0 {
            ui.small(crate::i18n::tr(
                "Constant speed until the end of the event.",
            ));
        }
        easing_fields_impl(ui, event);
        return;
    }
    let labels = ["Control 1 X", "Control 1 Y", "Control 2 X", "Control 2 Y"];
    let form = crate::form::Form::new(ui, &labels);
    for (index, label) in labels.into_iter().enumerate() {
        let range = if index % 2 == 0 { 0. ..=1. } else { -4. ..=4. };
        form.field(ui, label, |ui| {
            ui.add(
                crate::numeric::Value::new(&mut event.bezier_points[index])
                    .clamp_range(range)
                    .speed(0.01),
            );
        });
    }
}

fn easing_fields_impl(ui: &mut egui::Ui, event: &mut LineEvent) {
    if let Some(binding) = &event.custom_easing {
        ui.strong(crate::i18n::tr("Custom easing"));
        if !binding.curve.name.trim().is_empty() {
            ui.label(&binding.curve.name);
        }
        if ui
            .add(egui::Button::new(crate::i18n::tr("Use standard easing")).wrap(true))
            .clicked()
        {
            event.custom_easing = None;
            event.easing_type = 1;
            event.easing_left = 0.;
            event.easing_right = 1.;
            event.bezier = 0;
        }
        return;
    }
    let form = crate::form::Form::new(
        ui,
        &[
            "Easing",
            "Bezier",
            "Easing left",
            "Easing right",
            "Control 1 X",
            "Control 1 Y",
            "Control 2 X",
            "Control 2 Y",
        ],
    );
    easing_picker(ui, &form, &mut event.easing_type);
    easing_window(ui, &form, &mut event.easing_left, &mut event.easing_right);
}

pub(crate) fn standard_easing_fields(
    ui: &mut egui::Ui,
    easing: &mut i32,
    [left, right]: &mut [f64; 2],
) {
    let form = crate::form::Form::new(ui, &["Easing", "Easing left", "Easing right"]);
    easing_picker(ui, &form, easing);
    easing_window(ui, &form, left, right);
}

fn easing_picker(ui: &mut egui::Ui, form: &crate::form::Form, easing: &mut i32) {
    form.field(ui, "Easing", |ui| {
        egui::ComboBox::from_id_source("easing")
            .width(ui.available_width())
            .selected_text(crate::i18n::tr(
                EASINGS
                    .get(easing.saturating_sub(1).max(0) as usize)
                    .copied()
                    .unwrap_or("Unknown"),
            ))
            .touch_show_ui(ui, |ui| {
                for (i, label) in EASINGS.iter().enumerate() {
                    ui.selectable_value(
                        easing,
                        i as i32 + 1,
                        format!("{} · {}", i + 1, crate::i18n::tr(label)),
                    );
                }
            });
    });
}

fn easing_window(ui: &mut egui::Ui, form: &crate::form::Form, left: &mut f64, right: &mut f64) {
    for (label, value) in [("Easing left", left), ("Easing right", right)] {
        form.field(ui, label, |ui| {
            ui.add(
                crate::numeric::Value::new(value)
                    .clamp_range(0. ..=1.)
                    .speed(0.01),
            )
        });
    }
}

pub(crate) fn key_easing_properties(ui: &mut egui::Ui, raw: &mut serde_json::Value, bezier: bool) {
    use phistudio_core::custom_easing::CURVE_KEY;
    use serde_json::json;
    let custom = raw.get(CURVE_KEY).filter(|binding| !binding.is_null());
    if custom.is_some() || bezier {
        ui.strong(crate::i18n::tr(if custom.is_some() {
            "Custom easing"
        } else {
            "Bezier"
        }));
        if let Some(name) = custom
            .and_then(|v| v["curve"]["name"].as_str())
            .filter(|name| !name.trim().is_empty())
        {
            ui.label(name);
        }
        if ui
            .add(egui::Button::new(crate::i18n::tr("Use standard easing")).wrap(true))
            .clicked()
        {
            if let Some(object) = raw.as_object_mut() {
                object.shift_remove(CURVE_KEY);
            }
            raw["easingType"] = json!(1);
            raw["easingLeft"] = json!(0.);
            raw["easingRight"] = json!(1.);
            if bezier {
                raw["bezier"] = json!(0);
            }
        }
    } else {
        let (standard, window) = key_easing_settings(raw);
        let mut easing = standard;
        let mut bounds = window;
        standard_easing_fields(ui, &mut easing, &mut bounds);
        if easing != standard {
            raw["easingType"] = json!(easing);
        }
        for (i, key) in ["easingLeft", "easingRight"].into_iter().enumerate() {
            if bounds[i] != window[i] {
                raw[key] = json!(bounds[i]);
            }
        }
    }
}

pub(crate) fn key_easing_settings(raw: &serde_json::Value) -> (i32, [f64; 2]) {
    (
        raw["easingType"].as_i64().unwrap_or(1) as i32,
        [
            raw["easingLeft"].as_f64().unwrap_or(0.),
            raw["easingRight"].as_f64().unwrap_or(1.),
        ],
    )
}
