use super::*;

use crate::touch::pinch_pair;

/// Process in event order, including a complete down/move/up batched in one
/// frame. `eligible` rejects presses covered by a window or popup.
pub fn handle(
    app: &mut Workbench,
    events: &[Event],
    grid: Grid,
    area: Rect,
    eligible: impl Fn(Pos2) -> bool,
    canceled: bool,
) {
    let picking_note = app.noise_note_picker_active();
    let adapted = if picking_note || grid.placement.is_some() {
        None
    } else {
        app.plugin_grid_input(events, grid, area, &eligible, canceled)
    };
    let events = adapted.as_deref().unwrap_or(events);
    app.multi_line.base = Some(grid);
    if canceled {
        app.timeline.input.cycle = None;
        app.timeline.drag = None;
        app.timeline.input.pointer_active = false;
        // A second finger promotes the draft to a pinch. Other cancellations
        // also stop playback intent, including suspend and canceled touches.
        if !events.iter().any(|e| {
            matches!(
                e,
                Event::Touch {
                    phase: TouchPhase::Start,
                    ..
                }
            )
        }) {
            app.transport.playing = false;
        }
    }
    let mut suppress_pointer = app.timeline.input.pinch.is_some();
    for event in events {
        match *event {
            Event::Touch { id, phase, pos, .. } => match phase {
                TouchPhase::Start => {
                    if app.timeline.input.touches.is_empty() {
                        app.timeline.input.owns_touches = area.contains(pos) && eligible(pos);
                    }
                    if app.timeline.input.owns_touches {
                        app.timeline.input.touches.insert(id.0, pos);
                        if (app.options.handles.input.cancel
                            || !app
                                .timeline
                                .drag
                                .as_ref()
                                .is_some_and(crate::selection_controls::active))
                            && app.timeline.input.pinch.is_none()
                            && let Some((center, distance)) =
                                pinch_pair(&app.timeline.input.touches)
                        {
                            app.timeline.drag = None;
                            app.timeline.input.cycle = None;
                            app.timeline.input.pointer_active = false;
                            app.timeline.input.pinch = Some(Pinch {
                                grid,
                                center,
                                distance,
                            });
                            suppress_pointer = true;
                        }
                    }
                }
                TouchPhase::Move => {
                    if let Some(point) = app.timeline.input.touches.get_mut(&id.0) {
                        *point = pos;
                    }
                    if let (Some(pinch), Some((center, distance))) = (
                        &app.timeline.input.pinch,
                        pinch_pair(&app.timeline.input.touches),
                    ) {
                        let zoom = pinch_zoom(pinch.grid.zoom, distance, pinch.distance);
                        let origin = pinch.grid;
                        let anchor_y = pinch.center.y;
                        zoom_grid(app, origin, zoom, anchor_y, center.y);
                    }
                }
                TouchPhase::End | TouchPhase::Cancel => {
                    if phase == TouchPhase::Cancel {
                        app.timeline.drag = None;
                        app.timeline.input.pointer_active = false;
                        app.transport.playing = false;
                    }
                    app.timeline.input.touches.remove(&id.0);
                    if app.timeline.input.touches.is_empty() {
                        app.timeline.input.pinch = None;
                        app.timeline.input.owns_touches = false;
                    }
                }
            },
            Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers,
            } if !suppress_pointer && !canceled => {
                if pressed {
                    if area.contains(pos) && eligible(pos) {
                        begin(
                            app,
                            grid,
                            pos,
                            app.tools.additive
                                || modifiers.shift
                                || modifiers.ctrl
                                || modifiers.command,
                        );
                    }
                } else if app.timeline.drag.is_some() || app.timeline.input.pointer_active {
                    update(app, pos);
                    finish(app, pos);
                    if picking_note && !app.noise_note_picker_active() {
                        break;
                    }
                }
            }
            Event::PointerMoved(pos) if !suppress_pointer && !canceled => update(app, pos),
            Event::Zoom(factor) if factor.is_finite() && factor > 0. && !suppress_pointer => {
                if let Some(pos) = app
                    .timeline
                    .hover
                    .filter(|p| area.contains(*p) && eligible(*p))
                {
                    let zoom = pinch_zoom(app.timeline.zoom, factor, 1.);
                    zoom_grid(app, grid, zoom, pos.y, pos.y);
                    app.timeline.drag = None;
                    app.timeline.input.cycle = None;
                    app.timeline.input.pointer_active = false;
                }
            }
            Event::MouseWheel { delta, .. }
                if app
                    .timeline
                    .hover
                    .is_some_and(|p| area.contains(p) && eligible(p)) =>
            {
                if app.advanced.right_mode == crate::advanced_ui::RightMode::Shaders
                    && delta.x.abs() > delta.y.abs()
                {
                    let keys = app
                        .timeline
                        .hover
                        .is_some_and(|p| grid.event_rect.contains(p));
                    crate::shader_ui::layout::pan(app, grid, keys, -f64::from(delta.x));
                } else if app.advanced.right_mode == crate::advanced_ui::RightMode::NoiseFields
                    && delta.x.abs() > delta.y.abs()
                {
                    let keys = app
                        .timeline
                        .hover
                        .is_some_and(|p| grid.event_rect.contains(p));
                    if !keys {
                        crate::noise_ui::layout::pan(app, grid, -f64::from(delta.x));
                    }
                } else if delta.x.abs() > delta.y.abs()
                    && app
                        .timeline
                        .hover
                        .is_some_and(|p| app.multi_active(grid.event_rect.contains(p)))
                {
                    let i = usize::from(app.multi_line.events);
                    app.multi_line.offsets[i] = (app.multi_line.offsets[i] - delta.x).max(0.);
                } else {
                    app.set_grid_beat(
                        (app.grid_beat()
                            + (delta.y * app.options.scroll_speed) as f64
                                / app.timeline.zoom as f64)
                            .max(0.),
                    );
                }
                app.timeline.drag = None;
                app.timeline.input.cycle = None;
                app.timeline.input.pointer_active = false;
            }
            _ => {}
        }
    }
}

fn zoom_grid(app: &mut Workbench, grid: Grid, zoom: f32, anchor_y: f32, current_y: f32) {
    app.timeline.zoom = zoom;
    // In Preview the base grid zoom changes scrub sensitivity. The projected
    // beat positions and judgment line follow the chart's native scale.
    if grid.placement.is_none() {
        let anchor = grid.raw_beat(anchor_y);
        app.set_grid_beat((anchor - ((grid.baseline() - current_y) / zoom) as f64).max(0.));
    }
}
