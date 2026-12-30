//! Draw with the same world transform used by pointer and touch input.
use super::*;
use egui::{Color32, Mesh, Painter, StrokeKind};

pub(super) fn draw(ui: &egui::Ui, outer: Rect, view: &View, state: &State, cursor: f64) {
    let painter = ui.painter_at(outer);
    let p = &painter;
    let rect = view.rect;
    let plot = p.with_clip_rect(rect);
    p.rect_filled(outer, 5., theme::base());
    p.rect_stroke(
        outer,
        5.,
        Stroke::new(1., theme::border()),
        StrokeKind::Inside,
    );
    axes(p, &plot, view);
    let Some(profile) = &state.profile else {
        return;
    };
    let header = pos2(outer.left() + 10., outer.top() + 12.);
    let title = p.text(
        header,
        Align2::LEFT_CENTER,
        tr("Distance"),
        FontId::proportional(11.),
        theme::caption(),
    );
    let time = p.text(
        pos2(outer.right() - 10., header.y),
        Align2::RIGHT_CENTER,
        format!("{}  {cursor:.2}", tr("Beat")),
        FontId::proportional(12.),
        theme::text(),
    );
    let interval = format!(
        "{}  {} – {}",
        tr("Playback range"),
        state.play_range[0],
        state.play_range[1]
    );
    let galley = p.layout_no_wrap(interval, FontId::proportional(11.), theme::accent());
    if galley.size().x + 20. < time.left() - title.right() {
        p.galley(
            pos2(
                (time.left() + title.right() - galley.size().x) * 0.5,
                header.y - galley.size().y * 0.5,
            ),
            galley,
            Color32::WHITE,
        );
    }

    let mut last_label = rect.left() - 1.;
    for beat in &profile.bpm_markers {
        let x = view.point(*beat, 0.).x;
        if x > rect.left() + 1. && x <= rect.right() {
            plot.vline(x, rect.y_range(), Stroke::new(1., theme::muted()));
            if x > last_label && x + 28. < rect.right() {
                plot.text(
                    pos2(x + 4., rect.top() + 3.),
                    Align2::LEFT_TOP,
                    "BPM",
                    FontId::proportional(10.),
                    theme::muted(),
                );
                last_label = x + 30.;
            }
        }
    }
    let hit = view.point(profile.judgment, profile.judgment_distance);
    if rect.x_range().contains(hit.x) {
        for i in 0..(rect.height() / 8.).ceil() as usize {
            let top = rect.top() + i as f32 * 8.;
            plot.vline(hit.x, top..=top + 4., Stroke::new(1., theme::drag()));
        }
    }
    let map = |samples: &[[f64; 2]]| {
        samples
            .iter()
            .map(|p| view.point(p[0], p[1]))
            .collect::<Vec<_>>()
    };
    let mut line = map(&profile.samples);
    if let Some(preview) = &state.preview {
        plot.add(Shape::line(line, Stroke::new(1.25, theme::muted())));
        line = map(&preview.samples);
    } else if state.drag.is_some() {
        plot.add(Shape::line(
            state
                .points
                .iter()
                .map(|p| view.point(p.beat.as_f64(), p.distance))
                .collect(),
            Stroke::new(1., theme::drag()),
        ));
    }
    shade(&plot, &line, rect.center().y);
    plot.add(Shape::line(line, Stroke::new(2., theme::accent())));

    let x = view.point(cursor, 0.).x;
    if rect.x_range().contains(x) {
        p.vline(x, rect.y_range(), Stroke::new(1.25, theme::text()));
        p.add(Shape::convex_polygon(
            vec![
                pos2(x - 6., rect.top()),
                pos2(x + 6., rect.top()),
                pos2(x, rect.top() + 9.),
            ],
            theme::text(),
            Stroke::NONE,
        ));
    }
    let bounds = state.play_range.map(|beat| view.point(beat.as_f64(), 0.).x);
    let y = rect.bottom() + 9.;
    p.with_clip_rect(Rect::from_x_y_ranges(rect.x_range(), outer.y_range()))
        .hline(
            bounds[0]..=bounds[1],
            y,
            Stroke::new(
                2.,
                theme::accent().gamma_multiply(if state.looping { 0.95 } else { 0.4 }),
            ),
        );
    for (i, x) in bounds.into_iter().enumerate() {
        if rect.x_range().contains(x) {
            let sign = if i == 0 { 1. } else { -1. };
            p.rect_filled(
                Rect::from_center_size(pos2(x, y), vec2(5., 14.)),
                2.,
                theme::accent(),
            );
            p.hline(
                x.min(x + sign * 9.)..=x.max(x + sign * 9.),
                y,
                Stroke::new(2., theme::accent()),
            );
        }
    }
    for (i, point) in state.points.iter().enumerate() {
        let pos = view.point(point.beat.as_f64(), point.distance);
        if !rect.expand(0.1).contains(pos) {
            continue;
        }
        let active = state.selected == Some(i);
        let color = if point.fixed && point.beat.as_f64() == profile.judgment {
            theme::drag()
        } else if point.fixed {
            theme::caption()
        } else {
            theme::accent()
        };
        if active {
            p.circle_filled(pos, 11., color.gamma_multiply(0.2));
            p.circle_stroke(pos, 8., Stroke::new(1.5, color));
        }
        let edge = Stroke::new(1.6, theme::base());
        if point.fixed {
            p.add(Shape::convex_polygon(
                vec![
                    pos + vec2(-6., 0.),
                    pos + vec2(0., -6.),
                    pos + vec2(6., 0.),
                    pos + vec2(0., 6.),
                ],
                color,
                edge,
            ));
        } else {
            p.circle(pos, 5.5, color, edge);
        }
    }
    if let Some(point) = state.selected.and_then(|i| state.points.get(i)) {
        let pos = view.point(point.beat.as_f64(), point.distance);
        if rect.expand(0.1).contains(pos) {
            let galley = theme::rows::single_line(
                ui,
                &format!("{}  ·  {:.2}", point.beat, point.distance),
                rect.width() - 18.,
                FontId::monospace(11.),
                theme::base(),
            );
            let size = galley.size() + vec2(14., 8.);
            let left = (pos.x - size.x * 0.5)
                .max(rect.left())
                .min(rect.right() - size.x);
            let top = if pos.y - size.y - 14. >= rect.top() {
                pos.y - size.y - 14.
            } else {
                pos.y + 14.
            };
            if top + size.y <= rect.bottom() {
                let badge = Rect::from_min_size(pos2(left, top), size);
                p.rect_filled(badge, 4., theme::accent());
                p.galley(badge.min + vec2(7., 4.), galley, theme::base());
            }
        }
    }
}

fn axes(p: &Painter, plot: &Painter, view: &View) {
    let rect = view.rect;
    let grid = Stroke::new(1., theme::border().gamma_multiply(0.72));
    let count = (rect.width() / 58.).clamp(2., 16.);
    let step = 2_f64.powf((view.span / f64::from(count)).log2().ceil());
    let first = (view.start / step).ceil();
    let mut last = rect.left() - 32.;
    for i in 0..=16 {
        let beat = (first + i as f64) * step;
        if beat > view.start + view.span {
            break;
        }
        let x = view.point(beat, 0.).x;
        plot.vline(x, rect.y_range(), grid);
        let text = format!("{beat:.5}");
        let label = p.layout_no_wrap(
            text.trim_end_matches('0').trim_end_matches('.').into(),
            FontId::monospace(11.),
            theme::caption(),
        );
        let left = (x - label.size().x * 0.5).min(rect.right() + 9. - label.size().x);
        if left > last {
            last = left + label.size().x + 6.;
            p.galley(pos2(left, rect.bottom() + 18.), label, Color32::WHITE);
        }
    }
    let target = view.limit / f64::from((rect.height() / 94.).clamp(1., 6.));
    let base = 10_f64.powf(target.log10().floor());
    let mut dy = base;
    for factor in [2., 5., 10.] {
        if dy >= target || base * factor > view.limit {
            break;
        }
        dy = base * factor;
    }
    let count = if rect.height() < 60. {
        0
    } else {
        (view.limit / dy).floor() as i32
    };
    for i in -count..=count {
        let d = i as f64 * dy;
        let y = view.point(view.start, d).y;
        plot.hline(
            rect.x_range(),
            y,
            if i == 0 {
                Stroke::new(1., theme::muted())
            } else {
                grid
            },
        );
        let label = if d.abs() >= 1e6 {
            format!("{d:.0e}")
        } else if dy < 1. {
            format!("{d:.1}")
        } else {
            format!("{d:.0}")
        };
        p.text(
            pos2(rect.left() - 10., y),
            Align2::RIGHT_CENTER,
            label,
            FontId::monospace(11.),
            if i == 0 {
                theme::text()
            } else {
                theme::caption()
            },
        );
    }
}

// Split the fill at zero so a crossing segment never creates a folded quad.
fn shade(p: &Painter, points: &[Pos2], zero: f32) {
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
