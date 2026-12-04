use super::*;
use crate::{
    grid_input::Gesture,
    theme::{accent, drag, flick, hold, tap},
    timeline::{NoteBatch, draw_texture_at, gesture_note},
};
use egui::{Color32, FontId, Painter, Shape, Stroke};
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
    let labels = beat_lines(app, &painter, plane, grid, first, last);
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
    draw_beat_labels(&painter, plane, labels);
}

struct BeatLabel {
    beat: i64,
    segments: [[Pos2; 2]; 2],
}

fn beat_lines(
    app: &Workbench,
    painter: &Painter,
    plane: Plane,
    grid: Grid,
    first: f64,
    last: f64,
) -> Vec<BeatLabel> {
    let points = |y| [pos2(grid.rect.left(), y), pos2(grid.rect.right(), y)];
    let beat_y = |beat| app.note_grid_y(grid, beat, false);
    let division = i64::from(app.timeline.division.max(1));
    let first_tick = (first * division as f64).ceil() as i64;
    let last_tick = (last * division as f64).floor() as i64;
    if app.options.minor_grid && last_tick.saturating_sub(first_tick) <= 8192 {
        let mut previous = f32::NEG_INFINITY;
        for tick in first_tick..=last_tick {
            if tick.rem_euclid(division) == 0 {
                continue;
            }
            let beat = tick as f64 / division as f64;
            let y = beat_y(beat);
            if y - previous >= 5. && y - beat_y(beat.floor()) >= 5. && beat_y(beat.ceil()) - y >= 5.
            {
                for y in [-y, y] {
                    line(painter, plane, points(y), false);
                }
                previous = y;
            }
        }
    }
    let first = first.ceil().max(0.) as i64;
    let last = last.floor() as i64;
    let stride = ((last.saturating_sub(first).max(0) as u64 / 4096) + 1).next_power_of_two() as i64;
    let first = first.saturating_add((-first).rem_euclid(stride));
    let mut labels = Vec::new();
    let mut previous = f32::NEG_INFINITY;
    for beat in std::iter::successors(Some(first), |beat| beat.checked_add(stride))
        .take_while(|&beat| beat <= last)
    {
        let y = beat_y(beat as f64);
        if y - previous < 1.5 {
            continue;
        }
        previous = y;
        let upper = points(-y);
        let lower = points(y);
        line(painter, plane, upper, true);
        if y >= 0.01 {
            line(painter, plane, lower, true);
        }
        if app.options.beat_labels {
            labels.push(BeatLabel {
                beat,
                segments: [upper, lower].map(|segment| segment.map(|p| plane.screen(p))),
            });
        }
    }
    labels
}

fn draw_beat_labels(painter: &Painter, plane: Plane, mut labels: Vec<BeatLabel>) {
    // Keep the next beat visible until it reaches the judgment line. Beyond
    // it, keep prioritizing whole beats when the grid is dense.
    let next = labels.first().map(|label| label.beat);
    labels.sort_by_key(|label| {
        (
            next != Some(label.beat),
            std::cmp::Reverse(label.beat.trailing_zeros()),
        )
    });
    let clip = painter.clip_rect();
    let mut occupied = Vec::<Rect>::new();
    for label in labels {
        let segments = label.segments.map(|segment| visible_segment(segment, clip));
        if segments.iter().all(Option::is_none) {
            continue;
        }
        let galley = painter.layout_no_wrap(
            label.beat.to_string(),
            FontId::monospace(10.),
            Color32::from_white_alpha(192),
        );
        let size = galley.size();
        if size.x > clip.width() || size.y > clip.height() {
            continue;
        }
        let mut boxes =
            segments.map(|segment| segment.map(|segment| beat_label_rect(segment, clip, size)));
        if let ([Some(above), Some(below)], Some(segment)) = (boxes, segments[1]) {
            boxes[1] = Some(separate_mirrored_label(plane, above, below, segment[1]));
        }
        // Thin out a whole beat together so one side cannot disappear first
        // because its label is crowded while the other one is still visible.
        let padded = |rect: Rect| rect.expand(2.).intersect(clip);
        if boxes
            .into_iter()
            .flatten()
            .map(padded)
            .any(|rect| occupied.iter().any(|other| other.intersects(rect)))
        {
            continue;
        }
        for rect in boxes.into_iter().flatten() {
            occupied.push(padded(rect));
            painter.rect_filled(rect.expand(1.), 2., Color32::from_black_alpha(160));
            painter.galley(rect.min, galley.clone());
        }
    }
}

fn separate_mirrored_label(plane: Plane, above: Rect, below: Rect, end: Pos2) -> Rect {
    let delta = below.center() - above.center();
    let size = below.size();
    let normal_span = size.dot(vec2(plane.down.x.abs(), plane.down.y.abs()));
    let tangent_span = size.dot(vec2(plane.along.x.abs(), plane.along.y.abs()));
    // Start separating the pair before the text overlaps. Both centers stay
    // on their own strokes and remain readable even at the hit beat.
    let spread = (2. - delta.dot(plane.down).abs() / normal_span.max(f32::EPSILON)).clamp(0., 1.);
    let needed = (tangent_span + 2. - delta.dot(plane.along)).max(0.) * spread;
    let available = (end - below.center()).dot(plane.along).max(0.);
    below.translate(plane.along * needed.min(available))
}

fn beat_label_rect([start, end]: [Pos2; 2], clip: Rect, size: Vec2) -> Rect {
    let delta = end - start;
    let direction = delta.normalized();
    let inset = clip.shrink2(size * 0.5);
    let clearance = |point: f32, component: f32, min: f32, max: f32| {
        if component > 1e-5 {
            (min - point) / component
        } else if component < -1e-5 {
            (max - point) / component
        } else {
            0.
        }
    };
    // Move the text along its stroke to make room. At a corner, let the
    // viewport crop the text instead of sliding it away from the stroke.
    let offset = 0_f32
        .max(clearance(start.x, direction.x, inset.left(), inset.right()))
        .max(clearance(start.y, direction.y, inset.top(), inset.bottom()))
        .min(delta.length() * 0.5)
        .min(size.x.max(size.y) * 2.);
    Rect::from_center_size(start + direction * offset, size)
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
    if let Some(skin) = skin {
        return draw_texture_at(
            batch,
            pos2(x, head),
            end,
            grid.note_width,
            note,
            skin,
            ghost,
        );
    }
    let width = grid.note_width * grid_input::note_width_scale(note);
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

fn visible_segment([start, end]: [Pos2; 2], clip: Rect) -> Option<[Pos2; 2]> {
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
    (first <= last).then(|| [start + delta * first, start + delta * last])
}
