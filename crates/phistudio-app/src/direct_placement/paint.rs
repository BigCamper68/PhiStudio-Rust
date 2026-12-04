use super::*;
use crate::{
    grid_input::Gesture,
    theme::{accent, drag, flick, hold, tap},
    timeline::{NoteBatch, draw_texture_at, gesture_note},
};
use egui::{Align2, Color32, FontId, Painter, Shape, Stroke};
use phistudio_core::{Note, NoteCreationPolicy, NoteId, NoteKind};

pub(super) fn draw(app: &mut Workbench, painter: Painter, plane: Plane, grid: Grid) {
    painter.rect_filled(painter.clip_rect(), 0., Color32::from_black_alpha(128));
    let bounds = grid.rect;
    let [first, last] = app.note_grid_range(grid, bounds.expand(20.));
    let step = 1350. / (grid.lanes.max(2) - 1) as f64;
    if grid.snap_x_enabled {
        let min = grid.x_delta(bounds.left());
        let max = grid.x_delta(bounds.right());
        let begin = ((min + 675.) / step).ceil() as i64;
        let end = ((max + 675.) / step).floor() as i64;
        for lane in (begin..=end).take(512) {
            let x = grid.x(-675. + lane as f64 * step);
            line(
                &painter,
                plane,
                [pos2(x, bounds.top()), pos2(x, bounds.bottom())],
                false,
            );
        }
    }
    let division = f64::from(app.timeline.division.max(1));
    let mut previous = f32::NEG_INFINITY;
    for tick in ((first * division).ceil() as i64..=(last * division).floor() as i64).take(8192) {
        let beat = tick as f64 / division;
        let y = app.note_grid_y(grid, beat, false);
        let major = tick.rem_euclid(division as i64) == 0;
        if y - previous < 5. || !major && !app.options.minor_grid {
            continue;
        }
        for y in [-y, y] {
            let points = [pos2(bounds.left(), y), pos2(bounds.right(), y)];
            line(&painter, plane, points, major);
            if major
                && app.options.beat_labels
                && let Some(point) =
                    inset_start(points.map(|p| plane.screen(p)), painter.clip_rect())
            {
                painter.text(
                    point,
                    Align2::LEFT_CENTER,
                    format!("{beat:.0}"),
                    FontId::monospace(10.),
                    Color32::from_white_alpha(160),
                );
            }
        }
        previous = y;
    }
    painter.line_segment(
        [
            plane.screen(pos2(bounds.left(), 0.)),
            plane.screen(pos2(bounds.right(), 0.)),
        ],
        Stroke::new(1.5_f32, accent()),
    );

    let scale_frame = crate::selection_scaling::frame(app, grid);
    let notes = app.notes();
    let mut candidates = app.note_candidates(first, last);
    match &app.timeline.drag {
        Some(Gesture::Move { id, .. } | Gesture::Resize { id, .. }) if id.line == app.line => {
            candidates.push(id.index);
        }
        Some(
            Gesture::SelectionMove { selection, .. } | Gesture::SelectionScale { selection, .. },
        ) => {
            candidates.extend(
                selection
                    .notes
                    .iter()
                    .filter(|id| id.line == app.line)
                    .map(|id| id.index),
            );
        }
        _ => {}
    }
    candidates.sort_unstable();
    candidates.dedup();
    app.preview.placement.echo_sources.clear();
    app.preview.placement.echo_sources.extend(
        candidates
            .iter()
            .filter_map(|&candidate| notes.get(candidate).map(|(index, _)| *index))
            .take(256),
    );
    let ghost = if let Some(Gesture::Create {
        start,
        end,
        x,
        kind,
        above: Some(above),
        ..
    }) = &app.timeline.drag
    {
        Some(styled_note(
            app,
            *kind,
            (*start).min(*end),
            (*start).max(*end),
            *x,
            *above,
        ))
    } else if let Some(Gesture::Tap {
        origin,
        intent: grid_input::Intent::Place(kind),
        moved: false,
        ..
    }) = &app.timeline.drag
    {
        let above = origin.y <= 0.;
        let beat = app.note_grid_beat(grid, origin.y, Some(above));
        Some(styled_note(
            app,
            *kind,
            beat,
            beat,
            grid.note_x(origin.x),
            above,
        ))
    } else if app.timeline.drag.is_none()
        && let crate::workbench::Tool::Place(kind) = app.timeline.tool
        && let Some(point) = app
            .timeline
            .hover
            .filter(|&point| painter.clip_rect().contains(plane.screen(point)))
    {
        let above = point.y <= 0.;
        let beat = app.note_grid_beat(grid, point.y, Some(above));
        Some(styled_note(
            app,
            kind,
            beat,
            beat,
            grid.note_x(point.x),
            above,
        ))
    } else {
        None
    };
    for above in [true, false] {
        let sign = if above { 1. } else { -1. };
        let project = |p: Pos2| plane.screen(pos2(p.x, p.y * sign));
        let clip = Rect::from_two_pos(
            pos2(bounds.left(), bounds.top() * sign),
            pos2(bounds.right(), bounds.bottom() * sign),
        );
        let mut batch = NoteBatch::projected(&painter, clip, &project);
        let mut outlines = Vec::new();
        for &candidate in &candidates {
            let Some((index, original)) = notes.get(candidate) else {
                continue;
            };
            if (original.above == 1) != above {
                continue;
            }
            let id = NoteId {
                line: app.line,
                index: *index,
            };
            if matches!(&app.timeline.drag, Some(Gesture::Erase { selection, .. }) if selection.notes.binary_search(&id).is_ok())
            {
                continue;
            }
            let note = gesture_note(app, id, original);
            if note.end_time.as_f64() < grid.beat - 1e-8 {
                continue;
            }
            let highlighted = app.options.preview_double_hint && app.note_highlights.contains(&id);
            let style = app.skin.as_ref().map(|skin| {
                if highlighted {
                    &skin.highlighted
                } else {
                    &skin.normal
                }
            });
            if let Some(&[x, y]) = app.preview.placement.echoes.get(index)
                && std::ptr::eq(note.as_ref(), original)
            {
                let clip = painter.clip_rect();
                let target = clip.min + vec2(x * clip.width(), y * clip.height());
                let point = plane.screen(pos2(
                    grid.x(note.x),
                    app.note_grid_y(grid, note.start_time.as_f64(), above),
                ));
                if clip.contains(point) && point.distance(target) > 3. {
                    painter.extend(Shape::dashed_line(
                        &[point, target],
                        Stroke::new(1_f32, accent().gamma_multiply(0.65)),
                        4.,
                        4.,
                    ));
                }
            }
            let bounds = sprite(app, &mut batch, grid, &note, false, style);
            if app.selected == Some(id) || app.tools.selection.notes.binary_search(&id).is_ok() {
                outlines.push((
                    bounds,
                    note.kind == NoteKind::Hold,
                    grid.x(note.x),
                    app.note_grid_y(grid, note.start_time.as_f64(), true),
                    app.note_grid_y(grid, note.end_time.as_f64(), true),
                ));
            }
        }
        if let Some(note) = ghost.as_ref().filter(|note| (note.above == 1) == above) {
            let style = app.skin.as_ref().map(|skin| &skin.normal);
            let rect = sprite(app, &mut batch, grid, note, true, style);
            outlines.push((rect, false, 0., 0., 0.));
        }
        batch.flush();
        for (rect, handles, x, head, end) in outlines {
            outline(&painter, rect.expand(2.), project, accent());
            if handles {
                for y in [head, end] {
                    painter.circle_filled(project(pos2(x, y)), 3.5, accent());
                }
            }
        }
    }
    if let Some(Gesture::Box {
        origin, current, ..
    }) = &app.timeline.drag
    {
        let rect = Rect::from_two_pos(*origin, *current);
        painter.add(Shape::convex_polygon(
            corners(rect).map(|point| plane.screen(point)).to_vec(),
            accent().gamma_multiply(0.18),
            Stroke::NONE,
        ));
        outline(&painter, rect, |p| plane.screen(p), accent());
    }
    if let Some(frame) = scale_frame {
        outline(
            &painter,
            frame.bounds,
            |p| plane.screen(p),
            accent().gamma_multiply(0.6),
        );
        for handle in frame.handles {
            painter.circle_filled(plane.screen(handle), 6., accent());
        }
    }
}

fn styled_note(
    app: &Workbench,
    kind: NoteKind,
    start: Beat,
    end: Beat,
    x: f64,
    above: bool,
) -> Note {
    let mut note = Note {
        kind,
        start_time: start,
        end_time: end,
        x,
        ..Default::default()
    };
    app.options
        .new_note_defaults
        .apply_style(&mut note, NoteCreationPolicy::DirectPlacement { above });
    note
}

fn sprite(
    app: &Workbench,
    batch: &mut NoteBatch<'_>,
    grid: Grid,
    note: &Note,
    ghost: bool,
    skin: Option<&phistudio_prpr::SkinStyle>,
) -> Rect {
    let x = grid.x(note.x);
    let head = app.note_grid_y(grid, note.start_time.as_f64(), true);
    let end = if note.kind == NoteKind::Hold {
        app.note_grid_y(grid, note.end_time.as_f64(), true)
    } else {
        head
    };
    let width = grid.note_width * (note.size.abs() as f32).clamp(0.1, 16.);
    if let Some(skin) = skin {
        return draw_texture_at(batch, pos2(x, head), end, width, note.kind, skin, ghost);
    }
    let color = match note.kind {
        NoteKind::Tap => tap(),
        NoteKind::Hold => hold(),
        NoteKind::Flick => flick(),
        NoteKind::Drag => drag(),
    };
    let rect = Rect::from_min_max(
        pos2(x - width / 2., end - 4.),
        pos2(x + width / 2., head + 4.),
    );
    batch.fill_preview(
        rect,
        if ghost {
            color.gamma_multiply(0.6)
        } else {
            color
        },
    );
    rect
}

fn corners(rect: Rect) -> [Pos2; 4] {
    [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ]
}

fn outline(painter: &Painter, rect: Rect, map: impl Fn(Pos2) -> Pos2, color: Color32) {
    painter.add(Shape::closed_line(
        corners(rect).map(map).to_vec(),
        Stroke::new(1_f32, color),
    ));
}

fn line(painter: &Painter, plane: Plane, points: [Pos2; 2], major: bool) {
    painter.line_segment(
        points.map(|p| plane.screen(p)),
        Stroke::new(
            0.75_f32,
            Color32::from_white_alpha(if major { 68 } else { 31 }),
        ),
    );
}

fn inset_start([start, end]: [Pos2; 2], clip: Rect) -> Option<Pos2> {
    let clip = clip.shrink(8.);
    let delta = end - start;
    let mut first = 0_f32;
    let mut last = 1_f32;
    for (origin, direction, min, max) in [
        (start.x, delta.x, clip.left(), clip.right()),
        (start.y, delta.y, clip.top(), clip.bottom()),
    ] {
        if direction.abs() < 1e-5 {
            if origin < min || origin > max {
                return None;
            }
        } else {
            let a = (min - origin) / direction;
            let b = (max - origin) / direction;
            first = first.max(a.min(b));
            last = last.min(a.max(b));
        }
    }
    (first <= last).then(|| start + delta * first)
}
