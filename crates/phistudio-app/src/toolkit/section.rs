//! Tools disclosures share state between the sidebar and floating window.
//! Keys are independent of translations, page order and the current selection.
use crate::{theme::*, workbench::Workbench};
use egui::{Align2, Id, Sense, Shape, Stroke, StrokeKind, TextStyle, Ui, vec2};

pub(crate) struct Section {
    id: Id,
    title: String,
    summary: String,
    expanded: bool,
    reveal: bool,
}

impl Workbench {
    pub(crate) fn tool_section(&self, key: &str, title: &str) -> Section {
        Section {
            id: Id::unique(("tools-section", key)),
            title: self.ui_section_title(key, title),
            summary: String::new(),
            expanded: true,
            reveal: false,
        }
    }
}
impl Section {
    pub(crate) fn collapsed(mut self) -> Self {
        self.expanded = false;
        self
    }

    pub(crate) fn summary(mut self, summary: impl Into<String>) -> Self {
        self.summary = summary.into();
        self
    }

    pub(crate) fn reveal(mut self, reveal: bool) -> Self {
        self.reveal = reveal;
        self
    }

    pub(crate) fn show(self, ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
        let id = self.id;
        ui.push_id(id, |ui| {
            let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(self.expanded);
            let label = self.title;
            let width = ui.available_width().max(1.);
            let font = TextStyle::Button.resolve(ui.style());
            let title = ui
                .painter()
                .layout(label.clone(), font, text(), (width - 36.).max(1.));
            let size = vec2(width, (title.size().y + 12.).max(34.));
            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
            if self.reveal || response.clicked() {
                open = self.reveal || !open;
                ui.data_mut(|d| d.insert_temp(id, open));
            }
            if self.reveal {
                response.scroll_to_me(Some(egui::Align::TOP));
            }
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), open, &label)
            });
            if ui.is_rect_visible(rect) {
                let p = ui.painter_at(rect);
                let hot = response.hovered() || response.has_focus();
                let fill = if open {
                    blend(raised(), accent(), 0.13)
                } else {
                    title_fill()
                };
                let edge = if hot {
                    accent()
                } else if open {
                    blend(border(), accent(), 0.38)
                } else {
                    border()
                };
                p.rect(
                    rect,
                    4.,
                    if hot {
                        blend(fill, accent(), 0.10)
                    } else {
                        fill
                    },
                    Stroke::new(1., edge),
                    StrokeKind::Inside,
                );
                p.galley(
                    rect.left_center() + vec2(9., -title.size().y * 0.5),
                    title.clone(),
                    text(),
                );
                let c = rect.right_center() - vec2(14., 0.);
                let points = if open {
                    vec![c + vec2(-4., -2.), c + vec2(0., 2.), c + vec2(4., -2.)]
                } else {
                    vec![c + vec2(-2., -4.), c + vec2(2., 0.), c + vec2(-2., 4.)]
                };
                p.add(Shape::line(
                    points,
                    Stroke::new(1.5, if open { text() } else { caption() }),
                ));
                if !open && !self.summary.is_empty() {
                    let detail = p.layout_no_wrap(
                        self.summary,
                        TextStyle::Small.resolve(ui.style()),
                        caption(),
                    );
                    if title.size().x + detail.size().x + 46. <= width {
                        let pos = Align2::RIGHT_CENTER
                            .anchor_size(c - vec2(13., 0.), detail.size())
                            .min;
                        p.galley(pos, detail, caption());
                    }
                }
            }
            if open {
                ui.push_id("fields", body);
                ui.add_space(3.);
            }
        });
    }
}

pub(crate) fn primary(ui: &mut Ui, key: &str, enabled: bool) -> egui::Response {
    ButtonKind::Primary.sized(ui, key, vec2(ui.available_width(), 36.), enabled)
}
