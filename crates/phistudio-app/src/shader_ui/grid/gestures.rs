use super::*;

pub(crate) fn tap(gesture: &ShaderGesture) -> Option<(Grid, Pos2)> {
    match gesture {
        ShaderGesture::Edit(d) if !d.creating && !d.moved => Some((d.grid, d.origin)),
        _ => None,
    }
}

pub(crate) fn begin_dual(
    app: &mut Workbench,
    grid: Grid,
    pos: Pos2,
    additive: bool,
) -> Option<Gesture> {
    app.refresh_shaders();
    let keys = grid.event_rect.contains(pos);
    let mut surface = if keys {
        grid.events()
    } else {
        Grid {
            event_rect: grid.rect,
            ..grid
        }
    };
    let parameter = if keys {
        if let Some(parameter) = layout::parameter_at(app, surface, pos) {
            Some(parameter)
        } else {
            return Some(Gesture::Shader(Box::new(ShaderGesture::Navigate {
                grid: surface,
                origin: pos,
                offset: app.shaders.offsets[1],
                horizontal: None,
            })));
        }
    } else {
        None
    };
    surface.camera_x = app.shaders.offsets[usize::from(keys)];
    if app.inspector_dirty() {
        return Some(Gesture::inspect(surface, pos, keys, additive));
    }
    focus(app, parameter, additive);
    begin(app, surface, pos, additive)
}

fn focus(app: &mut Workbench, parameter: Option<String>, additive: bool) {
    let keys = parameter.is_some();
    if additive
        && app.shaders.selection.is_empty()
        && keys == app.shaders.animation_track().is_some()
    {
        let index = if keys {
            app.shaders.animation.as_ref().map(|a| a.index)
        } else {
            app.shaders.selected
        };
        if let Some(index) = index {
            let item = Item::new(app.shaders.animation_track(), index);
            app.shaders.selection.insert(item);
        }
    }
    app.focus_shader_grid(parameter);
}

pub(crate) fn inspect_tap(app: &mut Workbench, grid: Grid, pos: Pos2, keys: bool, additive: bool) {
    let parameter = if keys {
        let Some(name) = layout::parameter_at(app, grid, pos) else {
            return;
        };
        Some(name)
    } else {
        None
    };
    if app.inspector_dirty() {
        if (app.shaders.page == ShaderPage::Effect && !keys)
            || (keys && parameter.as_deref() == app.shaders.animation_track())
        {
            let target = hit(app, grid, pos, None);
            let current = if keys {
                app.shaders.animation.as_ref().map(|a| a.index)
            } else {
                app.shaders.selected
            };
            if crate::grid_input::keeps_selection(target, current, additive) {
                return;
            }
        }
        app.guard_inspector(move |app| inspect_tap(app, grid, pos, keys, additive));
        return;
    }
    focus(app, parameter, additive);
    let target = hit(app, grid, pos, None);
    if additive {
        toggle(app, target);
    } else {
        select(app, target);
    }
}

fn begin(app: &mut Workbench, grid: Grid, pos: Pos2, additive: bool) -> Option<Gesture> {
    app.refresh_shaders();
    if app.shaders.error.is_some() {
        return None;
    }
    if app.timeline.tool == Tool::Erase {
        return Some(Gesture::Shader(Box::new(ShaderGesture::Erase {
            ids: selection::box_hits(
                app,
                grid,
                app.shaders.animation_track().is_some(),
                Rect::from_center_size(pos, vec2(1., 16.)),
            ),
            keys: app.shaders.animation_track().is_some(),
            grid,
            last: pos,
        })));
    }
    let selected = selected_hit(app).map(|hit| match hit {
        crate::picking::Hit::Shader(i) | crate::picking::Hit::Keyframe { index: i, .. } => i,
        _ => unreachable!(),
    });
    let preferred = if app.timeline.tool == Tool::Select {
        selected
    } else {
        None
    };
    let found = hit(app, grid, pos, preferred);
    let item = found.map(|i| Item::new(app.shaders.animation_track(), i));
    let in_group = item
        .as_ref()
        .is_some_and(|id| app.shaders.selection.contains(id));
    if app.timeline.tool == Tool::BoxSelect && !in_group {
        return Some(Gesture::Shader(Box::new(ShaderGesture::Box {
            grid,
            keys: app.shaders.animation_track().is_some(),
            origin: pos,
            current: pos,
            additive,
        })));
    }
    let selected = if app.shaders.animation_track().is_some() {
        app.shaders.animation.as_ref().map(|a| a.index)
    } else {
        app.shaders.selected
    };
    if app.timeline.tool != Tool::Event
        && (additive || (!in_group && (found.is_none() || found != selected)))
    {
        return Some(Gesture::Tap {
            origin: pos,
            grid,
            intent: Intent::SelectShader(found, additive),
            moved: false,
        });
    }
    let creating = app.timeline.tool == Tool::Event;
    let keyframe = app
        .shaders
        .animation_track()
        .map(str::to_owned)
        .map(|name| {
            (
                name,
                if creating {
                    rows(app).len()
                } else {
                    found.unwrap()
                },
            )
        });
    let effect = if keyframe.is_some() {
        app.shaders.selected?
    } else if creating {
        app.shaders.effects.len()
    } else {
        found?
    };
    let start = at(app, grid, pos.y);
    let tick = Beat::new(0, 1, grid.division).unwrap();
    let end = start.checked_add(tick).unwrap_or(start);
    let raw = if creating {
        if let Some((name, _)) = &keyframe {
            app.new_shader_keyframe(name, start, end)?
        } else {
            app.new_shader_effect(start, end, layout::at(app, grid, false, pos))
        }
    } else if let Some((name, index)) = &keyframe {
        rows_for(app, Some(name)).get(*index)?.clone()
    } else {
        app.shaders.source["effects"][effect].clone()
    };
    let keys = interval_fields(keyframe.is_some());
    let a = Beat::deserialize(&raw[keys[0]]).ok()?;
    let b = Beat::deserialize(&raw[keys[1]]).ok()?;
    let da = (pos.y - grid.y(a.as_f64())).abs();
    let db = (pos.y - grid.y(b.as_f64())).abs();
    let group = if !creating && in_group {
        selection::items(app, keyframe.is_some())
            .filter(|(id, _)| app.shaders.selection.contains(id))
            .map(|(id, raw)| (id, raw.clone()))
            .collect::<Vec<_>>()
    } else {
        vec![]
    };
    let earliest = group
        .iter()
        .filter_map(|(_, raw)| Beat::deserialize(&raw[keys[0]]).ok())
        .min()
        .unwrap_or(a);
    let lane = layout::lane(&raw, effect);
    Some(Gesture::Shader(Box::new(ShaderGesture::Edit(Box::new(
        Edit {
            effect,
            keyframe,
            creating,
            original: raw.clone(),
            current: raw,
            origin: pos,
            grid,
            moved: false,
            lane,
            group,
            interval: IntervalDrag {
                original: [a, b],
                current: [a, b],
                origin: at(app, grid, pos.y),
                earliest,
                handle: if creating {
                    Some(false)
                } else {
                    (app.shaders.selection.len() < 2
                        && da.min(db) <= 14.
                        && da.min(db) < (grid.y(a.as_f64()) - grid.y(b.as_f64())).abs() * 0.35)
                        .then_some(da <= db)
                },
            },
        },
    )))))
}

fn select_group(app: &mut Workbench, ids: BTreeSet<Item>) {
    if let Some(first) = ids.first() {
        app.focus_shader_grid(first.parameter.clone());
        select(app, Some(first.index));
    } else {
        select(app, None);
    }
    app.shaders.selection = ids;
}

pub(in crate::shader_ui) fn select_all(app: &mut Workbench) {
    let keys = app.shaders.animation_track().is_some();
    let ids = selection::items(app, keys).map(|(item, _)| item).collect();
    select_group(app, ids);
}

pub(crate) fn toggle(app: &mut Workbench, id: Option<usize>) {
    let Some(index) = id else { return };
    let item = Item::new(app.shaders.animation_track(), index);
    let mut ids = std::mem::take(&mut app.shaders.selection);
    if !ids.remove(&item) {
        ids.insert(item);
    }
    select_group(app, ids);
}

pub(crate) fn select(app: &mut Workbench, id: Option<usize>) {
    if app.guard_inspector(move |app| select(app, id)) {
        return;
    }
    app.transport.playing = false;
    app.shaders.selection.clear();
    if let Some(name) = app.shaders.animation_track().map(str::to_owned) {
        app.reset_shader_form();
        app.shaders.animation = id.and_then(|i| {
            app.shaders
                .draft
                .as_ref()
                .and_then(|d| animation_draft(&d.raw, &name, i))
        });
    } else if let Some(index) = id {
        if app.shaders.selected == Some(index) {
            app.reset_shader_form();
        } else {
            app.select_shader(index);
        }
    } else {
        app.shaders.selected = None;
        app.shaders.draft = None;
        app.shaders.parameters.clear();
        app.shaders.animation = None;
        app.shaders.track = None;
    }
    app.reveal_grid_selection(id.is_some());
}

pub(crate) fn update(app: &mut Workbench, gesture: &mut ShaderGesture, pos: Pos2) {
    match gesture {
        ShaderGesture::Navigate {
            grid,
            origin,
            offset,
            horizontal,
        } => {
            let delta = pos - *origin;
            if horizontal.is_none() {
                if delta.y.abs() > 8. && delta.y.abs() >= delta.x.abs() * 0.6 {
                    *horizontal = Some(false);
                } else if delta.x.abs() > 18. && delta.x.abs() > delta.y.abs() * 2. {
                    *horizontal = Some(true);
                }
            }
            if *horizontal == Some(true) {
                app.shaders.offsets[1] = *offset;
                layout::pan(app, *grid, true, -f64::from(delta.x));
            } else if *horizontal == Some(false) {
                app.set_grid_beat(
                    (grid.beat + f64::from(delta.y * grid.scroll_speed / grid.zoom)).max(0.),
                );
            }
        }
        ShaderGesture::Box { current, .. } => *current = pos,
        ShaderGesture::Edit(d) => {
            d.moved |= pos.distance(d.origin) > 8.;
            if d.creating || d.moved {
                d.interval.update(at(app, d.grid, pos.y), d.grid.division);
                let keys = interval_fields(d.keyframe.is_some());
                d.current[keys[0]] = json!(d.interval.current[0]);
                d.current[keys[1]] = json!(d.interval.current[1]);
                if d.keyframe.is_none() && d.interval.handle.is_none() {
                    let lane = layout::shifted(d.grid, d.lane, pos.x - d.origin.x);
                    if (lane - layout::lane(&d.current, d.effect)).abs() > f64::EPSILON {
                        if lane == d.lane {
                            layout::restore_position(&mut d.current, &d.original);
                        } else {
                            layout::place(&mut d.current, lane);
                        }
                    }
                }
            }
        }
        ShaderGesture::Erase {
            ids,
            keys,
            grid,
            last,
        } => {
            let steps = ((pos.distance(*last) / 8.).ceil() as usize).clamp(1, 256);
            for i in 1..=steps {
                let point = *last + (pos - *last) * (i as f32 / steps as f32);
                ids.extend(selection::box_hits(
                    app,
                    *grid,
                    *keys,
                    Rect::from_center_size(point, vec2(1., 16.)),
                ));
            }
            *last = pos;
        }
    }
}

pub(crate) fn finish(app: &mut Workbench, gesture: ShaderGesture) {
    match gesture {
        ShaderGesture::Navigate {
            horizontal: None, ..
        } => select(app, None),
        ShaderGesture::Navigate { .. } => {}
        ShaderGesture::Box {
            grid,
            keys,
            origin,
            current,
            additive,
        } => {
            let mut ids = selection::box_hits(app, grid, keys, Rect::from_two_pos(origin, current));
            if additive {
                ids.extend(app.shaders.selection.iter().cloned());
            }
            select_group(app, ids);
        }
        ShaderGesture::Edit(d) => {
            if !d.creating && (!d.moved || d.current == d.original) {
                app.reveal_grid_selection(true);
                return;
            }
            if d.group.len() > 1 {
                let mut values = d
                    .group
                    .iter()
                    .map(|(id, raw)| (id.clone(), selection::shifted(&d, id, raw)))
                    .collect::<Vec<_>>();
                if d.keyframe.is_none() {
                    let shifted = d.interval.current[0]
                        .checked_sub(d.interval.original[0])
                        .and_then(|delta| {
                            values.iter_mut().try_for_each(|(_, effect)| {
                                phistudio_core::shaders::shift_shader_keyframes(effect, delta)
                            })
                        });
                    if let Err(error) = shifted {
                        app.error = Some(error.to_string());
                        return;
                    }
                }
                let ids = values.iter().map(|(id, _)| id.clone()).collect();
                if selection::commit_group(app, values) {
                    app.refresh_shaders();
                    app.shaders.selection = ids;
                }
                return;
            }
            if let Some((name, index)) = d.keyframe {
                app.commit_shader_keyframe(
                    d.effect,
                    &name,
                    (!d.creating).then_some(index),
                    d.current,
                );
            } else {
                let mut current = d.current;
                if !d.creating && d.interval.handle.is_none() {
                    let shifted = d.interval.current[0]
                        .checked_sub(d.interval.original[0])
                        .and_then(|delta| {
                            phistudio_core::shaders::shift_shader_keyframes(&mut current, delta)
                        });
                    if let Err(error) = shifted {
                        app.error = Some(error.to_string());
                        return;
                    }
                }
                let action = if d.creating {
                    ShaderAction::Insert {
                        index: d.effect,
                        effect: current,
                    }
                } else {
                    ShaderAction::Update {
                        index: d.effect,
                        effect: current,
                    }
                };
                if app.shader_command(action) {
                    app.shaders.selected = Some(d.effect);
                    app.refresh_shaders();
                }
            }
            app.windows.sidebar = true;
            app.windows.scroll_to_properties = true;
        }
        ShaderGesture::Erase { ids, .. } => {
            if !ids.is_empty() {
                selection::delete_group(app, ids);
            }
        }
    }
}
