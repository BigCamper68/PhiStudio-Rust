//! Shared drawing primitives for the speed and custom easing editors.
use crate::{
    i18n::tr,
    theme::{self, ButtonKind, rows},
};
use egui::{Align2, Color32, Mesh, Painter, Pos2, Response, Shape, Stroke, Ui, pos2, vec2};

pub(crate) fn tool(ui: &mut Ui, key: &str, width: f32, active: bool) -> Response {
    let label = tr(key);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), active, &label)
    });
    let kind = if matches!(key, "Play" | "Pause") {
        ButtonKind::Primary
    } else if active {
        ButtonKind::Toggle
    } else {
        ButtonKind::Ghost
    };
    let fg = kind.paint(ui, &response);
    let ink = if key == "Delete point" && ui.is_enabled() {
        theme::flick()
    } else if active {
        if key == "Erase" {
            theme::flick()
        } else {
            theme::accent()
        }
    } else {
        fg
    };
    let painter = ui.painter_at(rect);
    let mut center = rect.center();
    if width > 32. {
        center.x = rect.left() + 15.;
        painter.text(
            center + vec2(13., 0.),
            Align2::LEFT_CENTER,
            &label,
            egui::TextStyle::Button.resolve(ui.style()),
            ink,
        );
    }
    let p = |x, y| center + vec2(x, y);
    let stroke = Stroke::new(1.6, ink);
    let line = |v| {
        painter.add(Shape::line(v, stroke));
    };
    match key {
        "Edit point" => {
            line(vec![p(-8., 5.), p(-2., -3.), p(8., 3.)]);
            painter.circle_filled(p(-2., -3.), 3.8, theme::base());
            painter.circle_stroke(p(-2., -3.), 3., stroke);
        }
        "Select" => {
            line(vec![
                p(-6., -8.),
                p(6., 1.),
                p(0., 2.),
                p(-3., 8.),
                p(-6., -8.),
            ]);
            painter.line_segment([p(0., 2.), p(5., 8.)], stroke);
        }
        "Multiple selection" => {
            line(vec![p(-8., 4.), p(-8., -8.), p(4., -8.)]);
            painter.rect_stroke(
                egui::Rect::from_min_max(p(-4., -4.), p(8., 8.)),
                1.5,
                stroke,
                egui::StrokeKind::Middle,
            );
            line(vec![p(-2., 2.), p(1., 5.), p(6., -1.)]);
        }
        "Pan" => {
            for sign in [-1., 1.] {
                let t = sign * 8.;
                line(vec![p(0., 0.), p(t, 0.)]);
                line(vec![p(t * 0.6, -3.), p(t, 0.), p(t * 0.6, 3.)]);
                line(vec![p(0., 0.), p(0., t)]);
                line(vec![p(-3., t * 0.6), p(0., t), p(3., t * 0.6)]);
            }
        }
        "Erase" => {
            painter.add(Shape::closed_line(
                vec![p(-7., 2.), p(2., -7.), p(7., -2.), p(-1., 6.), p(-3., 6.)],
                stroke,
            ));
            painter.line_segment([p(-3., -2.), p(2., 3.)], stroke);
            painter.line_segment([p(-1., 6.), p(7., 6.)], stroke);
        }
        "Fit graph" => {
            for x in [-1., 1.] {
                for y in [-1., 1.] {
                    line(vec![
                        p(x * 3., y * 7.),
                        p(x * 7., y * 7.),
                        p(x * 7., y * 3.),
                    ]);
                }
            }
        }
        "Play" => {
            painter.add(Shape::convex_polygon(
                vec![p(-5., -7.), p(7., 0.), p(-5., 7.)],
                ink,
                Stroke::NONE,
            ));
        }
        "Pause" => {
            for x in [-3., 3.] {
                painter.line_segment([p(x, -6.), p(x, 6.)], Stroke::new(3., ink));
            }
        }
        "Loop range" => {
            for s in [-1., 1.] {
                line(vec![
                    p(-7. * s, 2. * s),
                    p(-7. * s, -2. * s),
                    p(-4. * s, -5. * s),
                    p(6. * s, -5. * s),
                ]);
                line(vec![
                    p(3. * s, -8. * s),
                    p(6. * s, -5. * s),
                    p(3. * s, -2. * s),
                ]);
            }
        }
        _ => {
            rows::glyph(&painter, center, key, ink);
        }
    }
    response.on_hover_text(label)
}

// Split the fill at zero so a crossing segment never creates a folded quad.
pub(crate) fn shade(p: &Painter, points: &[Pos2], zero: f32) {
    let mut mesh = Mesh::default();
    let color = theme::accent().gamma_multiply(0.2);
    let mut segment = |a: Pos2, b: Pos2| {
        let i = mesh.vertices.len() as u32;
        mesh.colored_vertex(a, color);
        mesh.colored_vertex(b, color);
        mesh.colored_vertex(pos2(a.x, zero), Color32::TRANSPARENT);
        mesh.colored_vertex(pos2(b.x, zero), Color32::TRANSPARENT);
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i + 1, i + 2, i + 3);
    };
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if (a.y - zero) * (b.y - zero) < 0. {
            let crossing = pos2(a.x + (b.x - a.x) * (zero - a.y) / (b.y - a.y), zero);
            segment(a, crossing);
            segment(crossing, b);
        } else {
            segment(a, b);
        }
    }
    p.add(Shape::mesh(mesh));
}
