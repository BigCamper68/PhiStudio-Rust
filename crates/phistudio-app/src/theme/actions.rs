//! Fixed-size controls for actions that must remain reachable on narrow displays.
use super::*;
use egui::{Rect, Response, Ui, vec2};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Save,
    Sidebar,
    Preview,
    Properties,
    Line(usize),
    Undo,
    Redo,
}

impl Action {
    pub(crate) fn button(self, ui: &mut Ui, size: Vec2, active: bool, enabled: bool) -> Response {
        let label = crate::i18n::tr(match self {
            Self::Save => "Save",
            Self::Sidebar => "Sidebar",
            Self::Preview => "Preview",
            Self::Properties => "Properties",
            Self::Line(_) => "Current line",
            Self::Undo => "Undo",
            Self::Redo => "Redo",
        });
        let response = ui.add_enabled(enabled, |ui: &mut Ui| {
            let (_, response) = ui.allocate_exact_size(size, egui::Sense::click());
            let kind = if active && self == Self::Sidebar {
                ButtonKind::Toggle
            } else {
                ButtonKind::Ghost
            };
            kind.paint(ui, &response);
            response
        });
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &label));
        let color = if !enabled {
            muted().gamma_multiply(0.5)
        } else if active || response.hovered() {
            accent()
        } else {
            text()
        };
        let mut c = response.rect.center();
        if self == Self::Save && size.x > 36. {
            c.x = response.rect.left() + 15.;
            ui.painter_at(response.rect).text(
                c + vec2(14., 0.),
                egui::Align2::LEFT_CENTER,
                &label,
                egui::TextStyle::Button.resolve(ui.style()),
                color,
            );
        }
        let p = |x, y| c + vec2(x, y);
        let painter = ui.painter_at(response.rect);
        let stroke = Stroke::new(1.6_f32, color);
        let frame = Rect::from_center_size(c, vec2(19., 15.));
        match self {
            Self::Sidebar => {
                painter.rect_stroke(frame, 2., stroke, egui::StrokeKind::Middle);
                painter.line_segment([p(2., -7.), p(2., 7.)], stroke);
                if active {
                    painter.rect_filled(Rect::from_min_max(p(4., -5.), p(7., 5.)), 0., color);
                }
            }
            Self::Preview => {
                painter.rect_stroke(frame, 2., stroke, egui::StrokeKind::Middle);
                painter.add(egui::Shape::convex_polygon(
                    vec![p(-2., -4.), p(4., 0.), p(-2., 4.)],
                    color,
                    Stroke::NONE,
                ));
            }
            Self::Line(index) => {
                let font = FontId::proportional(if index < 100 { 13. } else { 11. });
                painter.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    format!("L{index}"),
                    font,
                    color,
                );
            }
            Self::Properties => {
                for (x, y) in [(-3., -6.), (4., 0.), (-1., 6.)] {
                    painter.line_segment([p(-9., y), p(9., y)], stroke);
                    painter.circle_filled(p(x, y), 2.4, color);
                }
            }
            Self::Save => {
                painter.add(egui::Shape::closed_line(
                    vec![p(-8., -8.), p(4., -8.), p(8., -4.), p(8., 8.), p(-8., 8.)],
                    stroke,
                ));
                painter.line_segment([p(-4., -4.), p(2., -4.)], stroke);
                painter.rect_stroke(
                    Rect::from_min_max(p(-4., 1.), p(4., 8.)),
                    1.,
                    stroke,
                    egui::StrokeKind::Middle,
                );
            }
            Self::Undo | Self::Redo => {
                let sign: f32 = if self == Self::Redo { -1. } else { 1. };
                let p = |x, y| c + vec2(x * sign, y);
                painter.add(egui::Shape::line(
                    vec![
                        p(-8., -3.),
                        p(3., -3.),
                        p(7., -1.),
                        p(8., 3.),
                        p(6., 6.),
                        p(3., 7.),
                        p(-3., 7.),
                    ],
                    stroke,
                ));
                painter.add(egui::Shape::line(
                    vec![p(-3., -8.), p(-8., -3.), p(-3., 2.)],
                    stroke,
                ));
            }
        }
        if matches!(self, Self::Save | Self::Undo | Self::Redo) {
            response
        } else {
            response.on_hover_text(label)
        }
    }
}
