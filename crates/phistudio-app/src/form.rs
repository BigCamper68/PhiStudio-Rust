//! Measured label columns keep property controls close and aligned.
use egui::{Align, Layout, Ui, vec2};

pub(crate) struct Form {
    label_width: f32,
    stacked: bool,
}

impl Form {
    /// Share a label column across sections with different sets of visible fields.
    pub(crate) fn aligned(ui: &Ui, label_width: f32, min_value_width: f32) -> Self {
        Self {
            label_width,
            stacked: ui.available_width() < label_width + 8. + min_value_width,
        }
    }

    pub(crate) fn new(ui: &Ui, labels: &[&str]) -> Self {
        Self::with_value_width(ui, labels, 88.)
    }

    pub(crate) fn with_value_width(ui: &Ui, labels: &[&str], min_width: f32) -> Self {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let color = ui.visuals().text_color();
        let labels: Vec<_> = labels.iter().map(crate::i18n::tr).collect();
        let natural = labels
            .iter()
            .map(|label| {
                ui.painter()
                    .layout_no_wrap(label.clone(), font.clone(), color)
                    .size()
                    .x
                    .ceil()
            })
            .fold(0., f32::max);
        // Reserve a usable numeric input; only long labels need a wrapped column.
        let label_width = natural
            .min(120.)
            .min((ui.available_width() - min_width - 8.).max(0.));
        let wrapped: Vec<_> = labels
            .iter()
            .map(|label| {
                ui.painter()
                    .layout(label.clone(), font.clone(), color, label_width)
            })
            .collect();
        let stacked = label_width < 24. || wrapped.iter().any(|label| label.rows.len() > 2);
        let label_width = wrapped
            .iter()
            .map(|label| label.size().x.ceil())
            .fold(0., f32::max);
        Self {
            label_width,
            stacked,
        }
    }

    pub(crate) fn text(&self, ui: &mut Ui, label: &str, value: &mut String) {
        self.field(ui, label, |ui| ui.add(text_field(ui, value)));
    }

    pub(crate) fn beat(&self, ui: &mut Ui, label: &str, value: &mut String, cursor: f64) {
        self.field(ui, label, |ui| crate::beat_input::edit(ui, value, cursor));
    }

    pub(crate) fn slider<Num: egui::emath::Numeric>(
        &self,
        ui: &mut Ui,
        label: &str,
        value: &mut Num,
        range: std::ops::RangeInclusive<Num>,
    ) {
        self.field(ui, label, |ui| {
            ui.horizontal(|ui| {
                let field = 66.;
                let width = (ui.available_width() - field - ui.spacing().item_spacing.x).max(28.);
                let speed = (range.end().to_f64() - range.start().to_f64()) / f64::from(width);
                ui.spacing_mut().slider_width = width;
                ui.add(egui::Slider::new(value, range.clone()).show_value(false));
                ui.add(
                    crate::numeric::Value::field(value)
                        .speed(speed)
                        .range(range)
                        .max_decimals(if Num::INTEGRAL { 0 } else { 3 }),
                );
            })
        });
    }

    pub(crate) fn number(
        &self,
        ui: &mut Ui,
        label: &str,
        value: &mut f64,
        speed: f64,
        decimals: usize,
    ) {
        self.field(ui, label, |ui| {
            ui.add(
                crate::numeric::Value::field(value)
                    .speed(speed)
                    .max_decimals(decimals),
            )
        });
    }

    pub(crate) fn field<R>(
        &self,
        ui: &mut Ui,
        label: &str,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        ui.push_id(label, |ui| {
            let width = ui.available_width();
            let stacked = self.stacked;
            let label_width = if stacked { width } else { self.label_width };
            let value_width = if stacked {
                width
            } else {
                width - label_width - 8.
            };
            let layout = if stacked {
                Layout::top_down(Align::Min)
            } else {
                Layout::left_to_right(Align::Center)
            };
            ui.allocate_ui_with_layout(vec2(width, if stacked { 0. } else { 32. }), layout, |ui| {
                ui.spacing_mut().item_spacing = vec2(8., 3.);
                ui.allocate_ui_with_layout(
                    vec2(label_width, if stacked { 0. } else { 32. }),
                    if stacked {
                        Layout::top_down(Align::Min)
                    } else {
                        Layout::left_to_right(Align::Center)
                    },
                    |ui| {
                        ui.set_min_size(vec2(label_width, if stacked { 0. } else { 32. }));
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(crate::i18n::tr(label))
                                    .color(crate::theme::caption()),
                            )
                            .wrap(),
                        );
                    },
                );
                ui.allocate_ui_with_layout(
                    vec2(value_width, 32.),
                    if stacked {
                        Layout::top_down(Align::Min)
                    } else {
                        Layout::left_to_right(Align::Center)
                    },
                    |ui| {
                        ui.set_min_size(vec2(value_width, 32.));
                        ui.spacing_mut().text_edit_width = value_width;
                        ui.spacing_mut().interact_size.x = value_width.min(46.);
                        content(ui)
                    },
                )
                .inner
            })
            .inner
        })
        .inner
    }
}

/// Give long expressions and sequences the full width of the panel.
pub(crate) fn wide_text(ui: &mut Ui, label: &str, value: &mut String) {
    Form {
        label_width: 0.,
        stacked: true,
    }
    .text(ui, label, value);
}

/// Keep the total row width fixed, giving unused clear-button space to the field.
pub(crate) fn search(ui: &mut Ui, id: &str, query: &mut String, hint: &str, width: f32) -> bool {
    let height = ui.spacing().interact_size.y;
    let show_clear = !query.is_empty();
    let clear_width = if show_clear {
        height + ui.spacing().item_spacing.x
    } else {
        0.
    };
    let edit_width = (width.min(ui.available_width()) - clear_width).max(1.);
    let response = ui.add(
        text_field(ui, query)
            .id_salt(id)
            .desired_width(edit_width)
            .min_size(vec2(edit_width, 0.))
            .hint_text(crate::i18n::tr(hint)),
    );
    if show_clear
        && ui
            .add_sized([height; 2], egui::Button::new("×"))
            .on_hover_text(crate::i18n::tr("Clear search"))
            .clicked()
    {
        query.clear();
        return true;
    }
    response.changed()
}

/// Center single-line fields vertically in the same touch target as numeric controls.
pub(crate) fn text_field<'a>(ui: &Ui, value: &'a mut String) -> egui::TextEdit<'a> {
    egui::TextEdit::singleline(value)
        .align(egui::Align2::LEFT_CENTER)
        .margin(vec2(ui.spacing().button_padding.x, 3.))
}
