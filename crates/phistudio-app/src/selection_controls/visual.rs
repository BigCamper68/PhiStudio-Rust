use super::*;
use crate::theme;
use egui::{Color32, FontId, Painter, Shape, Stroke, StrokeKind};

pub(super) fn marker(
    p: &Painter,
    s: &HandleStyle,
    i: usize,
    k: usize,
    at: Pos2,
    fade: f32,
    hover: bool,
    limit: f32,
) {
    let [r, g, b, a] = s.colors[i][k];
    let alpha = (fade * s.opacity).clamp(0., 1.);
    let fill = if s.display == 2 {
        theme::text()
    } else {
        Color32::from_rgba_unmultiplied(r, g, b, a)
    }
    .gamma_multiply(alpha);
    let border = if s.border {
        Stroke::new(1., theme::base().gamma_multiply(alpha))
    } else {
        Stroke::NONE
    };
    let radius = (s.radius * if hover { 1.15 } else { 1. }).min(limit);
    match s.shape {
        1 => p.add(Shape::convex_polygon(
            vec![
                at - vec2(radius, 0.),
                at - vec2(0., radius),
                at + vec2(radius, 0.),
                at + vec2(0., radius),
            ],
            fill,
            border,
        )),
        2 => p.rect(
            Rect::from_center_size(at, vec2(radius, radius) * 2.),
            4.,
            fill,
            border,
            StrokeKind::Inside,
        ),
        _ => p.circle(at, radius, fill, border),
    };
    if s.display == 0 {
        return;
    }
    let ink = if fill.r() as u16 + fill.g() as u16 + fill.b() as u16 > 385 {
        Color32::BLACK
    } else {
        Color32::WHITE
    };
    let stroke = Stroke::new(1.5, ink.gamma_multiply(alpha));
    let x = vec2(radius * 0.56, 0.);
    let y = vec2(0., radius * 0.56);
    let arrow = |v: egui::Vec2| {
        p.line_segment([at - v, at + v], stroke);
        for d in [v, -v] {
            for sign in [-1., 1.] {
                p.line_segment([at + d, at + d * 0.54 + d.rot90() * 0.4 * sign], stroke);
            }
        }
    };
    if k == 0 {
        arrow(x);
        arrow(y);
    } else if i == 0 && k == 1 {
        arrow(x);
    } else if i == 0 {
        for d in [-y, egui::Vec2::ZERO, y] {
            p.line_segment([at + d - x * 0.65, at + d + x * 0.65], stroke);
        }
    } else {
        let v = if k == 1 { -y } else { y };
        p.line_segment([at + v - x * 0.7, at + v + x * 0.7], stroke);
        p.line_segment([at - v, at + v], stroke);
    }
}

fn info_rect(pane: Rect, at: Pos2, size: egui::Vec2, h: &Handles) -> Rect {
    let opts = &h.input;
    let x = if at.x + opts.dx + size.x <= pane.right() {
        at.x + opts.dx
    } else {
        at.x - opts.dx - size.x
    };
    let y = if at.y - opts.dy - size.y >= pane.top() {
        at.y - opts.dy - size.y
    } else if at.y + opts.dy + size.y <= pane.bottom() {
        at.y + opts.dy
    } else if at.y > pane.center().y {
        pane.top()
    } else {
        pane.bottom() - size.y
    };
    let target = if opts.info == 2 {
        pos2(pane.center().x - size.x / 2., pane.top() + 6.)
    } else {
        pos2(x, y)
    };
    Rect::from_min_size(target.min(pane.max - size).max(pane.min), size)
}

pub(super) fn info(p: &Painter, pane: Rect, at: Pos2, text: String, h: &Handles) {
    if h.input.info == 0 {
        return;
    }
    let galley = p.layout(
        text,
        FontId::proportional(h.input.font),
        theme::text(),
        (pane.width() - 20.).max(20.),
    );
    let r = info_rect(pane.shrink(3.), at, galley.size() + vec2(14., 8.), h);
    p.rect(
        r,
        5.,
        theme::panel(),
        Stroke::new(1., theme::border()),
        StrokeKind::Inside,
    );
    p.galley(r.min + vec2(7., 4.), galley, theme::text());
}

pub(super) fn scaling(app: &Workbench, p: &Painter, grid: Grid, s: &Selection) {
    let opts = &app.options.handles.notes;
    let drag = match &app.timeline.drag {
        Some(Gesture::SelectionScale { anchor, .. }) => Some(*anchor),
        _ => None,
    };
    if s.notes.len() < 2 || (!opts.show[1] || (opts.frame != 2 && drag.is_none())) {
        return;
    }
    let mut bounds = Rect::NOTHING;
    let p = &p.with_clip_rect(grid.rect);
    for (line, panel) in app.line_panels(grid, false) {
        for id in s.notes.iter().filter(|id| id.line == line) {
            let Ok(note) = app.editor.document().note(line, id.index) else {
                continue;
            };
            let visual = crate::timeline::gesture_note(app, *id, &note);
            let r = panel.note_rect(&visual);
            bounds = bounds.union(r);
            if drag.is_some() && opts.ghost {
                p.rect(
                    panel.note_rect(&note),
                    3.,
                    theme::accent().gamma_multiply(0.12),
                    Stroke::new(1., theme::accent().gamma_multiply(0.45)),
                    StrokeKind::Inside,
                );
            }
        }
        if opts.axis
            && let Some(anchor) = drag
        {
            let x = panel.x(anchor);
            let mut y = grid.rect.top();
            while y < grid.rect.bottom() {
                p.line_segment(
                    [pos2(x, y), pos2(x, y + 5.)],
                    Stroke::new(1., theme::accent()),
                );
                y += 9.;
            }
            if bounds.intersects(grid.rect) {
                p.circle_stroke(
                    pos2(x, bounds.intersect(grid.rect).center().y),
                    5.,
                    Stroke::new(2., theme::accent()),
                );
            }
        }
    }
    if opts.frame != 0 && bounds.intersects(grid.rect) {
        p.rect_stroke(
            bounds.expand(6.),
            3.,
            Stroke::new(1., theme::accent().gamma_multiply(0.75)),
            StrokeKind::Middle,
        );
    }
}

#[test]
fn feedback_flips_at_edges_and_stays_inside_pane() {
    let h = Handles::default();
    let pane = Rect::from_min_size(Pos2::ZERO, vec2(360., 480.));
    for at in [
        pane.left_top(),
        pane.right_top(),
        pane.left_bottom(),
        pane.right_bottom(),
        pane.center(),
    ] {
        let r = info_rect(pane, at, vec2(130., 34.), &h);
        assert!(pane.contains_rect(r) && !r.expand(40.).contains(at));
    }
}
