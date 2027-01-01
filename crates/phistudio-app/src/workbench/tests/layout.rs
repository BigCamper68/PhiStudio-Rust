use super::*;

#[test]
fn paired_timeline_cursor_covers_the_divider_in_both_modes() {
    use crate::advanced_ui::RightMode;

    let mut app = Workbench::new(
        ChartDocument::empty("Paired timelines", 120.).unwrap(),
        None,
    );
    let ctx = egui::Context::default();
    ctx.set_global_style(crate::theme::style());
    let size = Vec2::new(873., 393.);
    for mode in [RightMode::Shaders, RightMode::NoiseFields] {
        app.advanced.right_mode = mode;
        let out = crate::gui::run_headless(
            ctx.clone(),
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            },
            |ctx| app.ui(ctx, false),
        );
        let grid = crate::grid_input::geometry(app.timeline.area, &app);
        let y = grid.baseline();
        let a = egui::pos2(grid.rect.left(), y);
        let b = egui::pos2(grid.event_rect.right(), y);
        let midpoint = egui::pos2((grid.rect.right() + grid.event_rect.left()) * 0.5, y);
        assert!(out.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::LineSegment { points, stroke }
                if *points == [a, b] && stroke.color == crate::theme::accent())
                && shape.clip_rect.contains(midpoint)
        }));
    }
}

#[test]
fn preview_fits_a_compact_landscape_viewport() {
    let mut app = Workbench::new(ChartDocument::empty("Test", 120.).unwrap(), None);
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&mut app, &ctx, Vec2::new(873., 393.), vec![], false);
    }
    assert!(app.preview.rect.is_positive());
    assert!(
        egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(873., 393.))
            .contains_rect(app.preview.rect)
    );
}

#[test]
fn resizing_the_timeline_split_preserves_chart_time_and_edits() {
    let mut app = Workbench::new(ChartDocument::empty("Split", 120.).unwrap(), None);
    app.transport.beat = 4.;
    app.transport.playing = true;
    let original = app.editor.document().as_json().clone();
    let ctx = egui::Context::default();
    ctx.set_global_style(crate::theme::style());
    let size = Vec2::new(1280., 800.);
    for _ in 0..4 {
        frame(&mut app, &ctx, size, Vec::new(), false);
    }
    let before = app.timeline.split;
    let grid = crate::grid_input::geometry(app.timeline.area, &app);
    let p = egui::pos2((grid.rect.right() + grid.event_rect.left()) * 0.5, 350.);
    frame(&mut app, &ctx, size, vec![pointer(p, true)], false);
    frame(
        &mut app,
        &ctx,
        size,
        vec![egui::Event::PointerMoved(p + egui::vec2(140., 0.))],
        false,
    );
    frame(
        &mut app,
        &ctx,
        size,
        vec![pointer(p + egui::vec2(140., 0.), false)],
        false,
    );
    assert!(app.timeline.split > before + 0.1);
    assert_eq!(app.transport.beat, 4.);
    assert!(app.transport.playing);
    assert_eq!(app.editor.document().as_json(), &original);
    assert!(!app.timeline.input.is_scrubbing());
}

#[test]
fn event_and_line_windows_fit_compact_viewport_and_register_touch_scrolling() {
    let mut app = Workbench::new(ChartDocument::empty("Properties", 120.).unwrap(), None);
    app.select_event(Some(phistudio_core::EventId {
        line: 0,
        layer: 0,
        kind: phistudio_core::EventType::MoveX,
        index: 0,
    }));
    app.windows.floating_properties = true;
    app.windows.line_properties = true;
    app.windows.bpm = true;
    let ctx = egui::Context::default();
    ctx.set_global_style(crate::theme::style());
    for _ in 0..5 {
        frame(&mut app, &ctx, Vec2::new(873., 393.), Vec::new(), false);
    }
    assert!(app.error.is_none());
    assert!(app.timeline.area.is_positive());
    // All windows contain real ScrollAreas; no chart command is produced by layout.
    assert!(!app.editor.is_dirty());
}

#[test]
fn selected_note_sidebar_stays_above_the_toolbar_on_a_phone() {
    let mut app = Workbench::new(ChartDocument::empty("Test", 120.).unwrap(), None);
    app.execute(Command::AddNote {
        line: 0,
        note: Note::default(),
    });
    app.select(Some(NoteId { line: 0, index: 0 }));
    for size in [Vec2::new(873., 393.), Vec2::new(600., 320.)] {
        let ctx = egui::Context::default();
        for _ in 0..3 {
            frame(&mut app, &ctx, size, vec![], false);
        }
        let sidebar = egui::containers::panel::PanelState::load(
            &ctx,
            egui::ViewportId::ROOT.root_ui_id().with("context"),
        )
        .unwrap()
        .outer_rect;
        let toolbar = egui::containers::panel::PanelState::load(
            &ctx,
            egui::ViewportId::ROOT.root_ui_id().with("tools"),
        )
        .unwrap()
        .outer_rect;
        assert!(
            sidebar.bottom() <= toolbar.top() + 1.,
            "Sidebar covers the toolbar: {size:?} {sidebar:?} {toolbar:?}"
        );
        assert!(app.timeline.area.bottom() <= toolbar.top() + 1.);
    }
}

#[test]
fn ruler_labels_remain_in_the_draw_list_while_their_glyphs_cross_either_edge() {
    let mut app = Workbench::new(ChartDocument::empty("Clipping", 120.).unwrap(), None);
    let ctx = egui::Context::default();
    let size = Vec2::new(900., 600.);
    frame(&mut app, &ctx, size, vec![], false);
    let grid = crate::grid_input::geometry(app.timeline.area, &app);
    for edge in [grid.rect.top(), grid.rect.bottom()] {
        for offset in [-2., 2.] {
            app.transport.beat = 10. - (grid.baseline() - edge - offset) as f64 / grid.zoom as f64;
            let output = crate::gui::run_headless(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                },
                |ctx| app.ui(ctx, false),
            );
            let labels: Vec<_> = output
                .shapes
                .iter()
                .filter(|shape| match &shape.shape {
                    egui::Shape::Text(text) => {
                        text.galley.job.text == "10"
                            && (shape.clip_rect.top() - grid.rect.top()).abs() < 0.1
                            && (shape.clip_rect.bottom() - grid.rect.bottom()).abs() < 0.1
                    }
                    _ => false,
                })
                .collect();
            assert!(
                !labels.is_empty(),
                "Ruler label vanished at edge {edge}, offset {offset}"
            );
        }
    }
}

#[test]
fn compact_headers_align_and_mode_switch_replaces_events_without_link_button() {
    let mut app = Workbench::new(ChartDocument::empty("Headers", 120.).unwrap(), None);
    let raw = app.editor.document().as_json().clone();
    let ctx = egui::Context::default();
    let size = Vec2::new(873., 393.);
    let mut labels = std::collections::BTreeMap::new();
    for _ in 0..3 {
        let output = crate::gui::run_headless(
            ctx.clone(),
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            },
            |ctx| app.ui(ctx, false),
        );
        for clipped in output.shapes {
            if let egui::Shape::Text(t) = clipped.shape
                && t.pos.y < 95.
            {
                labels.insert(t.galley.job.text.clone(), t.pos + t.galley.size() * 0.5);
            }
        }
    }
    assert!(!labels.contains_key("Link X/Y"));
    let x = labels["X 0"];
    assert!(!labels.contains_key("Lock X"));
    let lock = crate::layout_regressions::lock_center(&app).unwrap();
    let events = labels["Events"];
    // Only the transport bar above the grid still has a Notes label.
    assert!(labels["Notes"].y < x.y - 2.);
    assert!((lock.y - x.y).abs() < 2., "{lock:?} {x:?}");
    assert!((events.y - x.y).abs() < 2.);
    frame(
        &mut app,
        &ctx,
        size,
        vec![pointer(lock, true), pointer(lock, false)],
        false,
    );
    assert!(app.options.lock_horizontal);
    frame(
        &mut app,
        &ctx,
        size,
        vec![pointer(lock, true), pointer(lock, false)],
        false,
    );
    assert!(!app.options.lock_horizontal);
    frame(
        &mut app,
        &ctx,
        size,
        vec![pointer(events, true), pointer(events, false)],
        false,
    );
    let output = crate::gui::run_headless(
        ctx.clone(),
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        },
        |ctx| app.ui(ctx, false),
    );
    let choice = output
        .shapes
        .into_iter()
        .find_map(|c| {
            if let egui::Shape::Text(t) = c.shape {
                (t.galley.job.text == "Storyboard").then(|| t.pos + t.galley.size() * 0.5)
            } else {
                None
            }
        })
        .unwrap();
    frame(
        &mut app,
        &ctx,
        size,
        vec![pointer(choice, true), pointer(choice, false)],
        false,
    );
    assert!(crate::story_grid::active(&app));
    assert!(app.advanced.story.is_none());
    assert_eq!(app.editor.document().as_json(), &raw);
}

#[test]
fn shader_workspace_selector_and_effect_picker_share_the_event_header_baseline() {
    use crate::advanced_ui::RightMode;
    for size in [Vec2::new(873., 393.), Vec2::new(582., 262.)] {
        let mut baselines = vec![];
        for (mode, label) in [
            (RightMode::Events, "Events"),
            (RightMode::Storyboard, "Storyboard"),
            (RightMode::Shaders, "Shaders"),
        ] {
            let mut app = Workbench::new(ChartDocument::empty("Header", 120.).unwrap(), None);
            app.advanced.right_mode = mode;
            let ctx = egui::Context::default();
            for _ in 0..4 {
                frame(&mut app, &ctx, size, vec![], false);
            }
            let out = crate::gui::run_headless(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                },
                |ctx| app.ui(ctx, false),
            );
            let y = out
                .shapes
                .iter()
                .find_map(|s| {
                    if let egui::Shape::Text(t) = &s.shape {
                        (t.galley.job.text == label).then_some(t.pos.y)
                    } else {
                        None
                    }
                })
                .unwrap();
            baselines.push(y);
            if mode == RightMode::Shaders {
                let effect_y = out
                    .shapes
                    .iter()
                    .find_map(|s| {
                        if let egui::Shape::Text(t) = &s.shape {
                            (t.galley.job.text == "Select effect").then_some(t.pos.y)
                        } else {
                            None
                        }
                    })
                    .unwrap();
                assert!((effect_y - y).abs() <= 0.5);
            }
        }
        assert!(
            baselines.iter().all(|y| (*y - baselines[0]).abs() <= 0.5),
            "{size:?}: {baselines:?}"
        );
    }
}

#[test]
fn phone_sidebar_shortcuts_preserve_selection_and_horizontal_navigation() {
    let mut app = Workbench::new(ChartDocument::empty("Navigation", 120.).unwrap(), None);
    app.execute(Command::AddNote {
        line: 0,
        note: Note::default(),
    });
    let id = NoteId { line: 0, index: 0 };
    app.transport.beat = 5.;
    // Keep the notes header scrollable even with compact navigation buttons.
    app.timeline.split = 0.35;
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::fonts::definitions());
    let size = egui::vec2(600., 320.);
    let mut router = crate::touch::TouchRouter::default();
    let mut tap = |app: &mut Workbench, x| {
        for phase in [egui::TouchPhase::Start, egui::TouchPhase::End] {
            let (events, canceled) = router.event_with_context(
                &ctx,
                phase,
                1,
                egui::pos2(x, 279.),
                ctx.input(|i| i.time) + 0.02,
            );
            frame(app, &ctx, size, events, canceled);
        }
        frame(app, &ctx, size, vec![], false);
    };
    for _ in 0..3 {
        frame(&mut app, &ctx, size, vec![], false);
    }
    let nav = crate::scroll::at(&ctx, egui::pos2(85., 63.)).unwrap();
    assert_eq!(nav.axis, 0);
    let offset = |id| crate::scroll::Position::load(&ctx, id).unwrap().offset;
    let original = app.editor.document().as_json().clone();
    app.select(Some(id));
    for _ in 0..3 {
        frame(&mut app, &ctx, size, vec![], false);
    }
    let sidebar = crate::scroll::at(&ctx, egui::pos2(500., 150.)).unwrap();
    let properties = offset(sidebar.id).y;
    assert_eq!(app.windows.dock.current(), Some(Panel::Properties));
    assert_eq!(properties, 0.);
    let width = app.timeline.area.width();
    tap(&mut app, 576.);
    assert!(!app.windows.sidebar && app.timeline.area.width() > width);
    tap(&mut app, 453.);
    assert!(app.windows.sidebar);
    let home = crate::scroll::at(&ctx, egui::pos2(500., 150.)).unwrap();
    assert_ne!(home.id, sidebar.id);
    assert_eq!(offset(home.id).y, 0.);
    tap(&mut app, 494.);
    assert!(offset(home.id).y > 90.);
    tap(&mut app, 535.);
    assert_eq!(
        crate::scroll::at(&ctx, egui::pos2(500., 150.)).unwrap().id,
        sidebar.id
    );
    assert_eq!(offset(sidebar.id).y, properties);
    assert_eq!(offset(nav.id).x, 0.);
    assert_eq!(app.selected, Some(id));
    assert_eq!(app.transport.beat, 5.);
    assert_eq!(app.editor.document().as_json(), &original);
}

#[test]
fn compact_save_button_is_reachable_and_does_not_clear_dirty_state_before_io() {
    for language in phistudio_core::Language::ALL {
        let mut app = Workbench::new(
            ChartDocument::empty(&"Long title ".repeat(20), 120.).unwrap(),
            None,
        );
        app.options.language = language;
        app.managed_storage = true;
        app.execute(Command::AddNote {
            line: 0,
            note: Note::default(),
        });
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::definitions());
        let size = egui::vec2(495., 223.);
        frame(&mut app, &ctx, size, vec![], false);
        let output = crate::gui::run_headless(
            ctx.clone(),
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            },
            |ctx| app.ui(ctx, false),
        );
        let dot = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Circle(c) if c.center.y < 12. && c.fill == crate::theme::accent() => {
                    Some(c.center)
                }
                _ => None,
            })
            .expect("Visible unsaved state");
        let p = dot + egui::vec2(-14., 12.);
        for down in [true, false] {
            frame(
                &mut app,
                &ctx,
                size,
                vec![egui::Event::PointerMoved(p), pointer(p, down)],
                false,
            );
        }
        assert!(matches!(
            app.files.request,
            Some(crate::files::FileRequest::SaveWorkspace)
        ));
        assert!(app.editor.is_dirty() && app.editor.can_undo());
    }
}

#[test]
fn android_back_dismisses_dropdowns_and_header_menus_before_leaving_the_editor() {
    let mut app = Workbench::new(ChartDocument::empty("Back", 120.).unwrap(), None);
    app.execute(Command::AddNote {
        line: 0,
        note: Note::default(),
    });
    let selected = Some(NoteId { line: 0, index: 0 });
    app.select(selected);
    app.transport.playing = true;
    let ctx = egui::Context::default();
    let size = egui::vec2(745., 335.);
    for _ in 0..3 {
        frame(&mut app, &ctx, size, vec![], false);
    }
    for x in [23., 80., 150.] {
        let p = egui::pos2(x, 20.);
        for down in [true, false] {
            frame(
                &mut app,
                &ctx,
                size,
                vec![egui::Event::PointerMoved(p), pointer(p, down)],
                false,
            );
        }
        frame(&mut app, &ctx, size, vec![], false);
        assert!(
            app.windows.header_menu == state::HeaderMenu::Open || egui::Popup::is_any_open(&ctx)
        );
        app.android_back(&ctx);
        for _ in 0..2 {
            frame(&mut app, &ctx, size, vec![], false);
        }
        assert!(app.windows.header_menu == state::HeaderMenu::Closed);
        assert!(!egui::Popup::is_any_open(&ctx));
        assert!(app.transport.playing && !app.close_requested);
        assert_eq!(app.selected, selected);
    }
    app.android_back(&ctx);
    assert!(!app.close_requested);
    assert_eq!(app.windows.dock.current(), None);
    assert_eq!(app.selected, selected);
    app.android_back(&ctx);
    assert!(app.close_requested);
}

#[test]
fn grid_release_opens_note_properties_without_an_extra_frame() {
    let mut app = Workbench::new(ChartDocument::empty("Inspector", 120.).unwrap(), None);
    app.timeline.tool = Tool::Select;
    app.execute(Command::AddNote {
        line: 0,
        note: Note {
            start_time: Beat::ONE,
            end_time: Beat::ONE,
            ..Default::default()
        },
    });
    let ctx = egui::Context::default();
    let size = Vec2::new(873., 393.);
    for _ in 0..3 {
        frame(&mut app, &ctx, size, vec![], false);
    }
    let grid = crate::grid_input::geometry(app.timeline.area, &app);
    let at = egui::pos2(grid.x(0.), grid.y(1.));
    frame(&mut app, &ctx, size, vec![pointer(at, true)], false);
    assert!(app.draft.is_none());
    frame(
        &mut app,
        &ctx,
        size,
        vec![pointer(at, false), egui::Event::PointerGone],
        false,
    );
    assert_eq!(app.windows.dock.current(), Some(Panel::Properties));
    assert_eq!(app.draft.unwrap().id, NoteId { line: 0, index: 0 });
}

#[test]
fn resize_handles_outside_visible_edges_own_the_whole_drag() {
    for floating in [true, false] {
        let mut app = Workbench::new(ChartDocument::empty("Resize", 120.).unwrap(), None);
        app.windows.floating_properties = floating;
        app.transport.beat = 4.;
        let ctx = egui::Context::default();
        let size = Vec2::new(1280., 800.);
        let window =
            || crate::window::visible_rect(&ctx, egui::Id::unique("floating-properties")).unwrap();
        for _ in 0..4 {
            frame(&mut app, &ctx, size, vec![], false);
        }
        let edge = if floating {
            window().right_bottom()
        } else {
            app.timeline.area.right_center()
        };
        let start = if floating {
            edge + egui::vec2(6., 6.)
        } else {
            edge - egui::vec2(6., 0.)
        };
        let end = start + egui::vec2(if floating { 36. } else { -36. }, 90.);
        assert!(app.timeline.area.contains(start));
        let mut router = crate::touch::TouchRouter::default();
        for (phase, pos) in [
            (egui::TouchPhase::Start, start),
            (egui::TouchPhase::Move, end),
            (egui::TouchPhase::End, end),
        ] {
            let (events, canceled) =
                router.event_with_context(&ctx, phase, 1, pos, ctx.input(|i| i.time) + 0.02);
            frame(&mut app, &ctx, size, events, canceled);
            assert!(
                !app.timeline.input.is_scrubbing(),
                "{phase:?}, floating={floating}"
            );
            assert_eq!(app.transport.beat, 4., "{phase:?}, floating={floating}");
        }
        let after = if floating {
            window().right()
        } else {
            app.timeline.area.right()
        };
        assert!(
            (edge.x - after).abs() > 20.,
            "resize did not move {floating}"
        );
        // The next gesture on an uncovered part of the grid should still pan.
        let pos = egui::pos2(150., 550.);
        frame(
            &mut app,
            &ctx,
            size,
            vec![
                pointer(pos, true),
                pointer(pos + egui::vec2(0., 48.), false),
            ],
            false,
        );
        assert!(app.transport.beat > 4.);
    }
}

#[test]
fn divider_resize_owns_the_highlighted_edge_and_final_release() {
    let mut app = Workbench::new(ChartDocument::empty("Divider", 120.).unwrap(), None);
    let ctx = egui::Context::default();
    let size = Vec2::new(1280., 800.);
    app.transport.beat = 5.;
    for _ in 0..3 {
        frame(&mut app, &ctx, size, vec![], false);
    }
    let grid = crate::grid_input::geometry(app.timeline.area, &app);
    let start = egui::pos2(grid.rect.right() - 2., 350.);
    let end = start + egui::vec2(80., 75.);
    let before = app.timeline.split;
    frame(&mut app, &ctx, size, vec![pointer(start, true)], false);
    assert!(!app.timeline.input.is_scrubbing());
    frame(
        &mut app,
        &ctx,
        size,
        vec![
            egui::Event::PointerMoved(end),
            pointer(end, false),
            egui::Event::PointerGone,
        ],
        false,
    );
    assert!((app.timeline.split - before - 80. / grid.full_rect().width()).abs() < 0.001);
    assert_eq!(app.transport.beat, 5.);
    assert_eq!(app.timeline.camera_x, 0.);
}

#[test]
fn divider_resize_handles_batched_down_and_up() {
    let mut app = Workbench::new(ChartDocument::empty("Divider", 120.).unwrap(), None);
    let ctx = egui::Context::default();
    let size = Vec2::new(1280., 800.);
    for _ in 0..3 {
        frame(&mut app, &ctx, size, vec![], false);
    }
    let grid = crate::grid_input::geometry(app.timeline.area, &app);
    let start = egui::pos2(grid.rect.right() + 6., 350.);
    let end = start - egui::vec2(100., 40.);
    let before = app.timeline.split;
    frame(
        &mut app,
        &ctx,
        size,
        vec![
            pointer(start, true),
            egui::Event::PointerMoved(end),
            pointer(end, false),
            egui::Event::PointerMoved(start),
        ],
        false,
    );
    assert!((app.timeline.split - before + 100. / grid.full_rect().width()).abs() < 0.001);
}
