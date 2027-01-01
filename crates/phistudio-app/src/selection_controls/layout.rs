use super::*;
use crate::{i18n::tr, theme};
use egui::{Align2, FontId, Painter, Stroke};

#[derive(Clone, Copy)]
pub(super) struct Placement {
    pub center: Pos2,
    pub base: Pos2,
    pub limits: Rect,
}

struct Layout {
    pane: Rect,
    buttons: Vec<(Pos2, Action, usize)>,
    placement: Placement,
    hit: f32,
    axes: BTreeMap<AxisKey, Rect>,
}

pub(super) fn centers(
    pane: Rect,
    bounds: Rect,
    style: &HandleStyle,
    i: usize,
    count: usize,
    delta: egui::Vec2,
) -> Option<(Placement, Vec<Pos2>, f32)> {
    if count == 0 || !pane.intersects(bounds) || !pane.is_positive() {
        return None;
    }
    let axis = if style.horizontal {
        vec2(1., 0.)
    } else {
        vec2(0., 1.)
    };
    let length = pane.size().dot(axis);
    let touch = style
        .touch
        .max(style.radius * 2.)
        .min(length / count as f32)
        .min(pane.width())
        .min(pane.height());
    if touch < 12. {
        return None;
    }
    let spacing = style
        .spacing
        .max(touch)
        .min((length - touch) / (count.saturating_sub(1).max(1) as f32));
    let span = axis * spacing * (count - 1) as f32 * 0.5;
    let padding = span + vec2(touch, touch) * 0.5;
    let low = pane.min + padding;
    let high = pane.max - padding;
    let clamp = |p: Pos2| p.max(low).min(high);
    let right = bounds.right() + style.gap + span.x;
    let left = bounds.left() - style.gap - span.x;
    let x = match style.side {
        1 => left,
        2 => right,
        _ if right > high.x && left >= low.x => left,
        _ => right,
    };
    let base = clamp(pos2(x, bounds.center().y));
    let at = match style.position[i] {
        1 => pane.min + pane.size() * egui::Vec2::from(style.fixed[i]),
        2 => base + egui::Vec2::from(style.offset[i]),
        _ => base,
    };
    let center = clamp(clamp(at) + delta);
    Some((
        Placement {
            center,
            base,
            limits: Rect::from_min_max(low.min(high), high),
        },
        (0..count)
            .map(|k| center - span + axis * spacing * k as f32)
            .collect(),
        touch * 0.5,
    ))
}

fn layout(app: &Workbench, grid: Grid, s: &Selection, events: bool) -> Option<Layout> {
    let pane = if events { grid.event_rect } else { grid.rect };
    let h = &app.options.handles;
    let count = if events {
        s.events.len()
    } else {
        s.notes.len()
    };
    if count == 0
        || (events && crate::story_grid::active(app))
        || (count == 1 && !h.general.single)
        || (count > 1 && !h.general.group)
        || (!h.general.mixed && !s.events.is_empty() && !s.notes.is_empty())
        || (h.general.idle > 0.
            && app.timeline.drag.is_none()
            && app.tools.axes.clock - app.tools.axes.last_input > f64::from(h.general.idle))
    {
        return None;
    }
    let actions = if events {
        [Action::MoveEvents, Action::End, Action::Start]
    } else {
        [Action::MoveNotes, Action::ScaleNotes, Action::Lines]
    };
    let mut show = if events { h.events.show } else { h.notes.show };
    if h.general.smart && !events {
        show[2] &= app.editor.document().line_count() > 1;
        let mut xs = s.notes.iter().filter_map(|id| {
            app.editor
                .document()
                .note(id.line, id.index)
                .ok()
                .map(|n| n.x)
        });
        show[1] &= xs
            .next()
            .is_some_and(|first| xs.any(|x| (x - first).abs() > 1e-6));
        show[0] &= h.notes.x || h.notes.time;
    }
    let i = events as usize;
    let order: Vec<_> = h.style.order[i]
        .into_iter()
        .filter(|k| show.get(*k) == Some(&true))
        .collect();
    let mut bounds = Rect::NOTHING;
    let mut axes = BTreeMap::new();
    let doc = app.editor.document();
    for (line, panel) in app.line_panels(grid, events) {
        if events {
            for id in s
                .events
                .iter()
                .filter(|id| id.line == line && id.layer == app.events.layer)
            {
                let event = doc.event(*id).ok()?;
                let r = crate::event_grid::event_rect(panel.events(), id.kind, &event);
                bounds = bounds.union(r);
                axes.insert(
                    (line, id.layer, id.kind),
                    Rect::from_min_max(
                        pos2(r.left() - 4., pane.top()),
                        pos2(r.right() + 4., pane.bottom()),
                    ),
                );
            }
        } else {
            for id in s.notes.iter().filter(|id| id.line == line) {
                let n = doc.note(line, id.index).ok()?;
                bounds = bounds.union(panel.note_rect(&n));
            }
        }
    }
    let delta = match &app.timeline.drag {
        Some(Gesture::Position(d)) if d.events == events => d.delta,
        _ => egui::Vec2::ZERO,
    };
    let (placement, points, hit) = centers(pane, bounds, &h.style, i, order.len(), delta)?;
    let buttons = points
        .into_iter()
        .zip(order)
        .map(|(p, k)| (p, actions[k], k))
        .collect();
    Some(Layout {
        pane,
        buttons,
        axes,
        placement,
        hit,
    })
}

fn axis(app: &Workbench, key: AxisKey, r: Rect) -> Option<(f32, f64)> {
    let drag = match &app.timeline.drag {
        Some(Gesture::Batch(d)) => Some(d),
        _ => None,
    };
    if !app.options.handles.events.axes && !drag.is_some_and(|d| d.action == Action::Values) {
        return None;
    }
    let value = drag
        .filter(|d| d.action == Action::Axis(key))
        .and_then(|d| d.axis)
        .or_else(|| app.tools.axes.values.get(&key).copied())
        .unwrap_or_default();
    let (lo, hi) = key.2.range();
    Some((
        r.left() + r.width() * ((value - lo) / (hi - lo)) as f32,
        value,
    ))
}

pub(super) fn hit(
    app: &Workbench,
    grid: Grid,
    s: &Selection,
    events: bool,
    pos: Pos2,
) -> Option<(Action, Placement)> {
    let l = layout(app, grid, s, events)?;
    if !l.pane.contains(pos) {
        return None;
    }
    for pair in l.buttons.windows(2) {
        let middle = pair[0].0.lerp(pair[1].0, 0.5);
        if app.options.handles.general.reposition && middle.distance(pos) < (l.hit * 0.4).min(9.) {
            return Some((Action::Position(events), l.placement));
        }
    }
    for (p, a, _) in l.buttons {
        if p.distance(pos) <= l.hit {
            return Some((a, l.placement));
        }
    }
    l.axes.into_iter().find_map(|(key, r)| {
        let (x, _) = axis(app, key, r)?;
        ((pos.x - x).abs() <= 10. && r.expand(2.).contains(pos))
            .then_some((Action::Axis(key), l.placement))
    })
}

fn label(p: &Painter, r: Rect, at: Pos2, text: String) {
    let galley = p.layout_no_wrap(text, FontId::proportional(13.), theme::text());
    let rect = Rect::from_center_size(at, galley.size() + vec2(12., 6.));
    let rect = rect.translate(vec2(
        (r.left() - rect.left()).max(0.) + (r.right() - rect.right()).min(0.),
        (r.top() - rect.top()).max(0.) + (r.bottom() - rect.bottom()).min(0.),
    ));
    p.rect_filled(rect, 4., theme::panel());
    p.galley(rect.min + vec2(6., 3.), galley, theme::text());
}

// Project selected rows into the destination without committing a chart edit.
fn destination(app: &Workbench, p: &Painter, grid: Grid, d: &Drag, lines: isize) {
    let events = d.action == Action::MoveEvents;

    let doc = app.editor.document();
    let mut panels = app.line_panels(grid, events);
    if !panels.iter().any(|(line, _)| *line == d.focus()) {
        panels = vec![(d.focus(), grid)];
    }
    for (line, panel) in panels {
        if events {
            let clipped = p.with_clip_rect(panel.event_rect.intersect(grid.event_rect));
            for id in &d.targets().events {
                if id.line.checked_add_signed(lines) == Some(line)
                    && id.layer == app.events.layer
                    && let Ok(event) = doc.event(*id)
                    && let Some(e) = d.preview(*id, &event)
                {
                    crate::event_grid::draw(
                        &clipped,
                        panel.events(),
                        *id,
                        &e,
                        Some(theme::accent()),
                        false,
                    );
                }
            }
        } else {
            let clipped = p.with_clip_rect(panel.rect.intersect(grid.rect));
            let skin = app
                .skin
                .as_ref()
                .map(|s| s.grid.as_ref().map_or(&s.normal, |g| &g.normal));
            let mut batch = crate::timeline::NoteBatch::new(&clipped);
            for id in &d.targets().notes {
                if id.line.checked_add_signed(lines) == Some(line)
                    && let Ok(n) = doc.note(id.line, id.index)
                    && panel.note_rect(&n).intersects(clipped.clip_rect())
                {
                    crate::timeline::draw_note(&mut batch, &panel, &n, true, false, skin);
                }
            }
            batch.flush();
        }
    }
}

pub(crate) fn paint(app: &mut Workbench, p: &Painter, grid: Grid) {
    if !enabled(app, grid) {
        return;
    }
    if let Some(Gesture::Batch(d)) = &app.timeline.drag
        && let Some(BatchChange::Move { lines, .. }) = d.change.as_ref()
        && *lines != 0
    {
        destination(app, p, grid, d, *lines);
    }
    let selection = app.selection();

    let idle = app.options.handles.general.idle;
    if idle > 0.
        && !selection.is_empty()
        && app.tools.axes.clock - app.tools.axes.last_input < f64::from(idle)
    {
        p.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f32(idle));
    }

    for events in [false, true] {
        let Some(l) = layout(app, grid, &selection, events) else {
            continue;
        };
        if !events {
            super::visual::scaling(app, p, grid, &selection);
        }
        let p = &p.with_clip_rect(l.pane);
        for (&key, &r) in &l.axes {
            if let Some((x, value)) = axis(app, key, r) {
                let mut y = r.top();
                while y < r.bottom() {
                    p.line_segment(
                        [pos2(x, y), pos2(x, y + 5.)],
                        Stroke::new(1.5_f32, theme::accent()),
                    );
                    y += 9.;
                }
                label(p, l.pane, pos2(x, r.top() + 14.), format!("{value:.2}"));
            }
        }
        buttons(app, p, &l, events);
        feedback(app, p, &l, events);
    }
}

fn buttons(app: &mut Workbench, p: &Painter, l: &Layout, events: bool) {
    let style = &app.options.handles.style;
    let i = events as usize;
    let age = (app.tools.axes.clock - app.tools.axes.appeared) as f32;
    let fade = if style.appear && age < 0.14 {
        p.ctx().request_repaint();
        (age / 0.14).clamp(0.35, 1.)
    } else {
        1.
    };
    if let Some(Gesture::Position(d)) = &app.timeline.drag
        && d.events == events
    {
        let armed = app.tools.axes.clock - d.start >= f64::from(app.options.handles.input.hold);
        let r = Rect::from_two_pos(l.buttons[0].0, l.buttons.last().unwrap().0).expand(l.hit);
        p.rect_stroke(
            r,
            8.,
            Stroke::new(
                1.5,
                if armed {
                    theme::accent()
                } else {
                    theme::muted()
                },
            ),
            egui::StrokeKind::Inside,
        );
        if !armed {
            p.ctx().request_repaint();
        }
    }
    for &(at, a, k) in &l.buttons {
        let (parent, id) = match a {
            Action::MoveNotes => ("editor.timeline.notes", "editor.timeline.notes.move"),
            Action::ScaleNotes => ("editor.timeline.notes", "editor.timeline.notes.scale"),
            Action::Lines => ("editor.timeline.notes", "editor.timeline.notes.relocate"),
            Action::MoveEvents => ("editor.timeline.events", "editor.timeline.events.move"),
            Action::End => ("editor.timeline.events", "editor.timeline.events.end"),
            Action::Start => ("editor.timeline.events", "editor.timeline.events.start"),
            _ => unreachable!(),
        };
        app.plugins.composition.record(
            parent,
            id,
            Rect::from_center_size(at, vec2(l.hit * 2., l.hit * 2.)),
            true,
        );
        let hovered = p
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|pt| at.distance(pt) <= l.hit)
            && app.timeline.drag.is_none();
        let dragging = match &app.timeline.drag {
            Some(Gesture::Batch(d)) => {
                d.action == a || (a == Action::End && d.action == Action::Values)
            }
            Some(Gesture::SelectionScale { .. }) => a == Action::ScaleNotes,
            Some(Gesture::SelectionMove { handle: true, .. }) => a == Action::MoveNotes,
            _ => false,
        };
        let limits = l.pane.shrink(style.radius.min(l.hit));
        let draw_at = if dragging {
            limits.clamp(p.ctx().pointer_interact_pos().unwrap_or(at))
        } else if style.spring
            && let Some(motion) = &app.tools.axes.returns[i]
            && motion.action == a
        {
            p.ctx().request_repaint();
            let now = app.tools.axes.clock;
            let progress = (now - motion.start.unwrap_or(now)) / RETURN_SECONDS;
            at.lerp(
                limits.clamp(motion.from),
                (1. - progress as f32).clamp(0., 1.).powi(3),
            )
        } else {
            at
        };
        super::visual::marker(p, style, (i, k), draw_at, fade, hovered, l.hit);
        if hovered && app.options.handles.input.info != 0 {
            let hint = match a {
                Action::MoveNotes => "Move notes",
                Action::ScaleNotes => "Scale X",
                Action::Lines => "Move to line",
                Action::MoveEvents => "Move events",
                Action::End => "End beat / scale values",
                Action::Start => "Start beat",
                _ => unreachable!(),
            };
            label(p, l.pane, at - vec2(0., 24.), tr(hint));
        }
    }
}

fn ruler(p: &Painter, pane: Rect, origin: Pos2, factor: f64, speed: f32) {
    let y = (origin.y + 46.).clamp(pane.top() + 10., pane.bottom() - 22.);
    let left = ((pane.left() - origin.x) / 15.).ceil() as i32;
    let right = ((pane.right() - origin.x) / 15.).floor() as i32;
    for i in left..=right {
        let x = origin.x + i as f32 * 15.;
        let major = i % 5 == 0;
        p.line_segment(
            [pos2(x, y), pos2(x, y + if major { 10. } else { 5. })],
            Stroke::new(1_f32, theme::text()),
        );
        if major {
            p.text(
                pos2(x, y + 10.),
                Align2::CENTER_TOP,
                format!("{:.1}", 1. + i as f64 * f64::from(speed) / 10.),
                FontId::monospace(11.),
                theme::text(),
            );
        }
    }
    let x = origin.x + (factor - 1.) as f32 * 150. / speed.max(0.01);
    p.line_segment(
        [pos2(x, y - 6.), pos2(x, y + 12.)],
        Stroke::new(3_f32, theme::accent()),
    );
}

fn feedback(app: &Workbench, p: &Painter, l: &Layout, events: bool) {
    let h = &app.options.handles;
    let (at, hint) = match &app.timeline.drag {
        Some(Gesture::Batch(d)) if events == (d.action != Action::Lines) => {
            let text = match &d.change {
                Some(BatchChange::Move { lines, beats }) => {
                    let first = d
                        .targets()
                        .notes
                        .first()
                        .map(|id| id.line)
                        .or_else(|| d.targets().events.first().map(|id| id.line))
                        .unwrap_or(app.line);
                    let target = first.saturating_add_signed(*lines);
                    if events {
                        format!("L{first} → L{target}   {:+.3} beat", beats.as_f64())
                    } else {
                        format!("L{first} → L{target}")
                    }
                }
                Some(BatchChange::Resize { delta, .. }) => {
                    format!("{:+.3} beat", delta.as_f64())
                }
                Some(BatchChange::Values { factor, .. }) => {
                    if h.events.ruler {
                        ruler(p, l.pane, d.origin, *factor, h.events.scale);
                    }
                    format!("×{factor:.2}")
                }
                None => return,
            };
            (d.current, text)
        }
        Some(Gesture::SelectionScale {
            control: s,
            origin,
            factor,
            ..
        }) if !events => (*origin + vec2(s.dx, 0.), format!("×{factor:.2}")),
        Some(Gesture::SelectionMove {
            origin,
            x,
            beats,
            handle: true,
            ..
        }) if !events => (*origin, format!("X {x:+.1}   {:+.3} beat", beats.as_f64())),
        _ => return,
    };
    super::visual::info(
        p,
        l.pane,
        p.ctx().pointer_interact_pos().unwrap_or(at),
        hint,
        h,
    );
}

#[cfg(test)]
pub(crate) fn positions(app: &Workbench, grid: Grid, events: bool) -> Option<[Pos2; 3]> {
    enabled(app, grid)
        .then(|| layout(app, grid, &app.selection(), events))?
        .map(|l| {
            let mut pts = [l.placement.center; 3];
            for (p, _, k) in l.buttons {
                pts[k] = p;
            }
            pts
        })
}

#[cfg(test)]
#[test]
fn handles_fit_above_and_below_selection_and_switch_sides() {
    let pane = Rect::from_min_size(Pos2::ZERO, vec2(260., 200.));
    for x in [20., 240.] {
        for y in [0., 100., 200.] {
            let b = Rect::from_center_size(pos2(x, y), vec2(30., 10.));
            let (_, points, _) =
                centers(pane, b, &HandleStyle::default(), 0, 3, egui::Vec2::ZERO).unwrap();
            assert!(points.iter().all(|p| pane.shrink(22.).contains(*p)));
            assert_eq!(points[0].x > x, x < 130.);
        }
    }
    assert!(
        centers(
            pane,
            Rect::NOTHING,
            &HandleStyle::default(),
            0,
            3,
            egui::Vec2::ZERO
        )
        .is_none()
    );
}

#[test]
fn dragging_inward_starts_at_the_visible_edge_even_after_a_resize() {
    let pane = Rect::from_min_size(Pos2::ZERO, vec2(260., 200.));
    let bounds = Rect::from_center_size(pane.center(), vec2(30., 10.));
    let mut style = HandleStyle::default();
    style.position[0] = 2;
    style.offset[0] = [500., 0.];
    let (placement, _, _) = centers(pane, bounds, &style, 0, 3, vec2(-15., 0.)).unwrap();
    assert_eq!(placement.center.x, pane.right() - style.touch / 2. - 15.);
}
