use super::*;
use crate::{i18n::tr, theme};
use egui::{Align2, Color32, FontId, Painter, Stroke};

const STEP: f32 = 44.;

fn centers(pane: Rect, bounds: Rect) -> Option<[Pos2; 3]> {
    if pane.width() < STEP || pane.height() < STEP * 3. || !pane.intersects(bounds) {
        return None;
    }
    let right = bounds.right() + 26.;
    let left = bounds.left() - 26.;
    let x = if right <= pane.right() - 22. || left < pane.left() + 22. {
        right
    } else {
        left
    };
    let x = x.clamp(pane.left() + 22., pane.right() - 22.);
    let y = bounds
        .center()
        .y
        .clamp(pane.top() + 66., pane.bottom() - 66.);
    Some([pos2(x, y - STEP), pos2(x, y), pos2(x, y + STEP)])
}

struct Layout {
    pane: Rect,
    buttons: [Pos2; 3],
    actions: [Action; 3],
    axes: BTreeMap<AxisKey, Rect>,
}

fn layout(app: &Workbench, grid: Grid, s: &Selection, events: bool) -> Option<Layout> {
    let pane = if events { grid.event_rect } else { grid.rect };
    let actions = if events {
        if s.events.is_empty() || crate::story_grid::active(app) {
            return None;
        }
        [Action::MoveEvents, Action::End, Action::Start]
    } else {
        if s.notes.is_empty() {
            return None;
        }
        [Action::MoveNotes, Action::ScaleNotes, Action::Lines]
    };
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
    Some(Layout {
        pane,
        buttons: centers(pane, bounds)?,
        actions,
        axes,
    })
}

fn axis(app: &Workbench, key: AxisKey, r: Rect) -> Option<(f32, f64)> {
    let drag = match &app.timeline.drag {
        Some(Gesture::Batch(d)) => Some(d),
        _ => None,
    };
    if !app.tools.axes.visible && !drag.is_some_and(|d| d.action == Action::Values) {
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
) -> Option<Action> {
    let l = layout(app, grid, s, events)?;
    if !l.pane.contains(pos) {
        return None;
    }
    for (p, a) in l.buttons.into_iter().zip(l.actions) {
        if p.distance(pos) <= 22. {
            return Some(a);
        }
    }
    l.axes.into_iter().find_map(|(key, r)| {
        let (x, _) = axis(app, key, r)?;
        ((pos.x - x).abs() <= 10. && r.expand(2.).contains(pos)).then_some(Action::Axis(key))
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

// Paint a ghost on visible destination columns while retaining the source until release.
fn destination(app: &Workbench, p: &Painter, grid: Grid, d: &Drag, lines: isize) {
    let events = d.action == Action::MoveEvents;
    if !app.multi_active(events) || (!events && app.multi_line.merged) {
        return;
    }
    let doc = app.editor.document();
    for (line, panel) in app.line_panels(grid, events) {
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
                        true,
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
                    crate::timeline::draw_note(&mut batch, &panel, &n, true, true, skin);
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
    for events in [false, true] {
        let Some(l) = layout(app, grid, &selection, events) else {
            continue;
        };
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
    let colors = [
        if events {
            Color32::from_rgb(239, 69, 69)
        } else {
            Color32::from_rgb(255, 0, 136)
        },
        Color32::from_rgb(0, 170, 187),
        Color32::from_rgb(172, 46, 242),
    ];
    for ((at, a), color) in l.buttons.into_iter().zip(l.actions).zip(colors) {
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
            Rect::from_center_size(at, vec2(STEP, STEP)),
            true,
        );
        let hovered = p
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|pt| at.distance(pt) <= 22.)
            && app.timeline.drag.is_none();
        p.circle_filled(at, if hovered { 12. } else { 10. }, color);
        p.circle_stroke(at, 10., Stroke::new(1_f32, theme::base()));
        if hovered {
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

fn ruler(p: &Painter, pane: Rect, origin: Pos2, factor: f64) {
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
                format!("{:.1}", 1. + i as f64 / 10.),
                FontId::monospace(11.),
                theme::text(),
            );
        }
    }
    let x = origin.x + (factor - 1.) as f32 * 150.;
    p.line_segment(
        [pos2(x, y - 6.), pos2(x, y + 12.)],
        Stroke::new(3_f32, theme::accent()),
    );
}

fn feedback(app: &Workbench, p: &Painter, l: &Layout, events: bool) {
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
                    ruler(p, l.pane, d.origin, *factor);
                    format!("×{factor:.2}")
                }
                None => return,
            };
            (d.current, text)
        }
        Some(Gesture::SelectionScale {
            control: Some(s),
            origin,
            factor,
            ..
        }) if !events => (*origin + vec2(s.dx, 0.), format!("×{factor:.2}")),
        Some(Gesture::SelectionMove {
            origin,
            x,
            beats,
            note_surface: true,
            ..
        }) if !events => (*origin, format!("X {x:+.1}   {:+.3} beat", beats.as_f64())),
        _ => return,
    };
    label(p, l.pane, at - vec2(0., 30.), hint);
}

#[cfg(test)]
pub(crate) fn positions(app: &Workbench, grid: Grid, events: bool) -> Option<[Pos2; 3]> {
    enabled(app, grid)
        .then(|| layout(app, grid, &app.selection(), events))?
        .map(|l| l.buttons)
}

#[cfg(test)]
#[test]
fn handles_fit_above_and_below_selection_and_switch_sides() {
    let pane = Rect::from_min_size(Pos2::ZERO, vec2(260., 200.));
    for x in [20., 240.] {
        for y in [0., 100., 200.] {
            let b = Rect::from_center_size(pos2(x, y), vec2(30., 10.));
            let points = centers(pane, b).unwrap();
            assert!(points.iter().all(|p| pane.shrink(22.).contains(*p)));
            assert_eq!(points[0].x > x, x < 130.);
        }
    }
    assert!(centers(pane, Rect::NOTHING).is_none());
}
