use super::*;
use egui::{Event, PointerButton, Pos2, TouchPhase};
use phistudio_core::{ChartDocument, Command, EventType};

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}
fn touch(id: u64, phase: TouchPhase, pos: Pos2) -> Event {
    Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(id),
        phase,
        pos,
        force: None,
    }
}
fn canvas(ctx: &egui::Context, state: &mut State, events: Vec<Event>) -> graph::View {
    let mut rect = egui::Rect::NOTHING;
    let _ = crate::gui::run_headless(
        ctx.clone(),
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(600., 480.),
            )),
            events,
            ..Default::default()
        },
        |ctx| {
            ctx.root_ui(|root| {
                egui::CentralPanel::default_margins()
                    .show(root, |ui| graph::canvas(ui, state, 400.))
            });
            rect = ctx
                .data_mut(|d| d.get_temp(egui::Id::unique("custom-easing-plot")))
                .unwrap();
        },
    );
    graph::View {
        rect,
        bounds: state.view,
    }
}
fn editor() -> (Workbench, DraftKey) {
    let doc = ChartDocument::empty("Curve UI", 120.).unwrap();
    let app = Workbench::new(doc, None);
    let id = EventId {
        line: 0,
        layer: 0,
        kind: EventType::MoveX,
        index: 0,
    };
    let event = app.editor.document().event(id).unwrap();
    let key = DraftKey {
        session: app.session,
        revision: app.editor.revision(),
        id,
        times: [event.start_time.to_string(), event.end_time.to_string()],
        event,
    };
    (app, key)
}

#[test]
fn localized_curve_controls_reflow_when_the_window_or_viewport_shrinks() {
    let (mut app, key) = editor();
    app.open_custom_easing(key);
    app.custom_easing.details = true;
    let _locale = crate::i18n::Scope::enter(phistudio_core::Language::Russian);
    let ctx = egui::Context::default();
    ctx.set_global_style(crate::theme::style());
    ctx.set_fonts(crate::fonts::definitions());
    let mut draw = |size, events| {
        crate::gui::run_headless(
            ctx.clone(),
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |ctx| {
                crate::scroll::begin_frame(ctx);
                app.custom_easing_window(ctx);
            },
        )
    };
    let rect =
        || crate::window::visible_rect(&ctx, egui::Id::unique("Custom easing editor")).unwrap();
    let wide = egui::vec2(920., 700.);
    for _ in 0..4 {
        draw(wide, vec![]);
    }
    let before = rect();
    let origin = before.right_bottom() - egui::vec2(2., 2.);
    let target = Pos2::new(before.left() + 284., origin.y);
    draw(wide, vec![Event::PointerMoved(origin)]);
    draw(wide, vec![button(origin, true)]);
    draw(wide, vec![Event::PointerMoved(target)]);
    draw(wide, vec![button(target, false)]);
    assert!(rect().width() < before.width() * 0.6, "{:?}", rect());

    for size in [wide, egui::vec2(420., 250.), egui::vec2(240., 190.)] {
        for _ in 0..3 {
            draw(size, vec![]);
        }
        let mut out = draw(size, vec![]);
        let window = rect();
        let viewport = egui::Rect::from_min_size(Pos2::ZERO, size);
        assert!(
            viewport.expand(1.).contains_rect(window),
            "{window:?} > {size:?}"
        );
        for label in ["Delete point", "Multiple selection"] {
            let caption = crate::i18n::tr(label);
            let rows = loop {
                if let Some(rows) = out.shapes.iter().find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text)
                        if text.galley.job.text == caption
                            && shape
                                .clip_rect
                                .contains(text.pos + text.galley.size() * 0.5) =>
                    {
                        Some(text.galley.rows.len())
                    }
                    _ => None,
                }) {
                    break rows;
                }
                // Only the inspector scrolls. A swipe over the toolbar must not move it.
                let anchor = ctx
                    .data_mut(|d| {
                        d.get_temp::<egui::Rect>(egui::Id::unique("custom-easing-point-viewport"))
                    })
                    .unwrap()
                    .center();
                let moved = crate::scroll::at(&ctx, anchor)
                    .is_some_and(|zone| crate::scroll::move_by(&ctx, zone, -24.));
                assert!(moved, "Cannot reach {caption} at {size:?}");
                out = draw(size, vec![]);
            };
            assert!(rows <= 2, "{caption} fragmented at {size:?}");
        }
    }
}

fn batch_editor() -> (Workbench, phistudio_core::tools::Selection) {
    let doc = ChartDocument::empty("Batch curve UI", 120.).unwrap();
    let mut raw = doc.as_json().clone();
    let layer = &mut raw["judgeLineList"][0]["eventLayers"][0];
    layer["moveXEvents"] = serde_json::json!([
        {"startTime":[0,0,1],"endTime":[1,0,1],"start":10.,"end":50.,"unknown":{"tag":"first"}},
        {"startTime":[1,0,1],"endTime":[3,0,1],"start":90.,"end":60.,"unknown":{"tag":"second"}}
    ]);
    layer["moveYEvents"] = layer["moveXEvents"].clone();
    let mut app = Workbench::new(ChartDocument::from_value(raw).unwrap(), None);
    app.options.xy_link = true;
    let selected = phistudio_core::tools::Selection {
        notes: Vec::new(),
        events: (0..2)
            .map(|index| EventId {
                line: 0,
                layer: 0,
                kind: EventType::MoveX,
                index,
            })
            .collect(),
    };
    app.set_selection(selected.clone());
    (app, selected)
}

fn finish_batch(app: &mut Workbench) {
    app.custom_easing.prepare();
    let ctx = egui::Context::default();
    for _ in 0..500 {
        let _ = crate::gui::run_headless(ctx.clone(), egui::RawInput::default(), |ctx| {
            app.custom_easing_window(ctx)
        });
        if !app.custom_easing.open {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!(
        "Batch curve was not delivered: {:?}",
        app.custom_easing.error
    );
}

#[test]
fn batch_uses_the_same_curve_with_independent_endpoints_and_one_chart_undo() {
    let (mut app, selection) = batch_editor();
    let before = app.editor.document().as_json().clone();
    app.open_batch_custom_easing();
    assert!(app.custom_easing.open, "{:?}", app.error);
    app.custom_easing.insert(0.5);
    app.custom_easing
        .edit(app.custom_easing.draft.curve.move_nodes(&[1], 0., 0.3));
    let curve = app.custom_easing.draft.curve.clone();
    assert_eq!(app.editor.document().as_json(), &before);
    finish_batch(&mut app);
    assert!(app.error.is_none(), "{:?}", app.error);
    assert_eq!(app.selection(), selection);
    let doc = app.editor.document();
    let events = doc.event_values(0, 0, EventType::MoveX).unwrap();
    for (i, event) in events.iter().enumerate() {
        let original = &before["judgeLineList"][0]["eventLayers"][0]["moveXEvents"][i];
        for key in ["startTime", "endTime", "start", "end", "unknown"] {
            assert_eq!(event[key], original[key]);
        }
        let edited = LineEvent::read(EventType::MoveX, event)
            .unwrap()
            .custom_easing
            .unwrap();
        assert_eq!(edited.curve, curve);
        assert_eq!(edited.domain, [0., 1.]);
    }
    assert_eq!(
        doc.as_json()["judgeLineList"][0]["eventLayers"][0]["moveYEvents"],
        before["judgeLineList"][0]["eventLayers"][0]["moveYEvents"]
    );
    doc.validate_xy_layer(0, 0).unwrap();
    let after = doc.as_json().clone();
    assert!(app.editor.undo());
    assert_eq!(app.editor.document().as_json(), &before);
    assert!(!app.editor.undo());
    assert!(app.editor.redo());
    assert_eq!(app.editor.document().as_json(), &after);
}

#[test]
fn batch_cancellation_and_changed_selection_do_not_publish() {
    let (mut app, selected) = batch_editor();
    let before = app.editor.document().as_json().clone();
    app.open_batch_custom_easing();
    app.custom_easing.prepare();
    app.custom_easing_back();
    assert!(!app.custom_easing.open);
    assert!(app.custom_easing.poll().is_none());
    assert!(!app.editor.is_dirty());
    app.open_batch_custom_easing();
    app.select_event(Some(selected.events[1]));
    finish_batch(&mut app);
    assert!(app.error.is_some());
    assert_eq!(app.editor.document().as_json(), &before);
    assert!(!app.editor.is_dirty());
}

#[test]
fn ordered_tap_drag_and_local_history_do_not_mutate_the_chart() {
    let (mut app, key) = editor();
    let original = app.editor.document().as_json().clone();
    app.open_custom_easing(key);
    let ctx = egui::Context::default();
    let mut view = canvas(&ctx, &mut app.custom_easing, vec![]);
    app.custom_easing.tool = Tool::Add;
    let add = view.point([0.4, 0.9]);
    canvas(
        &ctx,
        &mut app.custom_easing,
        vec![button(add, true), button(add, false)],
    );
    assert_eq!(app.custom_easing.draft.curve.nodes.len(), 3);
    let added = app.custom_easing.draft.curve.clone();
    assert!(
        (added.nodes[1].y - 0.4).abs() < 1e-5,
        "Insertion preserves the original shape"
    );
    assert_eq!(app.custom_easing.undo.len(), 1);
    app.custom_easing.tool = Tool::Edit;
    view.bounds = app.custom_easing.view;
    let down = view.point(added.nodes[1].point());
    let up = view.point([0.6, 0.8]);
    canvas(&ctx, &mut app.custom_easing, vec![button(down, true)]);
    canvas(&ctx, &mut app.custom_easing, vec![Event::PointerMoved(up)]);
    canvas(&ctx, &mut app.custom_easing, vec![button(up, false)]);
    let moved = app.custom_easing.draft.curve.clone();
    assert!((moved.nodes[1].x - 0.6).abs() < 1e-5);
    assert!((moved.nodes[1].y - 0.8).abs() < 1e-5);
    assert_eq!(app.custom_easing.undo.len(), 2);
    app.custom_easing.history(false);
    assert_eq!(app.custom_easing.draft.curve, added);
    app.custom_easing.history(true);
    assert_eq!(app.custom_easing.draft.curve, moved);
    assert_eq!(app.editor.document().as_json(), &original);
    assert!(!app.editor.is_dirty());
}

#[test]
fn pinch_restores_uncommitted_drag_and_retains_ownership_through_pointer_cancel() {
    let ctx = egui::Context::default();
    let mut state = State::default();
    state.insert(0.4);
    state.undo.clear();
    let view = canvas(&ctx, &mut state, vec![]);
    let before = state.draft.curve.clone();
    let a = view.point([0.4, 0.4]);
    let b = view.point([0.8, 0.7]);
    canvas(
        &ctx,
        &mut state,
        vec![touch(1, TouchPhase::Start, a), button(a, true)],
    );
    let moved = a + egui::vec2(20., -20.);
    canvas(
        &ctx,
        &mut state,
        vec![
            touch(1, TouchPhase::Move, moved),
            Event::PointerMoved(moved),
        ],
    );
    assert_ne!(state.draft.curve, before);
    canvas(
        &ctx,
        &mut state,
        vec![touch(2, TouchPhase::Start, b), Event::PointerGone],
    );
    assert_eq!(state.draft.curve, before);
    assert!(state.undo.is_empty());
    let bounds = state.view;
    canvas(
        &ctx,
        &mut state,
        vec![touch(2, TouchPhase::Move, b + egui::vec2(60., -20.))],
    );
    assert_ne!(state.view, bounds);
    canvas(
        &ctx,
        &mut state,
        vec![touch(2, TouchPhase::End, b), Event::PointerGone],
    );
    assert!(state.navigation.owned);
    canvas(
        &ctx,
        &mut state,
        vec![Event::PointerMoved(a), button(a, false)],
    );
    assert_eq!(state.draft.curve, before);
    canvas(&ctx, &mut state, vec![touch(1, TouchPhase::End, a)]);
    assert!(!state.navigation.owned);
    assert!(state.undo.is_empty());
}

#[test]
fn pointer_cancellation_restores_curve_and_keeps_endpoint_positions_locked() {
    let ctx = egui::Context::default();
    let mut state = State::default();
    let view = canvas(&ctx, &mut state, vec![]);
    let p = view.point([0., 0.]);
    canvas(
        &ctx,
        &mut state,
        vec![
            button(p, true),
            Event::PointerMoved(p + egui::vec2(30., -20.)),
            button(p + egui::vec2(30., -20.), false),
        ],
    );
    assert_eq!(state.draft.curve.nodes[0].point(), [0., 0.]);
    assert!(state.undo.is_empty());
    state.insert(0.4);
    let before = state.draft.curve.clone();
    let p = view.point(before.nodes[1].point());
    canvas(
        &ctx,
        &mut state,
        vec![
            button(p, true),
            Event::PointerMoved(p + egui::vec2(20., -30.)),
        ],
    );
    assert_ne!(state.draft.curve, before);
    canvas(&ctx, &mut state, vec![Event::PointerGone]);
    assert_eq!(state.draft.curve, before);
    assert_eq!(state.undo.len(), 1);
}

#[test]
fn worker_returns_one_logical_draft_and_owner_apply_has_exact_history() {
    let (mut app, mut key) = editor();
    key.event.end = 100.;
    let before = app.editor.document().as_json().clone();
    app.open_custom_easing(key.clone());
    app.custom_easing.insert(0.4);
    app.custom_easing
        .edit(app.custom_easing.draft.curve.move_nodes(&[1], 0., 0.8));
    app.custom_easing.prepare();
    for _ in 0..500 {
        app.custom_easing.poll();
        if !app.custom_easing.open {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(
        app.custom_easing.error.is_none(),
        "{:?}",
        app.custom_easing.error
    );
    let event = app.custom_easing.take_completed(&key).unwrap();
    assert_eq!(event.custom_easing.as_ref().unwrap().curve.nodes.len(), 3);
    assert_eq!(event.end, 100.);
    assert_eq!(app.editor.document().as_json(), &before);
    assert!(app.commit_authoring(Command::UpdateEvent { id: key.id, event }));
    let after = app.editor.document().as_json().clone();
    assert_eq!(
        after["judgeLineList"][0]["eventLayers"][0]["moveXEvents"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(app.editor.undo());
    assert_eq!(app.editor.document().as_json(), &before);
    assert!(app.editor.redo());
    assert_eq!(app.editor.document().as_json(), &after);
}

#[test]
fn stale_project_and_draft_results_are_rejected() {
    let (mut app, key) = editor();
    app.open_custom_easing(key.clone());
    app.custom_easing.prepare();
    app.session += 1;
    let ctx = egui::Context::default();
    let _ = crate::gui::run_headless(ctx.clone(), egui::RawInput::default(), |ctx| {
        app.custom_easing_window(ctx)
    });
    assert!(!app.custom_easing.open);
    assert!(app.custom_easing.pending.is_none());
    assert!(app.custom_easing.completed.is_none());
    app.custom_easing.completed = Some((key.clone(), key.event.clone()));
    let mut other = key;
    other.times[1] = "9".into();
    assert!(app.custom_easing.take_completed(&other).is_none());
}

#[test]
fn graph_modal_does_not_repeatedly_cancel_the_platform_pointer() {
    let (mut app, key) = editor();
    let mut input = crate::runtime::ModalInput::default();
    assert!(!input.update(&app));
    app.open_custom_easing(key);
    assert!(app.modal_open());
    assert!(!input.update(&app));
    assert!(!input.update(&app));
    app.close_requested = true;
    assert!(input.update(&app));
    assert!(!input.update(&app));
}

#[test]
fn handles_move_locally_without_moving_locked_endpoints() {
    let ctx = egui::Context::default();
    let mut state = State::default();
    let view = canvas(&ctx, &mut state, vec![]);
    let handle = state.draft.curve.materialized().unwrap().nodes[0]
        .outgoing
        .unwrap();
    let p = view.point(handle);
    let up = p + egui::vec2(0., -70.);
    canvas(
        &ctx,
        &mut state,
        vec![button(p, true), Event::PointerMoved(up), button(up, false)],
    );
    assert_eq!(state.draft.curve.nodes[0].point(), [0., 0.]);
    assert_ne!(state.draft.curve.nodes[0].outgoing, None);
    assert!(state.draft.curve.nodes[0].outgoing.unwrap()[1] > handle[1]);
    assert_eq!(state.undo.len(), 1);
}

#[test]
fn cropped_curve_worker_retains_the_source_domain_and_unsaved_properties() {
    use phistudio_core::custom_easing::{Binding, Mode, Node};
    let (mut app, key) = editor();
    let curve = Curve {
        nodes: vec![
            Node::new(0., 0., Mode::Linear),
            Node::new(0.5, 1.5, Mode::Linear),
            Node::new(1., 1., Mode::Linear),
        ],
        ..Default::default()
    };
    let binding = Binding::new(curve).crop([0., 100.], 0.25, 0.75).unwrap();
    let mut event = key.event.clone();
    event.start = binding.scalar_value([0., 100.], 0.).unwrap();
    event.end = binding.scalar_value([0., 100.], 1.).unwrap();
    event.custom_easing = Some(Box::new(binding.clone()));
    assert!(app.commit_authoring(Command::UpdateEvent {
        id: key.id,
        event: event.clone()
    }));
    let key = DraftKey {
        revision: app.editor.revision(),
        event,
        ..key
    };
    let original = app.editor.document().as_json().clone();
    app.open_custom_easing(key.clone());
    app.custom_easing
        .edit(app.custom_easing.draft.curve.move_nodes(&[1], 0., 0.2));
    app.custom_easing.prepare();
    for _ in 0..500 {
        app.custom_easing.poll();
        if !app.custom_easing.open {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let event = app.custom_easing.take_completed(&key).unwrap();
    let next = event.custom_easing.as_ref().unwrap();
    assert_eq!(next.domain, binding.domain);
    assert_eq!(next.source, binding.source);
    assert_eq!(
        event.start,
        next.scalar_value([event.start, event.end], 0.).unwrap()
    );
    assert_eq!(
        event.end,
        next.scalar_value([event.start, event.end], 1.).unwrap()
    );
    assert_ne!(event.start, key.event.start);
    assert_eq!(app.editor.document().as_json(), &original);
}

#[test]
fn invalid_times_and_cancel_never_publish_a_curve_draft() {
    let (mut app, mut key) = editor();
    key.times[0] = "invalid".into();
    app.open_custom_easing(key.clone());
    assert!(!app.custom_easing.open);
    assert!(app.error.is_some());
    key.times[0] = "0".into();
    app.open_custom_easing(key.clone());
    app.custom_easing.insert(0.4);
    app.custom_easing.prepare();
    app.custom_easing.close();
    app.custom_easing.poll();
    assert!(app.custom_easing.take_completed(&key).is_none());
    assert!(!app.editor.is_dirty());
}

#[test]
fn loading_a_template_resets_cropped_mapping_and_local_history_restores_it() {
    let (mut app, key) = editor();
    let binding = phistudio_core::custom_easing::Binding::new(Curve::default())
        .crop([0., 100.], 0.2, 0.8)
        .unwrap();
    let event = LineEvent {
        start: 20.,
        end: 80.,
        custom_easing: Some(Box::new(binding)),
        ..key.event.clone()
    };
    assert!(app.commit_authoring(Command::UpdateEvent {
        id: key.id,
        event: event.clone()
    }));
    let key = DraftKey {
        revision: app.editor.revision(),
        event,
        ..key
    };
    app.open_custom_easing(key.clone());
    app.custom_easing.load_template(Curve::default());
    assert_eq!(
        app.custom_easing.undo.len(),
        1,
        "Changing only domain policy must have local history"
    );
    assert!(!app.custom_easing.draft.preserve_domain);
    app.custom_easing.history(false);
    assert!(app.custom_easing.draft.preserve_domain);
    app.custom_easing.history(true);
    app.custom_easing.prepare();
    for _ in 0..500 {
        app.custom_easing.poll();
        if !app.custom_easing.open {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let event = app.custom_easing.take_completed(&key).unwrap();
    let binding = event.custom_easing.unwrap();
    assert_eq!(binding.domain, [0., 1.]);
    assert!(binding.source.is_none());
    assert_eq!([event.start, event.end], [20., 80.]);
}

#[test]
fn graph_and_precision_views_fit_compact_screens_in_every_locale() {
    for size in [
        egui::vec2(582., 262.),
        egui::vec2(240., 520.),
        egui::vec2(360., 780.),
        egui::vec2(873., 393.),
    ] {
        for language in phistudio_core::Language::ALL {
            let (mut app, key) = editor();
            app.options.language = language;
            app.open_custom_easing(key);
            app.custom_easing.insert(0.4);
            let ctx = egui::Context::default();
            ctx.set_global_style(crate::theme::style());
            ctx.set_fonts(crate::fonts::definitions());
            let viewport = egui::Rect::from_min_size(Pos2::ZERO, size);
            for details in [false, true] {
                app.custom_easing.details = details;
                for _ in 0..5 {
                    let _ = crate::gui::run_headless(
                        ctx.clone(),
                        egui::RawInput {
                            screen_rect: Some(viewport),
                            ..Default::default()
                        },
                        |ctx| app.ui(ctx, false),
                    );
                }
                let window =
                    crate::window::visible_rect(&ctx, egui::Id::unique("Custom easing editor"))
                        .unwrap();
                let button: egui::Rect = ctx
                    .data_mut(|d| d.get_temp(egui::Id::unique("custom-easing-use")))
                    .unwrap();
                assert!(
                    viewport.expand(2.).contains_rect(window),
                    "{language:?} {size:?} details={details}: window {window:?}"
                );
                assert!(
                    viewport.contains_rect(button),
                    "{language:?} {size:?} details={details}: button {button:?}"
                );
            }
        }
    }
}

#[test]
fn the_inspector_groups_drags_and_preview_and_layout_do_not_change_the_draft() {
    let (mut app, key) = editor();
    app.open_custom_easing(key);
    app.custom_easing.insert(0.5);
    let original = app.editor.document().as_json().clone();
    let curve = app.custom_easing.draft.curve.clone();
    let ctx = egui::Context::default();
    ctx.set_global_style(crate::theme::style());
    ctx.set_fonts(crate::fonts::definitions());
    let draw = |app: &mut Workbench, events| {
        let _ = crate::gui::run_headless(
            ctx.clone(),
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    Pos2::ZERO,
                    egui::vec2(1280., 800.),
                )),
                events,
                ..Default::default()
            },
            |ctx| {
                crate::scroll::begin_frame(ctx);
                app.custom_easing_window(ctx);
            },
        );
    };
    let rect = |id| ctx.data_mut(|d| d.get_temp::<egui::Rect>(id)).unwrap();
    for _ in 0..4 {
        draw(&mut app, vec![]);
    }
    let y = rect(egui::Id::unique(("custom-easing-field", "Position", "Y"))).center();
    draw(&mut app, vec![Event::PointerMoved(y), button(y, true)]);
    for dx in [12., 24., 36.] {
        draw(&mut app, vec![Event::PointerMoved(y + egui::vec2(dx, 0.))]);
    }
    draw(&mut app, vec![button(y + egui::vec2(36., 0.), false)]);
    assert_ne!(app.custom_easing.draft.curve.nodes[1].y, curve.nodes[1].y);
    assert_eq!(app.custom_easing.undo.len(), 2);
    app.custom_easing.history(false);
    assert_eq!(app.custom_easing.draft.curve, curve);

    let width = || rect(egui::Id::unique("custom-easing-plot")).width();
    let original_width = width();
    for id in ["custom-easing-preview", "custom-easing-inspector"] {
        let point = rect(egui::Id::unique(id)).center();
        draw(
            &mut app,
            vec![Event::PointerMoved(point), button(point, true)],
        );
        draw(&mut app, vec![button(point, false)]);
        draw(&mut app, vec![]);
    }
    assert!(width() > original_width);
    assert!((app.custom_easing.preview - 0.5).abs() < 0.02);
    assert_eq!(app.custom_easing.draft.curve, curve);
    assert_eq!(app.custom_easing.redo.len(), 1);
    assert_eq!(app.editor.document().as_json(), &original);
}

#[test]
fn deleting_only_fixed_points_cannot_rewrite_the_curve_or_its_history() {
    let (mut app, key) = editor();
    app.open_custom_easing(key);
    let state = &mut app.custom_easing;
    state.insert(0.4);
    let curve = state.draft.curve.clone();
    state.draft.selected = BTreeSet::from([0, 2]);
    assert!(!state.removable());
    state.delete();
    assert_eq!(state.draft.curve, curve);
    assert_eq!(state.undo.len(), 1);
    state.select_point(1, true);
    assert!(state.removable());
    state.delete();
    assert_eq!(state.draft.curve.nodes.len(), 2);
    state.history(false);
    assert_eq!(state.draft.curve, curve);
}
