//! Button visuals are independent of the action and its availability.
use super::*;
use Presentation::*;

#[derive(Clone, Copy)]
pub(crate) struct Face {
    pub(super) kind: Presentation,
    pub(super) custom: bool,
    pub(super) width: Option<phistudio_sdk::ButtonWidth>,
    pub(super) align: Option<phistudio_sdk::CaptionAlign>,
    pub(super) symbol: &'static str,
    pub(super) tint: Option<Color32>,
}
impl Face {
    pub(super) fn new(node: &UiNode, sidebar: bool) -> Self {
        let kind = match node.style.presentation.unwrap_or_default() {
            Auto if sidebar => Sidebar,
            Auto => Original,
            kind => kind,
        };
        Self {
            kind,
            custom: node.style.icon.is_some()
                || node.style.color.is_some()
                || node.style.title.is_some()
                || node.style.background.is_some()
                || node.style.pressed.is_some()
                || node.style.animation.is_some()
                || node.style.opacity.is_some(),
            tint: node.style.color.map(color),
            width: node.style.width,
            align: node.style.align,
            symbol: [
                "Cut",
                "Highlight",
                "Reset",
                "Undo",
                "Copy",
                "Paste at cursor",
                "Delete",
                "Apply",
                "Append keyframe",
            ]
            .into_iter()
            .find(|k| Some(*k) == node.style.symbol.as_deref())
            .unwrap_or("Highlight"),
        }
    }
    pub(crate) fn stock(self) -> bool {
        self.original() && !self.custom
    }
    pub(crate) fn original(self) -> bool {
        self.kind == Original && self.width.is_none() && self.align.is_none()
    }
    pub(crate) fn check(
        self,
        ui: &mut Ui,
        state: &mut bool,
        label: String,
        enabled: bool,
    ) -> egui::Response {
        if self.original() {
            return ui.add_enabled(enabled, |ui: &mut Ui| {
                crate::theme::checkbox(ui, state, label)
            });
        }
        let mut r = self.draw(ui, label, enabled, *state);
        if r.clicked() {
            *state = !*state;
            r.mark_changed();
        }
        r
    }
    pub(crate) fn select(
        self,
        ui: &mut Ui,
        label: String,
        enabled: bool,
        active: bool,
    ) -> egui::Response {
        Self {
            kind: if self.original() { Text } else { self.kind },
            ..self
        }
        .draw(ui, label, enabled, active)
    }
    pub(crate) fn draw(
        self,
        ui: &mut Ui,
        label: String,
        enabled: bool,
        active: bool,
    ) -> egui::Response {
        let rich = |s: &str| {
            let r = RichText::new(s);
            if let Some(c) = self.tint {
                r.color(c)
            } else {
                r
            }
        };
        match self.kind {
            Sidebar if self.width.is_none() && self.align.is_none() && self.tint.is_none() => {
                rows::caption_button(ui, "", label, enabled, true, ui.available_width())
            }
            Toggle if self.width.is_none() && self.align.is_none() => ui.add_enabled(
                enabled,
                egui::Checkbox::new(&mut active.clone(), rich(&label)),
            ),
            Text | MenuItem if self.width.is_none() && self.align.is_none() => {
                ui.add_enabled(enabled, egui::Button::selectable(active, rich(&label)))
            }
            kind if matches!(kind, Round | Icon | IconText | Dropdown | Sidebar)
                || self.width.is_some()
                || self.align.is_some() =>
            {
                use phistudio_sdk::{ButtonWidth, CaptionAlign};
                let icon = matches!(self.kind, Round | Icon | IconText);
                let only = matches!(self.kind, Round | Icon);
                let extra = if icon || matches!(self.kind, Toggle | Sidebar | Dropdown) {
                    40.
                } else {
                    16.
                };
                let text = if only { String::new() } else { label.clone() };
                let width = if only {
                    36.
                } else {
                    ui.painter()
                        .layout_no_wrap(
                            text.clone(),
                            ui.style()
                                .override_font_id
                                .clone()
                                .unwrap_or_else(|| egui::TextStyle::Button.resolve(ui.style())),
                            ui.visuals().text_color(),
                        )
                        .size()
                        .x
                        + extra
                };
                let width = match self.width {
                    Some(ButtonWidth::Fixed(w)) => w,
                    Some(ButtonWidth::Fill) => ui.available_width(),
                    None if self.kind == Sidebar => ui.available_width(),
                    _ => width,
                };
                let response = ui.add_enabled(enabled, |ui: &mut Ui| {
                    let (rect, r) = ui.allocate_exact_size(
                        egui::vec2(
                            width.min(ui.available_width().max(1.)),
                            ui.spacing().interact_size.y.max(36.),
                        ),
                        egui::Sense::click(),
                    );
                    let v = ui.style().interact(&r);
                    let painter = ui.painter_at(rect);
                    let c = self
                        .tint
                        .unwrap_or_else(|| if active { accent() } else { v.text_color() });
                    if !matches!(self.kind, Text | MenuItem) || active || r.hovered() {
                        ui.painter().rect(
                            rect,
                            if self.kind == Round {
                                18.
                            } else {
                                f32::from(v.corner_radius.nw)
                            },
                            v.weak_bg_fill,
                            v.bg_stroke,
                            egui::StrokeKind::Middle,
                        );
                    }
                    let center = egui::pos2(
                        if only {
                            rect.center().x
                        } else if icon {
                            rect.left() + 18.
                        } else {
                            rect.right() - 14.
                        },
                        rect.center().y,
                    );
                    if icon {
                        rows::glyph(&painter, center, self.symbol, c);
                    } else if self.kind == Toggle {
                        painter.circle_stroke(center, 7., (1.5, c));
                        if active {
                            painter.circle_filled(center, 4., c);
                        }
                    } else if self.kind == Sidebar {
                        painter.text(
                            center,
                            egui::Align2::CENTER_CENTER,
                            "›",
                            ui.style()
                                .override_font_id
                                .clone()
                                .unwrap_or_else(|| egui::TextStyle::Button.resolve(ui.style())),
                            c,
                        );
                    } else if self.kind == Dropdown {
                        painter.add(egui::Shape::convex_polygon(
                            vec![
                                center + egui::vec2(-5., -3.),
                                center + egui::vec2(5., -3.),
                                center + egui::vec2(0., 3.),
                            ],
                            c,
                            egui::Stroke::NONE,
                        ));
                    }
                    if !only {
                        let g = rows::single_line(
                            ui,
                            &text,
                            rect.width() - extra,
                            ui.style()
                                .override_font_id
                                .clone()
                                .unwrap_or_else(|| egui::TextStyle::Button.resolve(ui.style())),
                            c,
                        );
                        painter.galley(
                            rect.left_center()
                                + egui::vec2(
                                    {
                                        let start = if icon { 32. } else { 8. };
                                        let gap = (rect.width() - extra - g.size().x).max(0.);
                                        start
                                            + match self.align.unwrap_or(CaptionAlign::Left) {
                                                CaptionAlign::Left => 0.,
                                                CaptionAlign::Center => gap * 0.5,
                                                CaptionAlign::Right => gap,
                                            }
                                    },
                                    -g.size().y * 0.5,
                                ),
                            g,
                            egui::Color32::WHITE,
                        );
                    }
                    r
                });
                response.on_hover_text(label)
            }
            _ => ui.add_enabled(enabled, egui::Button::new(rich(&label))),
        }
    }
}
