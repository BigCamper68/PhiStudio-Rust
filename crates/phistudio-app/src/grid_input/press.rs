use super::*;

pub(super) fn begin(app: &mut Workbench, grid: Grid, pos: Pos2, additive: bool) {
    // A press may become a pan or a pinch. Defer even the line change until
    // a completed tap, since input_line_grid can clear the current draft.
    let events = grid.event_rect.contains(pos);
    let inspecting = !app.advanced.right_mode.dedicated()
        && (grid.rect.contains(pos) || events)
        && app.inspector_dirty();
    // Handles belong to the full pane and may straddle a gap between line columns.
    let control = if inspecting {
        Some(Gesture::inspect(grid, pos, events, additive))
    } else {
        crate::selection_controls::begin(app, grid, pos)
    };
    let Some(grid) = (if control.is_some() {
        Some(grid)
    } else {
        app.input_line_grid(grid, pos)
    }) else {
        return;
    };
    app.timeline.input.pointer_active = true;
    app.timeline.navigation_axis = None;
    app.timeline.input.panel_navigation = false;
    app.timeline.input.panel_offset = app.multi_line.offsets[usize::from(app.multi_line.events)];
    if let Some(drag) = control {
        app.timeline.drag = Some(drag);
        return;
    }
    if grid.placement.is_none() && app.noise_note_picker_active() {
        let intent = if pos.x < grid.rect.left() {
            Intent::Seek
        } else {
            pick(app, grid, pos).map_or(Intent::Pan, |(id, _)| Intent::PickNoiseNote(id))
        };
        app.timeline.drag = Some(Gesture::Tap {
            origin: pos,
            grid,
            intent,
            moved: false,
        });
        return;
    }
    if grid.rect.contains(pos) {
        app.tools.scope = crate::toolkit::Scope::Notes;
    } else if grid.event_rect.contains(pos) {
        app.tools.scope = crate::toolkit::Scope::Events;
    }
    if app.editor.read_only() && !app.advanced.right_mode.dedicated() {
        let (grid, intent) = if pos.x < grid.rect.left() {
            (grid, Intent::Seek)
        } else if grid.event_rect.contains(pos) && crate::story_grid::active(app) {
            let id = crate::story_grid::hits(app, grid.events(), pos)
                .first()
                .copied();
            (grid.events(), Intent::SelectStory(id, additive))
        } else if grid.event_rect.contains(pos) {
            let id = crate::event_grid::pick(app, grid.events(), pos).map(|(id, _)| id);
            (grid.events(), Intent::SelectEvent(id, additive))
        } else {
            (
                grid,
                Intent::Select(pick(app, grid, pos).map(|(id, _)| id), additive),
            )
        };
        app.timeline.drag = Some(Gesture::Tap {
            origin: pos,
            grid,
            intent,
            moved: false,
        });
        return;
    }
    if grid.placement.is_none()
        && (grid.rect.contains(pos) || grid.event_rect.contains(pos))
        && app.advanced.right_mode == crate::advanced_ui::RightMode::NoiseFields
    {
        app.timeline.drag = crate::noise_ui::grid::begin_dual(app, grid, pos, additive);
        return;
    }
    if grid.placement.is_none()
        && (grid.rect.contains(pos) || grid.event_rect.contains(pos))
        && app.advanced.right_mode == crate::advanced_ui::RightMode::Shaders
    {
        app.timeline.drag = crate::shader_ui::grid::begin_dual(app, grid, pos, additive);
        return;
    }
    if grid.placement.is_none() && app.advanced.right_mode.dedicated() && pos.x >= grid.rect.left()
    {
        // The divider is a navigation control, never an underlying note surface.
        app.timeline.drag = None;
        return;
    }
    if grid.event_rect.contains(pos)
        && crate::story_grid::active(app)
        && app.timeline.tool != Tool::Erase
        && app.timeline.tool != Tool::BoxSelect
    {
        app.timeline.drag = Some(crate::story_grid::begin(app, grid.events(), pos, additive));
        return;
    }
    let pending = |intent| Gesture::Tap {
        origin: pos,
        grid,
        intent,
        moved: false,
    };
    let gesture = if pos.x < grid.rect.left() {
        pending(Intent::Seek)
    } else if app.timeline.tool == Tool::BoxSelect {
        let selected = app.selection();
        let note = grid.rect.contains(pos)
            && pick(app, grid, pos)
                .is_some_and(|(id, _)| selected.notes.binary_search(&id).is_ok());
        let story = crate::story_grid::active(app)
            && grid.event_rect.contains(pos)
            && crate::story_grid::hits(app, grid.events(), pos)
                .iter()
                .any(|id| app.story_selection().contains(id));
        let event = !crate::story_grid::active(app)
            && grid.event_rect.contains(pos)
            && crate::event_grid::pick(app, grid.events(), pos)
                .is_some_and(|(id, _)| selected.events.binary_search(&id).is_ok());
        if !additive && story {
            crate::story_grid::begin(app, grid.events(), pos, false)
        } else if !additive && (note || event) {
            selection_move(app, grid, pos, note)
        } else {
            Gesture::Box {
                origin: pos,
                current: pos,
                grid,
                additive,
            }
        }
    } else if app.timeline.tool == Tool::Erase {
        Gesture::Erase {
            stories: if crate::story_grid::active(app) {
                crate::story_grid::hits(app, grid.events(), pos)
                    .into_iter()
                    .collect()
            } else {
                Default::default()
            },
            selection: erase_at(app, grid, pos),
            grid,
            last: pos,
        }
    } else if grid.event_rect.contains(pos) {
        app.tools.scope = crate::toolkit::Scope::Events;
        let picked = crate::event_grid::pick(app, grid.events(), pos).map(|(id, _)| id);
        if additive && app.timeline.tool != Tool::Event {
            pending(Intent::SelectEvent(picked, true))
        } else if app.timeline.tool != Tool::Event
            && picked.is_some_and(|id| app.selection().events.binary_search(&id).is_ok())
            && app.selection().len() + app.story_selection().len() > 1
        {
            selection_move(app, grid, pos, false)
        } else {
            crate::event_grid::begin(app, grid.events(), pos)
        }
    } else {
        match app.timeline.tool {
            Tool::BoxSelect | Tool::Erase => pending(Intent::Pan),
            Tool::Place(NoteKind::Hold) => {
                let above = grid.placement.map(|_| pos.y <= 0.);
                let start = app.note_grid_beat(grid, pos.y, above);
                Gesture::Create {
                    start,
                    end: start
                        .checked_add(Beat::new(0, 1, grid.division).unwrap())
                        .unwrap_or(start),
                    x: grid.note_x(pos.x),
                    kind: NoteKind::Hold,
                    above,
                    grid,
                }
            }
            Tool::Place(kind) => pending(Intent::Place(kind)),
            Tool::Select | Tool::Event => {
                app.tools.scope = crate::toolkit::Scope::Notes;
                let picked = if additive {
                    pick(app, grid, pos)
                } else {
                    pick_for_drag(app, grid, pos)
                };
                if let Some((id, note)) = picked {
                    app.line = id.line;
                    if additive {
                        pending(Intent::Select(Some(id), true))
                    } else if app.selection().notes.binary_search(&id).is_ok()
                        && app.selection().len() + app.story_selection().len() > 1
                    {
                        selection_move(app, grid, pos, true)
                    } else if app.selected == Some(id) {
                        let above = note.above == 1;
                        let start = pos.distance(pos2(
                            grid.x(note.x),
                            app.note_grid_y(grid, note.start_time.as_f64(), above),
                        ));
                        let end = pos.distance(pos2(
                            grid.x(note.x),
                            app.note_grid_y(grid, note.end_time.as_f64(), above),
                        ));
                        if note.kind == NoteKind::Hold && start.min(end) <= 14. {
                            Gesture::Resize {
                                id,
                                current: note,
                                start_handle: start <= end,
                                origin: pos,
                                grid,
                                moved: false,
                            }
                        } else {
                            Gesture::Move {
                                id,
                                original: note.clone(),
                                current: note,
                                origin: pos,
                                grid,
                                moved: false,
                            }
                        }
                    } else {
                        pending(Intent::Select(Some(id), false))
                    }
                } else {
                    pending(Intent::Select(None, additive))
                }
            }
        }
    };
    let mut gesture = gesture;
    if let Gesture::Box { grid, .. } | Gesture::Erase { grid, .. } = &mut gesture {
        *grid = app.multi_base(*grid);
    }
    app.timeline.drag = Some(gesture);
}
