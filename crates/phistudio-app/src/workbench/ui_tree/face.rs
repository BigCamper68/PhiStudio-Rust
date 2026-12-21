//! Button visuals are independent of the action and its availability.
use super::*;
use Presentation::*;

#[derive(Clone, Copy)]
pub(crate) struct Face {
    pub(super) kind: Presentation,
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
            tint: node.style.color.map(color),
        }
    }
    pub(crate) fn original(self) -> bool {
        self.kind == Original
    }
    pub(crate) fn check(
        self,
        ui: &mut Ui,
        state: &mut bool,
        label: String,
        enabled: bool,
    ) -> egui::Response {
        if self.original() {
            return ui.add_enabled(enabled, egui::Checkbox::new(state, label));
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
            Sidebar => rows::caption_button(ui, "", label, enabled, true, ui.available_width()),
            Toggle => ui.add_enabled(
                enabled,
                egui::Checkbox::new(&mut active.clone(), rich(&label)),
            ),
            Text | MenuItem => {
                ui.add_enabled(enabled, egui::SelectableLabel::new(active, rich(&label)))
            }
            Round | Icon | IconText | Dropdown => {
                let icon = matches!(self.kind, Round | Icon | IconText);
                let only = matches!(self.kind, Round | Icon);
                let text = if only { String::new() } else { label.clone() };
                let width = if only {
                    36.
                } else {
                    ui.painter()
                        .layout_no_wrap(
                            text.clone(),
                            egui::TextStyle::Button.resolve(ui.style()),
                            ui.visuals().text_color(),
                        )
                        .size()
                        .x
                        + 40.
                };
                let response = ui.add_enabled(enabled, |ui: &mut Ui| {
                    let (rect, r) = ui.allocate_exact_size(
                        egui::vec2(width.min(ui.available_width().max(36.)), 36.),
                        egui::Sense::click(),
                    );
                    let v = ui.style().interact(&r);
                    let painter = ui.painter_at(rect);
                    let c = self
                        .tint
                        .unwrap_or_else(|| if active { accent() } else { v.text_color() });
                    painter.rect(
                        rect,
                        if self.kind == Round {
                            18.
                        } else {
                            v.rounding.nw
                        },
                        v.weak_bg_fill,
                        v.bg_stroke,
                    );
                    let center = egui::pos2(
                        if icon {
                            rect.left() + 18.
                        } else {
                            rect.right() - 14.
                        },
                        rect.center().y,
                    );
                    if icon {
                        painter.circle_stroke(center, 7., (1.6, c));
                        painter.circle_filled(center, 2.5, c);
                    } else {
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
                            rect.width() - 40.,
                            egui::TextStyle::Button.resolve(ui.style()),
                            c,
                        );
                        painter.galley(
                            rect.left_center()
                                + egui::vec2(if icon { 32. } else { 8. }, -g.size().y * 0.5),
                            g,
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
