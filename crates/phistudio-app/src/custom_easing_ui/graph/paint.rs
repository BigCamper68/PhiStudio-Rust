//! Normalized time is horizontal. Values, including overshoot, stay unclamped.
use super::*;
use egui::{Align2, FontId, Painter, Shape, Stroke, StrokeKind};

pub(super) fn draw(ui: &egui::Ui, outer: Rect, view: View, state: &State) {
    let frame = ui.painter_at(outer);
    let rect = view.rect;
    frame.rect_filled(outer, 5., theme::base());
    frame.rect_stroke(
        outer,
        5.,
        Stroke::new(1., theme::border()),
        StrokeKind::Inside,
    );
    let plot = frame.with_clip_rect(rect);
    if state.draft.preserve_domain
        && let Some(request) = &state.request
        && request.domain != [0., 1.]
    {
        let [a, b] = request.domain.map(|x| view.point([x, 0.]).x);
        plot.rect_filled(
            Rect::from_x_y_ranges(a.min(b)..=a.max(b), rect.y_range()),
            0.,
            theme::accent().linear_multiply(0.08),
        );
    }
    if outer.height() >= 80. {
        axes(&frame, &plot, view);
    }
    let curve = &state.draft.curve;
    let markers = frame.with_clip_rect(rect.expand(10.));
    let mut badges = Vec::new();
    let mut caption = None;
    if state.draft.selected.len() == 1
        && let Some(i) = state.active_index().filter(|_| state.removable())
    {
        let node = &curve.nodes[i];
        let p = view.point(node.point());
        if rect.contains(p) && rect.height() > 64. {
            let text = format!("{:.3}  ·  {:.3}", node.x, node.y);
            let label = plot.layout_no_wrap(text, FontId::monospace(11.), theme::base());
            let size = label.size() + vec2(14., 8.);
            for (dx, dy) in [
                (0., -1.),
                (0., 1.),
                (-1., -1.),
                (1., 1.),
                (1., -1.),
                (-1., 1.),
            ] {
                let center = p + vec2(dx * (size.x * 0.5 + 6.), dy * (size.y * 0.5 + 16.));
                let candidate = Rect::from_center_size(center, size);
                if rect.contains_rect(candidate) {
                    badges.push(candidate);
                }
            }
            caption = Some(label);
        }
    }
    if let Ok(segments) = curve.segments() {
        let mut line = vec![view.point([0., 0.])];
        for (i, s) in segments.iter().enumerate() {
            if s.hold {
                line.push(view.point(s.points[3]));
                stroke(&plot, &mut line, view, &mut badges);
                let end = view.point(curve.nodes[i + 1].point());
                avoid(&mut badges, view.point(s.points[3]), end);
                plot.line_segment(
                    [view.point(s.points[3]), end],
                    Stroke::new(1., theme::muted()),
                );
                line.push(end);
            } else if s.linear {
                line.push(view.point(s.points[3]));
            } else {
                line.extend((1..=48).map(|k| view.point(s.point(f64::from(k) / 48.))));
            }
        }
        stroke(&plot, &mut line, view, &mut badges);
    }
    if (state.preview > 0. || state.animate)
        && let Ok(geometry) = curve.geometry()
    {
        let p = view.point([state.preview, geometry.sample(state.preview)]);
        plot.vline(
            p.x,
            rect.y_range(),
            Stroke::new(1., theme::text().gamma_multiply(0.6)),
        );
        if rect.contains(p) {
            markers.circle(p, 4.5, theme::text(), Stroke::new(1., theme::base()));
        }
    }
    if let Ok(material) = curve.materialized() {
        for &i in &state.draft.selected {
            let Some(node) = material.nodes.get(i) else {
                continue;
            };
            let from = view.point(node.point());
            for (outgoing, handle) in [(false, node.incoming), (true, node.outgoing)] {
                let Some(handle) = handle else { continue };
                let p = view.point(handle);
                let color = handle_color(outgoing);
                plot.line_segment([from, p], Stroke::new(1.4, color.gamma_multiply(0.85)));
                avoid(&mut badges, from, p);
                if rect.expand(0.5).contains(p) {
                    markers.circle(p, 5., theme::base(), Stroke::new(1.8, color));
                }
            }
        }
    }
    for (i, node) in curve.nodes.iter().enumerate() {
        let p = view.point(node.point());
        if !rect.expand(0.5).contains(p) {
            continue;
        }
        let active = state.draft.selected.contains(&i);
        let color = if active {
            theme::accent()
        } else {
            theme::text()
        };
        let edge = Stroke::new(1.5, theme::base());
        if active {
            markers.circle_filled(p, 10., color.gamma_multiply(0.2));
            markers.circle_stroke(p, 8., Stroke::new(1.5, color));
        }
        if i == 0 || i + 1 == curve.nodes.len() {
            markers.add(Shape::convex_polygon(
                vec![
                    p + vec2(-6., 0.),
                    p + vec2(0., -6.),
                    p + vec2(6., 0.),
                    p + vec2(0., 6.),
                ],
                color,
                edge,
            ));
        } else {
            // Sampled native easings often have dozens of tightly spaced nodes.
            let radius = if active {
                5.5
            } else {
                let distance = |j: usize| p.distance(view.point(curve.nodes[j].point()));
                (0.28 * distance(i - 1).min(distance(i + 1))).clamp(1.3, 5.5)
            };
            markers.circle(
                p,
                radius,
                color,
                Stroke::new((radius * 0.3).min(1.5), theme::base()),
            );
        }
    }
    if let (Some(badge), Some(label)) = (badges.first(), caption) {
        plot.rect_filled(*badge, 4., theme::accent());
        plot.galley(badge.min + vec2(7., 4.), label, theme::base());
    }
}

// Drop candidate labels as we paint so a label can never obscure a handle or curve.
fn avoid(badges: &mut Vec<Rect>, a: Pos2, b: Pos2) {
    let area = Rect::from_two_pos(a, b).expand(6.);
    badges.retain(|candidate| !candidate.intersects(area));
}

fn stroke(plot: &Painter, line: &mut Vec<Pos2>, view: View, badges: &mut Vec<Rect>) {
    if !badges.is_empty() {
        for pair in line.windows(2) {
            avoid(badges, pair[0], pair[1]);
        }
    }
    if line.len() >= 2 {
        theme::curve::shade(plot, line, view.point([0., 0.]).y);
        plot.add(Shape::line(
            std::mem::take(line),
            Stroke::new(2., theme::accent()),
        ));
    } else {
        line.clear();
    }
}

fn axes(frame: &Painter, plot: &Painter, view: View) {
    let rect = view.rect;
    let low = view.bounds.lo;
    let high = [low[0] + view.bounds.span[0], low[1] + view.bounds.span[1]];
    let a = low[0].max(low[1]).max(0.);
    let b = high[0].min(high[1]).min(1.);
    if b > a {
        plot.extend(Shape::dashed_line(
            &[view.point([a, a]), view.point([b, b])],
            Stroke::new(1., theme::muted().gamma_multiply(0.55)),
            4.,
            5.,
        ));
    }
    for axis in 0..2 {
        let count = if axis == 0 {
            rect.width() / 58.
        } else {
            rect.height() / 44.
        };
        let raw = view.bounds.span[axis] / f64::from(count.clamp(2., 16.));
        let base = 10_f64.powf(raw.log10().floor());
        let step = [1., 2., 2.5, 5., 10.]
            .into_iter()
            .map(|n| n * base)
            .find(|n| *n >= raw)
            .unwrap_or(base * 10.);
        let first = (low[axis] / step).ceil();
        let mut right = rect.left() - 25.;
        for i in 0..=16 {
            let n = (first + f64::from(i)) * step;
            if n > high[axis] + step * 1e-6 {
                break;
            }
            let edge = n.abs() < step * 0.001 || (n - 1.).abs() < step * 0.001;
            let grid = Stroke::new(
                1.,
                if edge {
                    theme::muted().gamma_multiply(0.8)
                } else {
                    theme::border().gamma_multiply(0.7)
                },
            );
            let p = view.point([n, n]);
            let text = egui::emath::format_with_decimals_in_range(n, 0..=6);
            let font = FontId::monospace(11.);
            if axis == 0 {
                plot.vline(p.x, rect.y_range(), grid);
                let label = frame.layout_no_wrap(text, font, theme::caption());
                let x = (p.x - label.size().x / 2.).min(rect.right() + 10. - label.size().x);
                if x > right {
                    right = x + label.size().x + 6.;
                    frame.galley(pos2(x, rect.bottom() + 6.), label, theme::caption());
                }
            } else {
                plot.hline(rect.x_range(), p.y, grid);
                frame.text(
                    pos2(rect.left() - 6., p.y),
                    Align2::RIGHT_CENTER,
                    &text,
                    FontId::monospace((62. / text.chars().count() as f32).min(11.)),
                    theme::caption(),
                );
            }
        }
    }
}
