use super::*;

pub(super) fn update(app: &mut Workbench, pos: Pos2) {
    let Some(mut gesture) = app.timeline.drag.take() else {
        return;
    };
    let previous = sound_position(app, &gesture, app.timeline.division);
    match &mut gesture {
        Gesture::Batch(d) => d.update(app, pos),
        Gesture::Position(d) => d.update(app, pos),
        Gesture::SelectionScale {
            control,
            origin,
            anchor,
            factor,
            moved,
            ..
        } => {
            *moved |= pos.distance(*origin) > app.options.handles.input.slop;
            if *moved {
                control.dx = pos.x - origin.x;
                (*anchor, *factor) = control.result();
            }
        }
        Gesture::Box { current, .. } => *current = pos,
        Gesture::Erase {
            selection,
            stories,
            grid,
            last,
        } => {
            let steps = ((pos.distance(*last) / 8.).ceil() as usize).clamp(1, 256);
            selection
                .events
                .extend(super::selection::erase_event_stroke(app, *grid, *last, pos));
            for i in 1..=steps {
                let point = *last + (pos - *last) * (i as f32 / steps as f32);
                selection.notes.extend(
                    super::selection::note_hits(app, *grid, point)
                        .into_iter()
                        .map(|(id, _)| id),
                );
                if crate::story_grid::active(app) {
                    stories.extend(crate::story_grid::hits(app, grid.events(), point));
                }
            }
            *selection = std::mem::take(selection).normalized();
            *last = pos;
        }
        Gesture::SelectionMove {
            handle,
            horizontal,
            origin,
            grid,
            beats,
            x,
            earliest,
            x_range,
            note_surface,
            moved,
            ..
        } => {
            let h = &app.options.handles;
            *moved |= pos.distance(*origin) > if *handle { h.input.slop } else { SLOP };
            if *moved {
                let mut delta = pos - *origin;
                if *handle {
                    delta *= h.input.sensitivity;
                    if h.notes.lock && h.notes.x && h.notes.time {
                        horizontal.get_or_insert(delta.x.abs() >= delta.y.abs());
                    }
                    if !h.notes.x || *horizontal == Some(false) {
                        delta.x = 0.;
                    }
                    if !h.notes.time || *horizontal == Some(true) {
                        delta.y = 0.;
                    }
                }
                let pos = *origin + delta;
                let side = grid.placement.map(|_| origin.y <= 0.);
                if let Ok(delta) = Beat::from_grid(
                    app.note_grid_raw_beat(*grid, pos.y, side)
                        - app.note_grid_raw_beat(*grid, origin.y, side),
                    grid.division,
                ) {
                    *beats = delta.max(Beat::ZERO.checked_sub(*earliest).unwrap_or(Beat::ZERO));
                }
                if *note_surface {
                    let step = 1350. / (grid.lanes.max(2) - 1) as f64;
                    let raw = grid.x_delta(pos.x - origin.x);
                    let delta = if grid.snap_x_enabled {
                        (raw / step).round() * step
                    } else {
                        raw
                    };
                    *x = if grid.placement.is_none()
                        && grid.camera_x == 0.
                        && x_range[0] >= -675.
                        && x_range[1] <= 675.
                    {
                        delta.clamp(-675. - x_range[0], 675. - x_range[1])
                    } else {
                        delta
                    };
                }
            }
        }
        Gesture::Event(gesture) => crate::event_grid::update(gesture, pos),
        Gesture::Story(d) => crate::story_grid::update(d, pos),
        Gesture::Noise(d) => crate::noise_ui::grid::update(app, d, pos),
        Gesture::Shader(d) => crate::shader_ui::grid::update(app, d, pos),
        Gesture::Tap {
            origin,
            grid,
            moved,
            intent,
        } => {
            let events = matches!(
                intent,
                Intent::SelectEvent(..)
                    | Intent::SelectStory(..)
                    | Intent::Inspect { events: true, .. }
            );
            let dedicated =
                matches!(intent, Intent::Inspect { .. }) && app.advanced.right_mode.dedicated();
            let panel_scroll = if events {
                app.multi_active(true)
            } else {
                app.multi_active(false) && !app.multi_line.merged
            };
            let delta = pos - *origin;
            *moved |= delta.length() > SLOP;
            if *moved {
                if app.timeline.navigation_axis.is_none() {
                    if delta.y.abs() > 8. && delta.y.abs() >= delta.x.abs() * 0.6 {
                        app.timeline.navigation_axis = Some(false);
                    } else if grid.placement.is_none()
                        && !matches!(intent, Intent::Seek)
                        && (!events || panel_scroll || dedicated)
                        && (!app.options.lock_horizontal
                            || panel_scroll
                            || dedicated
                            || matches!(intent, Intent::SelectShader(..)))
                        && (if events { grid.event_rect } else { grid.rect }).contains(*origin)
                        && delta.x.abs() > 18.
                        && delta.x.abs() > delta.y.abs() * 2.
                    {
                        app.timeline.navigation_axis = Some(true);
                    }
                }
                let Some(horizontal) = app.timeline.navigation_axis else {
                    app.timeline.drag = Some(gesture);
                    return;
                };
                if horizontal {
                    if dedicated {
                        app.timeline.input.panel_navigation = true;
                        if app.advanced.right_mode == crate::advanced_ui::RightMode::Shaders {
                            crate::shader_ui::layout::navigate(app, *grid, events, delta.x);
                        } else if !events {
                            app.noise.offset = grid.camera_x;
                            crate::noise_ui::layout::pan(app, *grid, -f64::from(delta.x));
                        }
                    } else if matches!(intent, Intent::SelectShader(..)) {
                        app.timeline.input.panel_navigation = true;
                        crate::shader_ui::layout::navigate(
                            app,
                            *grid,
                            app.shaders.animation_track().is_some(),
                            delta.x,
                        );
                    } else if panel_scroll {
                        app.timeline.input.panel_navigation = true;
                        let i = usize::from(app.multi_line.events);
                        app.multi_line.offsets[i] =
                            (app.timeline.input.panel_offset - delta.x).max(0.);
                    } else {
                        app.timeline.camera_x = (grid.camera_x
                            - delta.x as f64 / grid.rect.width() as f64 * 1350.)
                            .clamp(-100_000., 100_000.);
                    }
                } else {
                    app.set_grid_beat(
                        (grid.beat + (delta.y * grid.scroll_speed / grid.zoom) as f64).max(0.),
                    );
                }
            }
        }
        Gesture::Create {
            start,
            end,
            grid,
            above,
            ..
        } => {
            let beat = app.note_grid_beat(*grid, pos.y, *above);
            let next_tick = start
                .checked_add(Beat::new(0, 1, grid.division).unwrap())
                .unwrap_or(*start);
            *end = if above.is_some() && beat < *start {
                beat
            } else {
                beat.max(next_tick)
            };
        }
        Gesture::Move {
            original,
            current,
            origin,
            grid,
            moved,
            ..
        } => {
            *moved |= pos.distance(*origin) > SLOP;
            if *moved {
                *current = original.clone();
                current.x = grid.snap_x(original.x + grid.x_delta(pos.x - origin.x));
                let side = Some(original.above == 1);
                if let Ok(delta) = app
                    .note_grid_beat(*grid, pos.y, side)
                    .checked_sub(app.note_grid_beat(*grid, origin.y, side))
                    && let Ok(start) = original.start_time.checked_add(delta)
                {
                    let start = start.max(Beat::ZERO);
                    if let Ok(end) = start
                        .checked_sub(original.start_time)
                        .and_then(|d| original.end_time.checked_add(d))
                    {
                        current.start_time = start;
                        current.end_time = end;
                    }
                }
            }
        }
        Gesture::Resize {
            current,
            start_handle,
            origin,
            grid,
            moved,
            ..
        } => {
            *moved |= pos.distance(*origin) > SLOP;
            if *moved {
                let tick = Beat::new(0, 1, grid.division).unwrap();
                let beat = app.note_grid_beat(*grid, pos.y, Some(current.above == 1));
                if *start_handle {
                    current.start_time = beat
                        .min(current.end_time.checked_sub(tick).unwrap_or(Beat::ZERO))
                        .max(Beat::ZERO);
                } else {
                    current.end_time = beat.max(
                        current
                            .start_time
                            .checked_add(tick)
                            .unwrap_or(current.start_time),
                    );
                }
            }
        }
    }
    if (!crate::selection_controls::active(&gesture) || app.options.handles.input.sound)
        && sound_position(app, &gesture, app.timeline.division) != previous
    {
        app.sounds
            .emit(phistudio_core::EditorSoundEvent::MoveResize);
    }
    app.timeline.drag = Some(gesture);
}

// Compare snapped preview positions, not pointer pixels or the eventual commit.
fn sound_position(app: &Workbench, gesture: &Gesture, division: i32) -> Option<(Beat, Beat, i64)> {
    match gesture {
        Gesture::Move { id, .. } | Gesture::Resize { id, .. }
            if app.editor.document().note(id.line, id.index).is_err() =>
        {
            return None;
        }
        Gesture::Event(crate::event_grid::EventGesture::Edit { id, .. })
            if app.editor.document().event(*id).is_err() =>
        {
            return None;
        }
        _ => {}
    }
    let beat = |b: Beat| Beat::from_grid(b.as_f64(), division).unwrap_or(b);
    let lane = |x: f64, grid: &Grid| {
        let step = 1350. / (grid.lanes.max(2) - 1) as f64;
        (x / step).round() as i64
    };
    match gesture {
        Gesture::Move { current, grid, .. } | Gesture::Resize { current, grid, .. } => Some((
            beat(current.start_time),
            beat(current.end_time),
            lane(current.x, grid),
        )),
        Gesture::Event(crate::event_grid::EventGesture::Edit { current, .. }) => {
            Some((beat(current.start_time), beat(current.end_time), 0))
        }
        Gesture::SelectionMove { beats, x, grid, .. } => {
            Some((beat(*beats), Beat::ZERO, lane(*x, grid)))
        }
        Gesture::SelectionScale { factor, .. } => {
            Some((Beat::ZERO, Beat::ZERO, (factor * 20.).round() as i64))
        }
        _ => None,
    }
}
