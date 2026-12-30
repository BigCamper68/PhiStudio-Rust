//! Settings use the same measured fields as the Tools inspector.
use super::{SLIDER_VALUE_WIDTH, TouchCombo, tr};
use crate::{form::Form, theme};
use egui::{Response, Slider, Ui};

pub(crate) fn slider_form(ui: &Ui, labels: &[&str]) -> Form {
    Form::with_value_width(ui, labels, ui.spacing().slider_width + SLIDER_VALUE_WIDTH)
}

pub(crate) fn slider(ui: &mut Ui, form: &Form, label: &str, value: Slider<'_>) -> Response {
    form.field(ui, label, |ui| {
        ui.spacing_mut().interact_size.x = 56.;
        ui.add(value)
    })
}

pub(crate) fn percent(value: &mut f32) -> Slider<'_> {
    Slider::new(value, 0. ..=1.)
        .custom_formatter(|v, _| format!("{:.0}%", v * 100.))
        .custom_parser(|s| {
            s.trim()
                .trim_end_matches('%')
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .map(|v| v / 100.)
        })
}

// Keep all pages reachable even in a narrow floating window or a longer locale.
pub(crate) fn pages(ui: &mut Ui, id: &'static str, labels: [&str; 3]) -> usize {
    let key = egui::Id::unique(id);
    let mut page = ui
        .data_mut(|d| d.get_temp::<usize>(key))
        .unwrap_or_default();
    let captions = labels.map(tr);
    let width = (ui.available_width() - 2. * ui.spacing().item_spacing.x) / 3.;
    let font = egui::TextStyle::Button.resolve(ui.style());
    if captions.iter().all(|text| {
        ui.painter()
            .layout_no_wrap(text.clone(), font.clone(), theme::text())
            .size()
            .x
            + 2. * ui.spacing().button_padding.x
            + 2.
            <= width
    }) {
        ui.horizontal(|ui| {
            for (index, label) in captions.into_iter().enumerate() {
                if theme::tab(ui, label, width, index == page).clicked() {
                    page = index;
                }
            }
        });
    } else {
        TouchCombo::from_id_salt(id)
            .width(ui.available_width())
            .selected_text(theme::rows::combo(ui, &captions[page]))
            .touch_show_ui(ui, |ui| {
                for (index, label) in captions.into_iter().enumerate() {
                    ui.selectable_value(&mut page, index, label);
                }
            });
    }
    ui.data_mut(|d| d.insert_temp(key, page));
    page
}
