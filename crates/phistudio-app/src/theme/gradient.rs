//! Draw the theme background on editor surfaces and in the settings preview.
use egui::{Color32, Context, Id, Mesh, Painter, Pos2, Rect, Shape, Vec2, ecolor::Hsva, vec2};
use phistudio_core::{GradientAnimation, GradientAnimationMode, GradientFill, ThemeGradient};
use std::f32::consts::TAU;
use std::time::Duration;

const START: &str = "theme-gradient-start";
const RADIAL_SIDES: usize = 64;
const CONIC_SIDES: usize = 192;

pub(crate) fn update_clock(ctx: &Context, gradient: &ThemeGradient) {
    let time = ctx.input(|input| input.time);
    ctx.data_mut(|data| {
        let id = Id::unique(START);
        if gradient.enabled && gradient.animation.enabled {
            data.get_temp_mut_or_insert_with(id, || time);
        } else {
            data.remove::<f64>(id);
        }
    });
}

fn hue_shift(animation: &GradientAnimation, elapsed: f64) -> f32 {
    let phase = (elapsed / f64::from(animation.seconds)).rem_euclid(1.) as f32;
    let shift = match animation.mode {
        GradientAnimationMode::Cycle => phase,
        GradientAnimationMode::Oscillate => (TAU * phase).sin() * animation.hue_swing / 360.,
    };
    if animation.reversed { -shift } else { shift }
}

pub(crate) fn paint(painter: &Painter, rect: Rect, gradient: &ThemeGradient) {
    let painter = painter.with_clip_rect(rect);
    painter.rect_filled(rect, 0., super::base());
    if !gradient.enabled || gradient.opacity == 0. || !rect.is_positive() {
        return;
    }
    let hue = if gradient.animation.enabled {
        let ctx = painter.ctx();
        let now = ctx.input(|input| input.time);
        let start = ctx.data_mut(|data| data.get_temp::<f64>(Id::unique(START)));
        ctx.request_repaint_after(Duration::from_millis(33));
        hue_shift(&gradient.animation, now - start.unwrap_or(now))
    } else {
        0.
    };
    painter.add(Shape::mesh(mesh(rect, gradient, hue)));
}

fn stops(gradient: &ThemeGradient, hue: f32) -> Vec<(f32, Color32)> {
    let mut stops: Vec<_> = gradient
        .stops
        .iter()
        .map(|stop| {
            let [r, g, b, a] = stop.color;
            let rgba = [r, g, b, (f32::from(a) * gradient.opacity).round() as u8];
            let color = if hue == 0. {
                Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3])
            } else {
                let mut color = Hsva::from_srgba_unmultiplied(rgba);
                color.h = (color.h + hue).rem_euclid(1.);
                color.into()
            };
            (stop.position, color)
        })
        .collect();
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    if gradient.reversed {
        stops.reverse();
        for stop in &mut stops {
            stop.0 = 1. - stop.0;
        }
    }
    if stops[0].0 > 0. {
        stops.insert(0, (0., stops[0].1));
    }
    let last = stops[stops.len() - 1];
    if last.0 < 1. {
        stops.push((1., last.1));
    }
    stops
}

fn mesh(rect: Rect, gradient: &ThemeGradient, hue: f32) -> Mesh {
    let stops = stops(gradient, hue);
    let angle = gradient.angle.to_radians();
    let mut mesh = Mesh::default();
    let half = rect.size() * 0.5;
    let direction = |a: f32| vec2(a.cos(), a.sin());
    match gradient.fill {
        GradientFill::Linear => {
            let axis = direction(angle);
            let across = axis.rot90();
            let reach = half.dot(axis.abs());
            let side = across * half.dot(across.abs());
            for pair in stops.windows(2) {
                let [(low, a), (high, b)] = [pair[0], pair[1]];
                let start = rect.center() + axis * ((2. * low - 1.) * reach);
                let end = rect.center() + axis * ((2. * high - 1.) * reach);
                quad(
                    &mut mesh,
                    [start - side, start + side, end - side, end + side],
                    [a, a, b, b],
                );
            }
        }
        GradientFill::Radial => {
            let [x, y] = gradient.center;
            let center = rect.min + rect.size() * vec2(x, y);
            let radius = farthest_corner(rect, center) / (TAU / (2 * RADIAL_SIDES) as f32).cos();
            let spokes: [Vec2; RADIAL_SIDES + 1] =
                std::array::from_fn(|i| direction(i as f32 * TAU / RADIAL_SIDES as f32));
            for pair in stops.windows(2) {
                let [(low, a), (high, b)] = [pair[0], pair[1]];
                let inner = radius * low;
                let outer = radius * high;
                for sector in spokes.windows(2) {
                    quad(
                        &mut mesh,
                        [
                            center + sector[0] * inner,
                            center + sector[1] * inner,
                            center + sector[0] * outer,
                            center + sector[1] * outer,
                        ],
                        [a, a, b, b],
                    );
                }
            }
        }
        GradientFill::Conic => {
            let center = rect.center();
            let radius = half.length() / (TAU / (2 * CONIC_SIDES) as f32).cos();
            for pair in stops.windows(2) {
                let [(low, a), (high, b)] = [pair[0], pair[1]];
                // Sample along the circumference. Matching colors on the two
                // radii of a thin sector keep the transition independent of radius.
                let count = ((high - low) * CONIC_SIDES as f32).ceil() as usize;
                for i in 0..count {
                    let t = (i as f32 + 0.5) / count as f32;
                    let ray = |step: usize| {
                        center
                            + direction(
                                angle + TAU * (low + (high - low) * step as f32 / count as f32),
                            ) * radius
                    };
                    let rgba = std::array::from_fn::<_, 4, _>(|channel| {
                        egui::lerp(f32::from(a[channel])..=f32::from(b[channel]), t).round() as u8
                    });
                    let color =
                        Color32::from_rgba_premultiplied(rgba[0], rgba[1], rgba[2], rgba[3]);
                    let first = mesh.vertices.len() as u32;
                    for pos in [center, ray(i), ray(i + 1)] {
                        mesh.colored_vertex(pos, color);
                    }
                    mesh.add_triangle(first, first + 1, first + 2);
                }
            }
        }
    }
    mesh
}

fn farthest_corner(rect: Rect, center: Pos2) -> f32 {
    let delta = (center - rect.center()).abs();
    (rect.size() * 0.5 + delta).length()
}

fn quad(mesh: &mut Mesh, positions: [Pos2; 4], colors: [Color32; 4]) {
    let first = mesh.vertices.len() as u32;
    for (pos, color) in positions.into_iter().zip(colors) {
        mesh.colored_vertex(pos, color);
    }
    mesh.add_triangle(first, first + 1, first + 2);
    mesh.add_triangle(first + 1, first + 3, first + 2);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{RawInput, pos2};

    #[test]
    fn linear_mesh_preserves_stop_positions_alpha_and_direction() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(200., 100.));
        let mut gradient = ThemeGradient {
            angle: 90.,
            opacity: 0.5,
            ..ThemeGradient::default()
        };
        gradient.stops[0].color[3] = 128;
        gradient.stops[0].position = 0.25;
        let drawn = mesh(rect, &gradient, 0.);
        assert_eq!(drawn.vertices[0].color.a(), 64);
        assert!((drawn.vertices[2].pos.y - 25.).abs() < 0.001);

        gradient.reversed = true;
        let drawn = mesh(rect, &gradient, 0.);
        assert_eq!(drawn.vertices[0].color.a(), 128);
        assert!((drawn.vertices[2].pos.y - 75.).abs() < 0.001);
    }

    #[test]
    fn circular_meshes_cover_portrait_and_landscape_bounds() {
        let mut gradient = ThemeGradient {
            center: [0.07, 0.84],
            ..Default::default()
        };
        for fill in [GradientFill::Radial, GradientFill::Conic] {
            gradient.fill = fill;
            for size in [vec2(350., 760.), vec2(873., 393.)] {
                let rect = Rect::from_min_size(pos2(24., 36.), size);
                let drawn = mesh(rect, &gradient, 0.);
                assert!(drawn.is_valid());
                assert!(drawn.calc_bounds().contains_rect(rect));
            }
        }
    }

    #[test]
    fn animation_runs_then_returns_to_the_saved_colors_when_stopped() {
        let ctx = Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(200., 100.));
        let mut gradient = ThemeGradient {
            enabled: true,
            ..Default::default()
        };
        gradient.animation.enabled = true;
        let frame = |time, gradient: &ThemeGradient| {
            let output = crate::gui::run_headless(
                ctx.clone(),
                RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| {
                    update_clock(ctx, gradient);
                    paint(
                        &ctx.layer_painter(egui::LayerId::background()),
                        rect,
                        gradient,
                    );
                },
            );
            output
                .shapes
                .into_iter()
                .find_map(|shape| match shape.shape {
                    Shape::Mesh(mesh) => Some(mesh.vertices[0].color),
                    _ => None,
                })
                .unwrap()
        };
        let original = frame(1., &gradient);
        assert_ne!(frame(4., &gradient), original);
        assert_eq!(frame(13., &gradient), original);
        gradient.animation.enabled = false;
        assert_eq!(frame(16., &gradient), original);
        gradient.animation.enabled = true;
        assert_eq!(frame(17., &gradient), original);
    }
}
