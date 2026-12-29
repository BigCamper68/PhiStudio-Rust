use super::*;

pub(crate) fn draw_curve(ui: &mut egui::Ui, kind: EventType, event: &LineEvent) {
    let curve = phistudio_prpr::EventCurve::new(kind, event);
    draw_sampled_curve(ui, |t| curve.sample(t as f32));
}
pub(crate) fn draw_sampled_curve(ui: &mut egui::Ui, sample: impl Fn(f64) -> f32) {
    let rect = crate::plot::square(ui);
    paint_curve(ui, rect, 8., 96, sample);
}

fn paint_curve(
    ui: &egui::Ui,
    rect: egui::Rect,
    inset: f32,
    steps: usize,
    sample: impl Fn(f64) -> f32,
) {
    let p = ui.painter_at(rect);
    p.rect(
        rect,
        3.,
        field(),
        egui::Stroke::new(1., border()),
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink(inset);
    if inset >= 8. {
        let grid = egui::Stroke::new(0.75, border());
        for i in 1..4 {
            let f = i as f32 * 0.25;
            p.vline(inner.left() + inner.width() * f, inner.y_range(), grid);
            p.hline(inner.x_range(), inner.top() + inner.height() * f, grid);
        }
    }
    let values: Vec<_> = (0..=steps)
        .map(|i| sample(i as f64 / steps as f64))
        .collect();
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
        .map(|(i, v)| map.point([i as f64 / steps as f64, f64::from(*v)]))
        .collect();
    p.line_segment(
        [inner.left_bottom(), inner.right_bottom()],
        egui::Stroke::new(1_f32, border()),
    );
    if inset >= 8. {
        for endpoint in [points.first(), points.last()].into_iter().flatten() {
            p.circle_filled(*endpoint, 2.5, accent());
        }
    }
    p.add(egui::Shape::line(
        points,
        egui::Stroke::new(1.5_f32, accent()),
    ));
}

/// Existing Beziers open in the node workspace; ordinary edits retain their data.
pub(crate) fn event_easing_fields(
    ui: &mut egui::Ui,
    form: &crate::form::Form,
    event: &mut LineEvent,
) {
    if event.custom_easing.is_none() && event.bezier != 0 {
        ui.strong(crate::i18n::tr("Bezier"));
        if crate::theme::rows::row(ui, "Use standard easing").clicked() {
            event.bezier = 0;
            event.easing_type = 1;
            event.easing_left = 0.;
            event.easing_right = 1.;
        }
    } else {
        easing_fields_impl(ui, form, event);
    }
}

pub(crate) fn speed_easing_fields(
    ui: &mut egui::Ui,
    form: &crate::form::Form,
    event: &mut LineEvent,
) {
    if event.custom_easing.is_some() {
        event_easing_fields(ui, form, event);
        return;
    }
    let mut bezier = event.bezier != 0 && event.easing_type > 1;
    if crate::theme::checkbox(ui, &mut bezier, crate::i18n::tr("Bezier")).changed() {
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
        easing_fields_impl(ui, form, event);
        return;
    }
    let labels = ["Control 1 X", "Control 1 Y", "Control 2 X", "Control 2 Y"];
    let form = crate::form::Form::new(ui, &labels);
    for (index, label) in labels.into_iter().enumerate() {
        let range = if index % 2 == 0 { 0. ..=1. } else { -4. ..=4. };
        form.field(ui, label, |ui| {
            ui.add(
                crate::numeric::Value::field(&mut event.bezier_points[index])
                    .range(range)
                    .speed(0.01),
            );
        });
    }
}

fn easing_fields_impl(ui: &mut egui::Ui, form: &crate::form::Form, event: &mut LineEvent) {
    if let Some(binding) = &event.custom_easing {
        ui.strong(crate::i18n::tr("Custom easing"));
        if !binding.curve.name.trim().is_empty() {
            ui.label(&binding.curve.name);
        }
        if crate::theme::rows::row(ui, "Use standard easing").clicked() {
            event.custom_easing = None;
            event.easing_type = 1;
            event.easing_left = 0.;
            event.easing_right = 1.;
            event.bezier = 0;
        }
        return;
    }
    standard_easing_fields(
        ui,
        form,
        &mut event.easing_type,
        &mut event.easing_left,
        &mut event.easing_right,
    );
}

pub(crate) fn standard_easing_fields(
    ui: &mut egui::Ui,
    form: &crate::form::Form,
    easing: &mut i32,
    left: &mut f64,
    right: &mut f64,
) {
    easing_picker(ui, form, "Easing", easing, true);
    easing_window(ui, form, left, right);
}

/// Keep the graph inside the selectable label so the whole row responds to a tap.
pub(crate) fn easing_option(
    ui: &mut egui::Ui,
    selected: bool,
    label: String,
    sample: impl Fn(f64) -> f32,
) -> bool {
    const SIDE: f32 = 26.;
    let mut job = egui::text::LayoutJob::simple_singleline(
        label,
        egui::TextStyle::Button.resolve(ui.style()),
        ui.visuals().text_color(),
    );
    job.sections[0].leading_space = SIDE + ui.spacing().item_spacing.x;
    let label = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let response = ui.selectable_label(selected, label);
    if ui.is_rect_visible(response.rect) {
        let center =
            response.rect.left_center() + egui::vec2(ui.spacing().button_padding.x + SIDE / 2., 0.);
        let rect = egui::Rect::from_center_size(center, egui::Vec2::splat(SIDE));
        paint_curve(ui, rect, 3., 48, sample);
    }
    response.clicked()
}

pub(crate) fn easing_options(ui: &mut egui::Ui, easing: &mut i32, numbered: bool) {
    for (i, label) in EASINGS.iter().enumerate() {
        let id = i as i32 + 1;
        let mut label = crate::i18n::tr(label);
        if numbered {
            label = format!("{id} · {label}");
        }
        let curve = phistudio_prpr::LegacyEasing::rpe(id, [0., 1.], None);
        if easing_option(ui, *easing == id, label, |t| curve.sample(t as f32)) {
            *easing = id;
        }
    }
}

pub(crate) fn easing_picker(
    ui: &mut egui::Ui,
    form: &crate::form::Form,
    label: &str,
    easing: &mut i32,
    numbered: bool,
) {
    form.field(ui, label, |ui| {
        TouchCombo::from_id_salt("easing")
            .width(ui.available_width())
            .selected_text(crate::theme::rows::combo(
                ui,
                crate::i18n::tr(
                    EASINGS
                        .get(easing.saturating_sub(1).max(0) as usize)
                        .copied()
                        .unwrap_or("Unknown"),
                ),
            ))
            .touch_show_list(ui, crate::authoring_ui::EASING_LIST_WIDTH, |ui| {
                easing_options(ui, easing, numbered);
            });
    });
}

fn easing_window(ui: &mut egui::Ui, form: &crate::form::Form, left: &mut f64, right: &mut f64) {
    for (label, value) in [("Easing left", left), ("Easing right", right)] {
        form.field(ui, label, |ui| {
            ui.add(
                crate::numeric::Value::field(value)
                    .range(0. ..=1.)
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
        if crate::theme::rows::row(ui, "Use standard easing").clicked() {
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
        let form = crate::form::Form::new(ui, &["Easing", "Easing left", "Easing right"]);
        let [left, right] = &mut bounds;
        standard_easing_fields(ui, &form, &mut easing, left, right);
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
