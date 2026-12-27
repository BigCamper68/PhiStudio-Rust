//! Small vector marks for the bundled tools, drawn at the current UI scale.
use crate::theme;
use egui::{Painter, Rect, Shape, Stroke, vec2};

pub(super) fn paint(p: &Painter, rect: Rect, id: &str) {
    let color = match id {
        "studio.hands" | "studio.particles" => theme::flick(),
        "studio.pattern" | "studio.motion" | "studio.beat" => theme::tap(),
        "studio.difficulty" | "studio.image" => theme::drag(),
        _ => theme::accent(),
    };
    p.rect_filled(rect, 5., theme::panel());
    let at = |x, y| rect.center() + vec2(x, y);
    let stroke = Stroke::new(2_f32, color);
    let path = |pts: &[(f32, f32)]| {
        p.add(Shape::line(
            pts.iter().map(|&(x, y)| at(x, y)).collect(),
            stroke,
        ));
    };
    match id {
        "phistudio.chart-linter" => {
            p.circle_stroke(at(0., 0.), 15., stroke);
            path(&[(-8., 0.), (-2., 6.), (9., -6.)]);
        }
        "studio.hands" => {
            for (x, y) in [(-8., 5.), (8., -5.)] {
                p.circle_stroke(at(x, y), 7., stroke);
                p.circle_filled(at(x, y), 3., color);
            }
        }
        "studio.difficulty" => {
            for (x, h) in [(-12., 9.), (-4., 19.), (4., 14.), (12., 27.)] {
                p.rect_filled(
                    Rect::from_min_size(at(x - 2.5, 13. - h), vec2(5., h)),
                    1.,
                    color,
                );
            }
        }
        "studio.beat" => path(&[
            (-18., 0.),
            (-10., 0.),
            (-5., -12.),
            (2., 13.),
            (8., -5.),
            (12., 0.),
            (18., 0.),
        ]),
        "studio.easing" | "studio.motion" => {
            let points = (0..=32)
                .map(|i| {
                    let x = i as f32 / 32.;
                    let y = if id == "studio.motion" {
                        (x * std::f32::consts::TAU).sin()
                    } else {
                        2. * x * x * (3. - 2. * x) - 1.
                    };
                    at(x * 32. - 16., -y * 11.)
                })
                .collect::<Vec<_>>();
            p.circle_filled(points[0], 3., color);
            p.circle_filled(points[32], 3., color);
            p.add(Shape::line(points, stroke));
        }
        "studio.particles" => {
            for (x, y, r) in [
                (-12., -7., 3.),
                (2., -12., 2.),
                (13., -4., 4.),
                (-1., 1., 5.),
                (-11., 12., 2.),
                (9., 11., 3.),
            ] {
                p.circle_filled(at(x, y), r, color);
            }
        }
        "studio.pattern" => {
            for (x, y) in [(-11., 10.), (0., 0.), (11., -10.)] {
                p.rect_filled(Rect::from_center_size(at(x, y), vec2(12., 5.)), 1., color);
            }
        }
        "studio.image" => {
            p.rect_stroke(rect.shrink(11.), 3., stroke, egui::StrokeKind::Middle);
            p.circle_filled(at(7., -7.), 3., color);
            path(&[(-15., 8.), (-5., -4.), (2., 5.), (7., 1.), (15., 10.)]);
        }
        _ => {
            for x in [-8., 8.] {
                for y in [-8., 8.] {
                    p.rect_stroke(
                        Rect::from_center_size(at(x, y), vec2(11., 11.)),
                        2.,
                        stroke,
                        egui::StrokeKind::Middle,
                    );
                }
            }
        }
    }
}
