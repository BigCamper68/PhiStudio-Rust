use super::*;
use crate::selection_controls::{key, positions};
use phistudio_core::{EventId, EventType, tools::Selection};

#[test]
fn handle_scaling_switches_anchor_and_cancels_without_history() {
    let mut app = group_app();
    app.timeline.tool = Tool::Select;
    app.set_selection(Selection {
        notes: (0..3).map(|index| NoteId { line: 0, index }).collect(),
        events: vec![],
    });
    let grid = test_grid(&app);
    let at = positions(&app, grid, false).unwrap()[1];
    let to = at + egui::vec2(150., 0.);
    let revision = app.editor.revision();
    for cancel in [true, false] {
        group_input(
            &mut app,
            grid,
            vec![pointer(at, true), egui::Event::PointerMoved(to)],
            false,
        );
        assert!(key(&mut app, egui::Key::Num1));
        assert_eq!(app.editor.revision(), revision);
        group_input(&mut app, grid, vec![pointer(to, false)], cancel);
        if cancel {
            assert_eq!(app.editor.revision(), revision);
        }
    }
    assert_eq!(app.editor.revision(), revision + 1);
    assert_eq!(app.editor.document().note(0, 0).unwrap().x, -270.);
    assert_eq!(app.editor.document().note(0, 1).unwrap().x, 337.5);
    app.options.selection_handles = false;
    assert!(positions(&app, grid, false).is_none());
}

#[test]
fn event_handle_direction_locks_and_each_drag_is_one_edit() {
    let mut root = ChartDocument::empty("Handles", 120.)
        .unwrap()
        .as_json()
        .clone();
    root["judgeLineList"][0]["eventLayers"][0]["rotateEvents"] = serde_json::json!([
        {"startTime":[1,0,1],"endTime":[2,0,1],"start":10.,"end":20.,"easingType":1},
        {"startTime":[3,0,1],"endTime":[4,0,1],"start":30.,"end":40.,"easingType":1}
    ]);
    let mut app = Workbench::new(ChartDocument::from_value(root).unwrap(), None);
    app.timeline.tool = Tool::BoxSelect;
    let group = Selection {
        notes: vec![],
        events: (0..2)
            .map(|index| EventId {
                line: 0,
                layer: 0,
                kind: EventType::Rotate,
                index,
            })
            .collect(),
    };
    let grid = test_grid(&app);
    let original = app.editor.document().as_json().clone();
    for (index, dx, beats) in [(0, 0., 0.5), (1, 0., 0.5), (2, 0., 0.5), (1, -300., 0.)] {
        app.set_selection(group.clone());
        let revision = app.editor.revision();
        let at = positions(&app, grid, true).unwrap()[index];
        let to = at + egui::vec2(dx, -grid.zoom * beats);
        group_input(
            &mut app,
            grid,
            vec![pointer(at, true), egui::Event::PointerMoved(to)],
            false,
        );
        assert_eq!(app.editor.document().as_json(), &original);
        group_input(&mut app, grid, vec![pointer(to, false)], false);
        assert_eq!(app.editor.revision(), revision + 1, "{:?}", app.error);
        for id in &group.events {
            let event = app.editor.document().event(*id).unwrap();
            let start = 1. + 2. * id.index as f64;
            assert_eq!(
                event.start_time.as_f64(),
                start + if index == 1 { 0. } else { 0.5 }
            );
            assert_eq!(
                event.end_time.as_f64(),
                start + if index == 2 { 1. } else { 1. + beats as f64 }
            );
            assert_eq!(event.start, if dx < 0. { -10. } else { 10. } * start);
        }
        assert!(app.editor.undo());
        assert_eq!(app.editor.document().as_json(), &original);
    }
}

#[test]
fn mixed_selection_draws_six_controls_and_moves_only_notes() {
    let mut app = group_app();
    app.options.handles.general.smart = false;
    app.timeline.tool = Tool::Select;
    let event = EventId {
        line: 0,
        layer: 0,
        kind: EventType::MoveX,
        index: 0,
    };
    let selected = Selection {
        notes: vec![NoteId { line: 0, index: 0 }, NoteId { line: 0, index: 1 }],
        events: vec![event],
    };
    app.set_selection(selected);
    let grid = test_grid(&app);
    let ctx = egui::Context::default();
    let _ = crate::gui::run_headless(ctx.clone(), egui::RawInput::default(), |ctx| {
        crate::selection_controls::paint(&mut app, &ctx.debug_painter(), grid);
    });
    let recorded = &app.plugins.composition.frame.nodes;
    assert_eq!(recorded.len(), 6);
    for node in recorded {
        let [x, y, w, h] = node.rect;
        let pane = if node.parent.ends_with("notes") {
            grid.rect
        } else {
            grid.event_rect
        };
        assert!(pane.contains(egui::pos2(x, y)) && pane.contains(egui::pos2(x + w, y + h)));
    }
    let before = app.editor.document().event(event).unwrap();
    let at = positions(&app, grid, false).unwrap()[0];
    let to = at - egui::vec2(0., grid.zoom);
    group_input(
        &mut app,
        grid,
        vec![pointer(at, true), pointer(to, false)],
        false,
    );
    let mut moved = app
        .selection()
        .notes
        .iter()
        .map(|id| {
            let n = app.editor.document().note(id.line, id.index).unwrap();
            (n.start_time, n.x)
        })
        .collect::<Vec<_>>();
    moved.sort_by_key(|row| row.0);
    assert_eq!(
        moved,
        vec![
            (Beat::new(2, 0, 1).unwrap(), -270.),
            (Beat::new(3, 0, 1).unwrap(), 135.)
        ]
    );
    assert_eq!(app.editor.document().event(event).unwrap(), before);
    assert_eq!(app.selection().events, vec![event]);
    assert_eq!(app.selection().notes.len(), 2);
}

#[test]
fn line_handle_obeys_threshold_and_escape() {
    let mut app = group_app();
    app.execute(Command::AddLine {
        name: "Second".into(),
    });
    app.line = 0;
    app.set_selection(Selection {
        notes: vec![NoteId { line: 0, index: 0 }, NoteId { line: 0, index: 1 }],
        events: vec![],
    });
    let grid = test_grid(&app);
    let at = positions(&app, grid, false).unwrap()[2];
    let before = app.editor.document().as_json().clone();
    let revision = app.editor.revision();
    for (dx, cancel) in [(49., false), (50., true), (50., false)] {
        let to = at + egui::vec2(dx, 0.);
        group_input(
            &mut app,
            grid,
            vec![pointer(at, true), egui::Event::PointerMoved(to)],
            false,
        );
        if cancel {
            assert!(key(&mut app, egui::Key::Escape));
        }
        group_input(&mut app, grid, vec![pointer(to, false)], false);
        if cancel || dx < 50. {
            assert_eq!(app.editor.document().as_json(), &before);
        }
    }
    assert_eq!(app.editor.revision(), revision + 1);
    assert_eq!(app.editor.document().notes(1).len(), 2);
    assert_eq!(app.line, 1);
    assert!(app.editor.undo());
    assert_eq!(app.editor.document().as_json(), &before);
}

#[test]
fn axis_drag_is_ephemeral_and_scales_only_its_column() {
    let mut app = group_app();
    let rotate = EventId {
        line: 0,
        layer: 0,
        kind: EventType::Rotate,
        index: 0,
    };
    let other = EventId {
        kind: EventType::MoveX,
        ..rotate
    };
    app.set_selection(Selection {
        events: vec![rotate, other],
        notes: vec![],
    });
    app.options.xy_link = false;
    let grid = test_grid(&app);
    let revision = app.editor.revision();
    let at = positions(&app, grid, true).unwrap()[1];
    group_input(
        &mut app,
        grid,
        vec![pointer(at, true), pointer(at, false)],
        false,
    );
    let axis = grid.event_rect.center();
    let pivot = axis + egui::vec2(grid.event_rect.width() / 20., 0.);
    group_input(
        &mut app,
        grid,
        vec![pointer(axis, true), pointer(pivot, false)],
        false,
    );
    assert_eq!(app.editor.revision(), revision);
    let to = at - egui::vec2(150., 0.);
    group_input(
        &mut app,
        grid,
        vec![pointer(at, true), pointer(to, false)],
        false,
    );
    assert_eq!(app.editor.document().event(rotate).unwrap().start, 90.);
    assert_eq!(app.editor.document().event(other).unwrap().start, 0.);
    assert_eq!(app.editor.revision(), revision + 1);
}

fn handle_tick(app: &mut Workbench, time: f64, at: egui::Pos2) {
    let _ = crate::gui::run_headless(
        egui::Context::default(),
        egui::RawInput {
            time: Some(time),
            events: vec![egui::Event::PointerMoved(at)],
            ..Default::default()
        },
        |ctx| crate::selection_controls::tick(app, ctx),
    );
}

#[test]
fn holding_between_handles_moves_only_the_overlay_and_cancel_discards_it() {
    let mut app = group_app();
    app.options.handles.general.reposition = true;
    app.set_selection(Selection {
        notes: vec![NoteId { line: 0, index: 0 }, NoteId { line: 0, index: 1 }],
        events: vec![],
    });
    let grid = test_grid(&app);
    let initial = positions(&app, grid, false).unwrap();
    let at = initial[0].lerp(initial[1], 0.5);
    let to = at - egui::vec2(60., 35.);
    let revision = app.editor.revision();
    for cancel in [true, false] {
        group_input(&mut app, grid, vec![pointer(at, true)], false);
        handle_tick(&mut app, if cancel { 1. } else { 2. }, at);
        group_input(&mut app, grid, vec![egui::Event::PointerMoved(to)], false);
        assert!(positions(&app, grid, false).unwrap()[0].distance(initial[0] + (to - at)) < 0.01);
        group_input(&mut app, grid, vec![pointer(to, false)], cancel);
        if cancel {
            assert_eq!(initial, positions(&app, grid, false).unwrap());
        }
    }
    assert_eq!(app.options.handles.style.position, [2, 0]);
    assert_eq!(app.editor.revision(), revision);
    let settings = serde_json::to_string(&app.options).unwrap();
    let saved: phistudio_core::EditorOptions = serde_json::from_str(&settings).unwrap();
    assert_eq!(saved.handles, app.options.handles);
}

#[test]
fn edge_hover_advances_without_another_pointer_move_and_undo_restores_source() {
    let mut app = group_app();
    for _ in 0..4 {
        app.execute(Command::AddLine {
            name: "Next".into(),
        });
    }
    app.line = 0;
    app.set_selection(Selection {
        notes: vec![NoteId { line: 0, index: 0 }],
        events: vec![],
    });
    app.options.handles.input.edge = true;
    app.options.handles.input.line_step = 180.;
    let grid = test_grid(&app);
    let at = positions(&app, grid, false).unwrap()[2];
    let to = egui::pos2(grid.rect.right() - 1., at.y);
    let before = app.editor.document().as_json().clone();
    group_input(
        &mut app,
        grid,
        vec![pointer(at, true), egui::Event::PointerMoved(to)],
        false,
    );
    handle_tick(&mut app, 1., to);
    let initial = crate::selection_controls::preview_line(&app).map_or(0, |p| p.1);
    handle_tick(&mut app, 1.6, to);
    assert_eq!(
        crate::selection_controls::preview_line(&app),
        Some((false, initial + 1))
    );
    assert_eq!(app.editor.document().as_json(), &before);
    group_input(&mut app, grid, vec![pointer(to, false)], false);
    assert_eq!(app.line, initial + 1);
    assert!(app.editor.undo());
    assert_eq!(app.editor.document().as_json(), &before);
}

#[test]
fn event_transfer_previews_line_and_cancels_without_undo_entry() {
    let mut app = group_app();
    app.execute(Command::AddLine {
        name: "Next".into(),
    });
    app.line = 0;
    let event = EventId {
        line: 0,
        layer: 0,
        kind: EventType::MoveX,
        index: 0,
    };
    app.set_selection(Selection {
        notes: vec![],
        events: vec![event],
    });
    let grid = test_grid(&app);
    let at = positions(&app, grid, true).unwrap()[0];
    let to = at + egui::vec2(80., -grid.zoom);
    let revision = app.editor.revision();
    group_input(
        &mut app,
        grid,
        vec![pointer(at, true), egui::Event::PointerMoved(to)],
        false,
    );
    assert_eq!(
        crate::selection_controls::preview_line(&app),
        Some((true, 1))
    );
    assert_eq!(app.editor.revision(), revision);
    assert!(key(&mut app, egui::Key::Escape));
    assert_eq!(crate::selection_controls::preview_line(&app), None);
    assert_eq!(app.line, 0);
    assert_eq!(app.editor.revision(), revision);
}

#[test]
fn disabling_reposition_keeps_long_press_on_the_original_action() {
    let mut app = group_app();
    app.options.handles.general.reposition = false;
    app.timeline.tool = Tool::Select;
    app.set_selection(Selection {
        notes: vec![NoteId { line: 0, index: 0 }, NoteId { line: 0, index: 1 }],
        events: vec![],
    });
    let grid = test_grid(&app);
    let at = positions(&app, grid, false).unwrap()[0];
    group_input(&mut app, grid, vec![pointer(at, true)], false);
    handle_tick(&mut app, 1., at);
    assert!(matches!(
        app.timeline.drag,
        Some(crate::grid_input::Gesture::SelectionMove { handle: true, .. })
    ));
    let to = at - egui::vec2(60., 35.);
    group_input(&mut app, grid, vec![pointer(to, false)], false);
    assert_eq!(app.options.handles.style.position, [0; 2]);
}

#[test]
fn return_animation_starts_at_touch_release_even_without_hover() {
    let mut app = group_app();
    app.timeline.tool = Tool::Select;
    app.options.handles.style.appear = false;
    app.set_selection(Selection {
        notes: vec![NoteId { line: 0, index: 0 }, NoteId { line: 0, index: 1 }],
        events: vec![],
    });
    let grid = test_grid(&app);
    let at = positions(&app, grid, false).unwrap()[0];
    let release = at - egui::vec2(80., 30.);
    group_input(
        &mut app,
        grid,
        vec![
            pointer(at, true),
            pointer(release, false),
            egui::Event::PointerGone,
        ],
        false,
    );
    let home = positions(&app, grid, false).unwrap()[0];
    assert!(release.distance(home) > 1.);
    let ctx = egui::Context::default();
    let mut sample = |time| {
        let out = crate::gui::run_headless(
            ctx.clone(),
            egui::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ctx| {
                crate::selection_controls::tick(&mut app, ctx);
                crate::selection_controls::paint(
                    &mut app,
                    &ctx.layer_painter(egui::LayerId::background()),
                    grid,
                );
            },
        );
        out.shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Circle(c) if c.fill == egui::Color32::from_rgb(255, 0, 136) => {
                    Some(c.center)
                }
                _ => None,
            })
            .unwrap()
    };
    assert!(sample(2.).distance(release) < 0.01);
    let middle = sample(2.09);
    assert!(middle.distance(home) < release.distance(home) && middle.distance(home) > 0.);
    assert!(sample(2.2).distance(home) < 0.01);
}
