use crate::scroll::TouchCombo as _;
use phistudio_sdk::{UiEvent, Widget};
use serde_json::{Value, json};
mod canvas;
pub(crate) use canvas::begin_frame;
pub(super) use canvas::show as surface;
mod rich;

/// Borrow only this activation's dictionary. Never translate values or event IDs.
#[derive(Clone, Copy, Default)]
pub(super) struct Labels<'a>(Option<&'a std::collections::BTreeMap<String, String>>);

impl<'a> Labels<'a> {
    pub fn new(registry: &'a super::Registry, origin: &super::Origin) -> Self {
        Self::for_language(registry, origin, crate::i18n::language())
    }
    pub fn for_language(
        registry: &'a super::Registry,
        origin: &super::Origin,
        language: phistudio_core::Language,
    ) -> Self {
        registry
            .plugins
            .iter()
            .find(|p| p.origin.as_ref() == Some(origin))
            .map(|p| Self::from_info(p, language))
            .unwrap_or_default()
    }
    pub fn from_info(
        info: &'a phistudio_plugins::PluginInfo,
        language: phistudio_core::Language,
    ) -> Self {
        Self(info.contributions.iter().find_map(|c| match c {
            phistudio_sdk::Contribution::Translations { locales } => locales.get(language.code()),
            _ => None,
        }))
    }
    pub fn tr(self, key: &str) -> String {
        self.0
            .and_then(|table| table.get(key))
            .cloned()
            .unwrap_or_else(|| crate::i18n::tr(key))
    }
}

impl super::Workbench {
    pub(crate) fn plugin_caption(&self, owner: &super::Origin, text: &str) -> String {
        Labels::for_language(&self.plugins.registry, owner, self.options.language).tr(text)
    }
}

/// Events are collected while drawing and dispatched after all UI borrows end.
pub(super) fn show(
    ui: &mut egui::Ui,
    panel: &str,
    widgets: &mut [Widget],
    events: &mut Vec<(UiEvent, bool)>,
    images: &super::images::Textures,
    labels: Labels<'_>,
) {
    for widget in widgets {
        let event = match widget {
            Widget::Label { text } => {
                ui.label(labels.tr(text.as_str()));
                None
            }
            Widget::Password { id, text, value } => {
                ui.label(labels.tr(text.as_str()));
                ui.add(
                    egui::TextEdit::singleline(&mut rich::SecretBuffer(&mut value.0))
                        .password(true)
                        .id_source(id.as_str())
                        .desired_width(ui.available_width().clamp(1., 220.)),
                )
                .changed()
                .then(|| (id.clone(), json!(value.0), false))
            }
            Widget::Table {
                id,
                columns,
                rows,
                selected,
                height,
            } => rich::table(ui, id, columns, rows, selected, *height, labels)
                .map(|value| (id.clone(), value, false)),
            Widget::Tree {
                id,
                nodes,
                selected,
            } => {
                let mut clicked = None;
                ui.push_id(id.as_str(), |ui| {
                    rich::tree(ui, nodes, selected, &mut clicked, labels)
                });
                clicked.map(|value| (id.clone(), json!(value), false))
            }
            Widget::Tabs { id, selected, tabs } => {
                let mut changed = false;
                ui.push_id(id.as_str(), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for tab in tabs.iter() {
                            if ui
                                .selectable_label(selected == &tab.id, labels.tr(&tab.title))
                                .clicked()
                                && selected != &tab.id
                            {
                                *selected = tab.id.clone();
                                changed = true;
                            }
                        }
                    });
                    if let Some(tab) = tabs.iter_mut().find(|t| &t.id == selected) {
                        ui.push_id(&tab.id, |ui| {
                            show(ui, panel, &mut tab.children, events, images, labels)
                        });
                    }
                });
                changed.then(|| (id.clone(), json!(selected), false))
            }
            Widget::Button { id, text, enabled } => ui
                .add_enabled(*enabled, egui::Button::new(labels.tr(text.as_str())))
                .clicked()
                .then(|| (id.clone(), Value::Null, true)),
            Widget::Bool { id, text, value } => ui
                .checkbox(value, labels.tr(text.as_str()))
                .changed()
                .then(|| (id.clone(), json!(*value), false)),
            Widget::Number {
                id,
                text,
                value,
                min,
                max,
            } => {
                let mut changed = false;
                ui.horizontal_wrapped(|ui| {
                    ui.label(labels.tr(text.as_str()));
                    changed = ui
                        .add(
                            crate::numeric::Value::new(value)
                                .clamp_range(*min..=*max)
                                .speed(0.1)
                                .max_decimals(6),
                        )
                        .changed();
                });
                changed.then(|| (id.clone(), json!(*value), false))
            }
            Widget::Text { id, text, value } => {
                let mut changed = false;
                ui.vertical(|ui| {
                    ui.label(labels.tr(text.as_str()));
                    changed = ui
                        .add(
                            egui::TextEdit::singleline(value)
                                .id_source(id.as_str())
                                .desired_width(ui.available_width().clamp(1., 360.)),
                        )
                        .changed();
                });
                changed.then(|| (id.clone(), json!(value), false))
            }
            Widget::Choice {
                id,
                text,
                value,
                options,
            } => {
                let old = value.clone();
                ui.label(labels.tr(text.as_str()));
                let caption = labels.tr(options
                    .iter()
                    .find(|(k, _)| k == value)
                    .map_or(value.as_str(), |(_, s)| s.as_str()));
                let width = if ui.layout().main_dir().is_horizontal() {
                    ui.spacing().combo_width
                } else {
                    ui.available_width().clamp(1., 360.)
                };
                egui::ComboBox::from_id_source(id.as_str())
                    .width(width)
                    .selected_text(crate::theme::rows::combo(ui, &caption))
                    .touch_show_ui(ui, |ui| {
                        for (key, label) in options {
                            ui.selectable_value(value, key.clone(), labels.tr(label.as_str()));
                        }
                    });
                (*value != old).then(|| (id.clone(), json!(value), false))
            }
            Widget::Group {
                id,
                title,
                children,
            } => {
                egui::CollapsingHeader::new(labels.tr(title.as_str()))
                    .id_source(id.as_str())
                    .show(ui, |ui| show(ui, panel, children, events, images, labels));
                None
            }
            Widget::Curve { id, points } => ui
                .push_id(id.as_str(), |ui| curve(ui, points))
                .inner
                .then(|| (id.clone(), json!(points), false)),
            Widget::Gradient { id, colors } => ui
                .push_id(id.as_str(), |ui| gradient(ui, colors))
                .inner
                .then(|| (id.clone(), json!(colors), false)),
            Widget::ActionRow { children } => {
                let mut hit = None;
                ui.horizontal(|ui| {
                    let count = children.len().max(1) as f32;
                    let width =
                        (ui.available_width() - ui.spacing().item_spacing.x * (count - 1.)) / count;
                    for child in children {
                        if let Widget::Button { id, text, enabled } = child
                            && crate::theme::rows::caption_button(
                                ui,
                                text,
                                labels.tr(text),
                                *enabled,
                                false,
                                width,
                            )
                            .clicked()
                        {
                            hit = Some((id.clone(), Value::Null, true));
                        }
                    }
                });
                hit
            }
            Widget::Row { children } => {
                ui.horizontal_wrapped(|ui| show(ui, panel, children, events, images, labels));
                None
            }
            Widget::Column { children } => {
                ui.vertical(|ui| show(ui, panel, children, events, images, labels));
                None
            }
            Widget::InteractiveCanvas {
                id,
                height,
                fps,
                transform,
                layers,
            } => canvas::show(ui, id, *height, *fps, *transform, layers, images)
                .map(|value| (id.clone(), value, false)),
            Widget::Canvas { height, layers } => {
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width().max(1.), *height),
                    egui::Sense::hover(),
                );
                ui.painter().rect_filled(rect, 3., crate::theme::base());
                super::drawing::paint(
                    ui.painter(),
                    rect,
                    &phistudio_sdk::Viewport {
                        size: [rect.width(), rect.height()],
                        timeline: None,
                    },
                    layers,
                    images,
                );
                None
            }
        };
        if let Some((widget, value, document)) = event {
            events.push((
                UiEvent {
                    panel: panel.into(),
                    widget,
                    value,
                },
                document,
            ));
        }
    }
}

fn curve(ui: &mut egui::Ui, points: &mut [[f32; 2]]) -> bool {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width().max(1.), 136.),
        egui::Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4., crate::theme::base());
    let area = rect.shrink2(egui::vec2(8_f32.min(rect.width() * 0.25), 8.));
    let pos = |[x, y]: [f32; 2]| {
        egui::pos2(
            area.left() + x * area.width(),
            area.bottom() - y * area.height(),
        )
    };
    let mut changed = false;
    for i in 0..points.len() {
        let response = ui.interact(
            egui::Rect::from_center_size(pos(points[i]), egui::Vec2::splat(28.)).intersect(rect),
            ui.id().with(i),
            egui::Sense::drag(),
        );
        if response.dragged()
            && let Some(p) = response.interact_pointer_pos()
        {
            let min = if i == 0 { 0. } else { points[i - 1][0] };
            let max = points.get(i + 1).map_or(1., |p| p[0]);
            points[i] = [
                ((p.x - area.left()) / area.width()).clamp(min, max),
                ((area.bottom() - p.y) / area.height()).clamp(0., 1.),
            ];
        }
        changed |= response.drag_released();
        painter.circle_filled(pos(points[i]), 5., crate::theme::accent());
    }
    for p in points.windows(2) {
        painter.line_segment([pos(p[0]), pos(p[1])], (2., crate::theme::accent()));
    }
    changed
}
fn gradient(ui: &mut egui::Ui, colors: &mut [[u8; 4]]) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        for color in colors.iter_mut() {
            changed |= ui.color_edit_button_srgba_unmultiplied(color).changed();
        }
    });
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width().max(1.), 18.),
        egui::Sense::hover(),
    );
    let mut mesh = egui::Mesh::default();
    for (i, &[r, g, b, a]) in colors.iter().enumerate() {
        let x = rect.left() + rect.width() * i as f32 / (colors.len() - 1) as f32;
        for y in [rect.top(), rect.bottom()] {
            mesh.colored_vertex(
                egui::pos2(x, y),
                egui::Color32::from_rgba_unmultiplied(r, g, b, a),
            );
        }
        let n = i as u32 * 2;
        if n > 0 {
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n, n - 1, n + 1);
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
    changed
}
