use super::*;

pub(super) fn finish(app: &mut Workbench, pos: egui::Pos2) {
    if app.timeline.navigation_axis.take() == Some(true)
        && !std::mem::take(&mut app.timeline.input.panel_navigation)
    {
        let step = 1350. / (app.timeline.lanes.max(2) - 1) as f64;
        let nearest = (app.timeline.camera_x / step).round() * step;
        app.timeline.camera_x = if app.timeline.camera_x.abs() < step * 0.45 {
            0.
        } else {
            nearest
        };
    }
    app.timeline.input.pointer_active = false;
    let gesture = app.timeline.drag.take();
    crate::selection_controls::released(app, gesture.as_ref(), pos);
    let revision = app.editor.revision();
    // Each handle edits only its own pane. The other pane's IDs remain valid.
    let mixed = match &gesture {
        Some(Gesture::Batch(_) | Gesture::SelectionScale { .. })
        | Some(Gesture::SelectionMove { handle: true, .. })
            if !app.tools.selection.notes.is_empty() && !app.tools.selection.events.is_empty() =>
        {
            Some(app.selection())
        }
        _ => None,
    };
    let move_resize = matches!(
        gesture.as_ref(),
        Some(
            Gesture::Move { moved: true, .. }
                | Gesture::Resize { moved: true, .. }
                | Gesture::SelectionMove { moved: true, .. }
                | Gesture::SelectionScale { moved: true, .. }
                | Gesture::Event(crate::event_grid::EventGesture::Edit { moved: true, .. })
        )
    );
    let preserve_properties_position = match gesture.as_ref() {
        Some(
            Gesture::Move { moved, .. }
            | Gesture::Resize { moved, .. }
            | Gesture::SelectionMove { moved, .. }
            | Gesture::SelectionScale { moved, .. },
        ) => *moved,
        Some(Gesture::Event(crate::event_grid::EventGesture::Edit { moved, .. })) => *moved,
        Some(Gesture::Batch(_)) => true,
        Some(Gesture::Story(story)) => story.id.is_some() && story.moved,
        Some(Gesture::Shader(shader)) => shader.edits_existing(),
        Some(Gesture::Noise(noise)) => noise.edits_existing(),
        _ => false,
    };
    let properties_scroll = app.windows.scroll_to_properties;
    if let Some(gesture) = &gesture
        && crate::picking::finish_tap(app, gesture)
    {
        return;
    }
    match gesture {
        Some(Gesture::Position(d)) => d.finish(app),
        Some(Gesture::Batch(d)) => d.finish(app),
        Some(Gesture::SelectionScale {
            selection,
            anchor,
            factor,
            moved: true,
            ..
        }) => {
            let edit = phistudio_core::tools::transform(
                app.editor.document(),
                &selection,
                Transform::ScaleX { anchor, factor },
            );
            app.apply_tool(edit);
        }
        Some(Gesture::Box {
            origin,
            current,
            grid,
            additive,
        }) => {
            if origin.distance(current) <= SLOP {
                if grid.rect.contains(current) {
                    let id = pick(app, grid, current).map(|(id, _)| id);
                    app.toggle_note(id, additive);
                } else if grid.event_rect.contains(current) {
                    if crate::story_grid::active(app) {
                        let id = crate::story_grid::hits(app, grid.events(), current)
                            .first()
                            .copied();
                        app.toggle_story(id, additive);
                    } else {
                        let id =
                            crate::event_grid::pick(app, grid.events(), current).map(|(id, _)| id);
                        app.toggle_event(id, additive);
                    }
                }
                app.transport.playing = false;
                return;
            }
            if Rect::from_two_pos(origin, current).intersects(grid.rect)
                && Rect::from_two_pos(origin, current).intersects(grid.event_rect)
            {
                app.tools.scope = crate::toolkit::Scope::Both;
            }
            let selection = box_selection(app, grid, origin, current);
            let stories = if crate::story_grid::active(app) {
                crate::story_grid::box_hits(app, grid.events(), Rect::from_two_pos(origin, current))
            } else {
                vec![]
            };
            app.select_candidates(selection, stories, additive);
            let empty = app.selection().is_empty() && app.story_selection().is_empty();
            if empty {
                app.reveal_grid_selection(false);
            }
            app.transport.playing = false;
        }
        Some(Gesture::Erase {
            selection, stories, ..
        }) => {
            if app.has_gesture_hook(phistudio_sdk::BEFORE_DELETE) {
                let payload = phistudio_sdk::ActionIntercept {
                    action: phistudio_sdk::EditorAction::DeleteSelection,
                    version: app.plugin_version(),
                    source: None,
                    line: app.line,
                    beat: app.transport.beat,
                    playing: app.transport.playing,
                    selection: phistudio_sdk::EditorSelectionCounts {
                        notes: selection.notes.len(),
                        events: selection.events.len(),
                        story: stories.len(),
                    },
                };
                app.guard_gesture(
                    phistudio_sdk::BEFORE_DELETE,
                    serde_json::json!(payload),
                    move |app, _| {
                        erase(app, selection, stories);
                        Ok(())
                    },
                );
            } else {
                erase(app, selection, stories);
            }
        }
        Some(Gesture::SelectionMove {
            selection,
            stories,
            beats,
            x,
            moved: true,
            ..
        }) => {
            if !selection.notes.is_empty() && app.has_gesture_hook(phistudio_sdk::BEFORE_NOTE_MOVE)
            {
                let payload = phistudio_sdk::ShiftIntercept {
                    version: app.plugin_version(),
                    beats: beats.triple(),
                    x,
                    selection: phistudio_sdk::EditorSelectionCounts {
                        notes: selection.notes.len(),
                        events: selection.events.len(),
                        story: stories.len(),
                    },
                };
                app.guard_gesture(
                    phistudio_sdk::BEFORE_NOTE_MOVE,
                    serde_json::json!(payload),
                    move |app, value| {
                        let (beats, x) = crate::plugins::hooks::shift(value)?;
                        app.apply_object_tool(phistudio_core::objects::transform(
                            app.editor.document(),
                            &selection,
                            &stories,
                            Transform::Shift { beats, x },
                        ));
                        Ok(())
                    },
                );
            } else {
                app.apply_object_tool(phistudio_core::objects::transform(
                    app.editor.document(),
                    &selection,
                    &stories,
                    Transform::Shift { beats, x },
                ));
            }
        }
        Some(Gesture::Tap {
            origin,
            grid,
            intent,
            moved: false,
        }) => match intent {
            Intent::Inspect { events, additive } => {
                use crate::advanced_ui::RightMode;
                match app.advanced.right_mode {
                    RightMode::Shaders => {
                        crate::shader_ui::grid::inspect_tap(app, grid, origin, events, additive)
                    }
                    RightMode::NoiseFields => {
                        crate::noise_ui::grid::inspect_tap(app, grid, origin, events, additive)
                    }
                    _ => inspect_tap(app, grid, origin, events, additive),
                }
            }
            Intent::PickNoiseNote(id) => {
                app.finish_noise_note_pick(Some(id));
            }
            Intent::SelectEvent(id, additive) => app.toggle_event(id, additive),
            Intent::SelectShader(id, true) => crate::shader_ui::grid::toggle(app, id),
            Intent::SelectShader(id, false) => crate::shader_ui::grid::select(app, id),
            Intent::SelectStory(id, additive) => {
                app.transport.playing = false;
                app.toggle_story(id, additive);
            }
            Intent::Place(kind) => {
                app.transport.playing = false;
                let above = grid.placement.map(|_| origin.y <= 0.);
                let start = app.note_grid_beat(grid, origin.y, above);
                add(app, kind, start, start, grid.note_x(origin.x), above);
            }
            Intent::Select(id, additive) => {
                app.transport.playing = false;
                app.toggle_note(id, additive);
            }
            Intent::Seek => {
                app.set_grid_beat(grid.beat(origin.y).as_f64());
            }
            Intent::Pan => {}
        },
        Some(Gesture::Create {
            start,
            end,
            x,
            kind,
            above,
            ..
        }) => {
            app.transport.playing = false;
            add(app, kind, start.min(end), start.max(end), x, above);
        }
        Some(Gesture::Event(gesture)) => crate::event_grid::finish(app, gesture),
        Some(Gesture::Story(d)) => crate::story_grid::finish(app, *d),
        Some(Gesture::Noise(d)) => crate::noise_ui::grid::finish(app, *d),
        Some(Gesture::Shader(d)) => crate::shader_ui::grid::finish(app, *d),
        Some(
            Gesture::Move {
                id,
                current,
                moved: true,
                ..
            }
            | Gesture::Resize {
                id,
                current,
                moved: true,
                ..
            },
        ) => {
            app.transport.playing = false;
            app.execute(Command::UpdateNote { id, note: current });
        }
        _ => {}
    }
    if let Some(before) = mixed
        && revision != app.editor.revision()
    {
        let mut after = app.selection();
        if after.events.is_empty() {
            after.events = before.events;
        }
        if after.notes.is_empty() {
            after.notes = before.notes;
        }
        app.set_selection(after);
        app.tools.scope = crate::toolkit::Scope::Both;
    }
    if move_resize && revision != app.editor.revision() {
        app.sounds.suppress_gesture_commit();
    }
    if preserve_properties_position {
        // Commits can remap source IDs and reselect the edited objects. Only an
        // explicit selection/creation should reveal Properties, not that remap.
        app.windows.scroll_to_properties = properties_scroll;
    }
}

// Only a tap that changes the selection leaves Properties. Resolve the
// target again after Apply, since editing time can reorder event indices.
fn inspect_tap(app: &mut Workbench, grid: Grid, pos: Pos2, events: bool, additive: bool) {
    let story = events && crate::story_grid::active(app);
    if app.inspector_dirty() {
        let Some((line, panel)) = app.line_grid_at(grid, pos) else {
            return;
        };
        let unchanged = if story {
            let target = crate::story_grid::hits(app, panel.events(), pos)
                .last()
                .copied();
            keeps_selection(target, app.advanced.story_selected, additive)
        } else if events && line == app.line {
            let target = crate::event_grid::pick(app, panel.events(), pos).map(|(id, _)| id);
            keeps_selection(target, app.events.selected, additive)
        } else {
            !events && additive && pick(app, panel, pos).is_none()
        };
        if unchanged {
            return;
        }
        app.guard_inspector(move |app| inspect_tap(app, grid, pos, events, additive));
        return;
    }
    let Some(panel) = app.input_line_grid(grid, pos) else {
        return;
    };
    app.transport.playing = false;
    if story {
        let id = crate::story_grid::hits(app, panel.events(), pos)
            .last()
            .copied();
        app.toggle_story(id, additive);
    } else if events {
        let id = crate::event_grid::pick(app, panel.events(), pos).map(|(id, _)| id);
        app.toggle_event(id, additive);
    } else {
        let id = pick(app, panel, pos).map(|(id, _)| id);
        app.toggle_note(id, additive);
    }
}

fn erase(
    app: &mut Workbench,
    selection: Selection,
    stories: std::collections::BTreeSet<crate::advanced_ui::StoryId>,
) {
    let anchor = app.anchor();
    let result = app.link_selection(&selection).and_then(|selection| {
        app.editor.erase_objects(
            &selection,
            stories
                .into_iter()
                .map(|id| (id.line, id.kind, id.index))
                .collect(),
        )
    });
    match result {
        Ok(changed) => {
            if changed {
                app.remember_anchor(anchor);
                app.transport.playing = false;
                app.select(None);
            }
            app.error = None;
        }
        Err(error) => app.error = Some(error.to_string()),
    }
}
