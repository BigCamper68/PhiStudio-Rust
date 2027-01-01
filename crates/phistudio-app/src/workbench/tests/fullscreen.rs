use super::*;

#[test]
fn workspace_preview_replaces_each_grid_and_returns_through_the_sidebar() {
    use crate::advanced_ui::RightMode;

    for (mode, size, behind_grid) in [
        (RightMode::Events, Vec2::new(873., 393.), false),
        (RightMode::Shaders, Vec2::new(393., 873.), false),
        (RightMode::NoiseFields, Vec2::new(873., 393.), false),
        (RightMode::Events, Vec2::new(873., 393.), true),
    ] {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::definitions());
        let mut router = crate::touch::TouchRouter::default();
        let mut app = Workbench::new(
            ChartDocument::empty("Workspace Preview", 120.).unwrap(),
            None,
        );
        app.advanced.right_mode = mode;
        app.options.preview_behind_grid = behind_grid;
        app.preview.texture = Some(egui::TextureId::User(42));
        app.transport.playing = true;
        let original = app.editor.document().as_json().clone();
        let draw = |app: &mut Workbench, events, canceled| {
            crate::gui::run_headless(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    events,
                    ..Default::default()
                },
                |ctx| app.ui(ctx, canceled),
            )
        };
        let mut tap = |app: &mut Workbench, pos| {
            let mut phase_frame = |phase| {
                let time = ctx.input(|i| i.time) + 0.02;
                let (events, canceled) = router.event_with_context(&ctx, phase, 1, pos, time);
                draw(app, events, canceled)
            };
            phase_frame(egui::TouchPhase::Start);
            phase_frame(egui::TouchPhase::End)
        };
        let labeled = |out: &egui::FullOutput, label| {
            out.shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.job.text == label => {
                        let center = text.pos + text.galley.size() * 0.5;
                        shape.clip_rect.contains(center).then_some(center)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing visible {label} control"))
        };
        for _ in 0..3 {
            draw(&mut app, vec![], false);
        }
        let grid = app.timeline.area;
        let output = draw(&mut app, vec![], false);
        if !behind_grid {
            let sound = labeled(&output, "♪");
            assert!(labeled(&output, "▣").x < sound.x);
            assert!(sound.x < labeled(&output, "↗").x);
        }
        let icon_color = |output: &egui::FullOutput| {
            output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.job.text == "▣" => {
                        Some(text.galley.job.sections[0].format.color)
                    }
                    _ => None,
                })
                .unwrap()
        };
        assert!(app.options.preview_in_workspace);
        assert_eq!(icon_color(&output), egui::Color32::WHITE);
        tap(&mut app, labeled(&output, "▣"));
        assert!(!app.options.preview_in_workspace);
        let output = draw(&mut app, vec![], false);
        assert_eq!(icon_color(&output), egui::Color32::GRAY);
        tap(&mut app, labeled(&output, "▣"));
        assert!(app.options.preview_in_workspace);
        let previous_preview = app.preview.rect.center();
        let launch = if behind_grid {
            labeled(&draw(&mut app, vec![], false), "Open Preview in workspace")
        } else {
            previous_preview
        };
        let output = tap(&mut app, launch);
        assert!(app.preview.in_workspace);
        assert!(!app.preview.fullscreen);
        assert!(!app.timeline.area.is_positive());
        assert!(grid.contains(app.preview.rect.center()));
        assert!(
            app.preview.rect.right()
                < if behind_grid {
                    launch.x
                } else {
                    previous_preview.x
                }
        );
        let images = output
            .shapes
            .iter()
            .filter(|shape| matches!(&shape.shape, egui::Shape::Mesh(mesh) if mesh.texture_id == egui::TextureId::User(42)))
            .count();
        assert_eq!(images, 1, "Only the workspace Preview image should remain");
        let exit = labeled(&output, "Exit to editor");
        let output = tap(&mut app, exit);
        assert!(!app.preview.expanded());
        labeled(&output, "▣");
        assert!(app.timeline.area.is_positive());
        assert_eq!(app.preview.rect.center(), previous_preview);
        assert!(app.advanced.right_mode == mode);
        assert!(app.transport.playing);
        assert_eq!(app.editor.document().as_json(), &original);
    }
}

#[test]
fn workspace_preview_reuses_navigation_and_keeps_grid_shortcuts_inactive() {
    let size = Vec2::new(873., 393.);
    let ctx = egui::Context::default();
    let mut app = group_app();
    app.select(Some(phistudio_core::NoteId { line: 0, index: 0 }));
    app.preview.in_workspace = true;
    app.options.preview_in_workspace = true;
    app.transport.playing = true;
    app.transport.beat = 8.;
    let original = app.editor.document().as_json().clone();
    frame(&mut app, &ctx, size, vec![], false);
    let start = app.preview.rect.center();
    let end = start + egui::vec2(0., 55.);
    frame(&mut app, &ctx, size, vec![pointer(start, true)], false);
    assert!(app.is_scrubbing());
    frame(&mut app, &ctx, size, vec![pointer(end, false)], false);
    assert!(!app.is_scrubbing());
    assert!(app.transport.beat > 8.);
    frame(
        &mut app,
        &ctx,
        size,
        shortcut(egui::Key::Delete, egui::Modifiers::NONE),
        false,
    );
    assert_eq!(app.editor.document().as_json(), &original);
    frame(
        &mut app,
        &ctx,
        size,
        shortcut(egui::Key::Escape, egui::Modifiers::NONE),
        false,
    );
    assert!(!app.preview.expanded());
    assert!(app.transport.playing);
    app.preview.in_workspace = true;
    app.back();
    assert!(!app.preview.expanded());
    assert!(app.options.preview_in_workspace);
}

#[test]
fn preview_tap_enters_fullscreen_and_static_pause_target_returns_without_stopping_playback() {
    for size in [Vec2::new(873., 393.), Vec2::new(393., 873.)] {
        let mut app = Workbench::new(ChartDocument::empty("Fullscreen", 120.).unwrap(), None);
        app.options.preview_in_workspace = false;
        let ctx = egui::Context::default();
        for _ in 0..3 {
            frame(&mut app, &ctx, size, vec![], false);
        }
        let original = app.editor.document().as_json().clone();
        app.transport.playing = true;
        let tap = app.preview.rect.center();
        frame(
            &mut app,
            &ctx,
            size,
            vec![pointer(tap, true), pointer(tap, false)],
            false,
        );
        assert!(app.preview.fullscreen);
        frame(&mut app, &ctx, size, vec![], false);
        assert!(app.transport.playing);
        assert!(!app.timeline.area.is_positive());
        let exit = app.fullscreen_exit_rect(app.preview.rect).center();
        frame(
            &mut app,
            &ctx,
            size,
            vec![pointer(exit, true), pointer(exit, false)],
            false,
        );
        assert!(!app.preview.fullscreen);
        assert!(app.transport.playing);
        assert_eq!(app.editor.document().as_json(), &original);
        app.preview.fullscreen = true;
        app.back();
        assert!(!app.preview.fullscreen);
        assert!(app.transport.playing);
    }
}

#[test]
fn holding_fullscreen_return_never_enters_scrub_or_pauses_playback() {
    for playing in [false, true] {
        let mut app = Workbench::new(
            ChartDocument::empty("Return transport", 120.).unwrap(),
            None,
        );
        let ctx = egui::Context::default();
        let size = Vec2::new(1194., 834.);
        app.preview.fullscreen = true;
        app.transport.playing = playing;
        app.transport.beat = 8.;
        for _ in 0..3 {
            frame(&mut app, &ctx, size, vec![], false);
        }
        let exit = app.fullscreen_exit_rect(app.preview.rect).center();
        frame(&mut app, &ctx, size, vec![pointer(exit, true)], false);
        assert!(!app.is_scrubbing());
        assert_eq!(app.transport.playing, playing);
        for _ in 0..5 {
            frame(&mut app, &ctx, size, vec![], false);
            assert!(!app.is_scrubbing());
            assert_eq!(app.transport.playing, playing);
        }
        let outside = exit + egui::vec2(200., 150.);
        frame(
            &mut app,
            &ctx,
            size,
            vec![egui::Event::PointerMoved(outside)],
            false,
        );
        assert!(!app.is_scrubbing());
        assert_eq!(app.transport.beat, 8.);
        frame(&mut app, &ctx, size, vec![pointer(outside, false)], false);
        assert!(app.preview.fullscreen);
        assert_eq!(app.transport.playing, playing);
        frame(&mut app, &ctx, size, vec![pointer(exit, true)], false);
        assert!(!app.is_scrubbing());
        frame(&mut app, &ctx, size, vec![pointer(exit, false)], false);
        assert!(!app.preview.fullscreen);
        assert_eq!(app.transport.playing, playing);
    }
}

#[test]
fn fullscreen_scrubbing_preserves_playback_and_final_release_coordinate() {
    for playing in [false, true] {
        let mut app = Workbench::new(ChartDocument::empty("Preview scrub", 120.).unwrap(), None);
        app.preview.fullscreen = true;
        app.transport.beat = 10.;
        app.transport.playing = playing;
        let ctx = egui::Context::default();
        let size = Vec2::new(873., 393.);
        frame(&mut app, &ctx, size, vec![], false);
        let start = app.preview.rect.center();
        frame(&mut app, &ctx, size, vec![pointer(start, true)], false);
        assert!(app.is_scrubbing());
        frame(
            &mut app,
            &ctx,
            size,
            vec![egui::Event::PointerMoved(start + egui::vec2(3., 96.))],
            false,
        );
        frame(
            &mut app,
            &ctx,
            size,
            vec![pointer(start + egui::vec2(4., 144.), false)],
            false,
        );
        assert!((app.transport.beat - 11.5).abs() < 1e-8);
        assert_eq!(app.transport.playing, playing);
        assert!(!app.is_scrubbing());
        assert!(app.preview.pick.is_none());
        assert!(app.preview.fullscreen);
    }
}

#[test]
fn fullscreen_scrub_locks_its_axis_and_reverses_immediately_at_zero() {
    let size = Vec2::new(873., 393.);
    for playing in [false, true] {
        let mut app = Workbench::new(ChartDocument::empty("Scrub", 120.).unwrap(), None);
        let ctx = egui::Context::default();
        app.preview.fullscreen = true;
        app.transport.playing = playing;
        app.transport.beat = 10.;
        frame(&mut app, &ctx, size, vec![], false);
        let start = app.preview.rect.center();
        let touch = |phase, pos| egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(7),
            phase,
            pos,
            force: None,
        };
        let step = (app.options.scroll_speed / app.timeline.zoom) as f64;
        frame(
            &mut app,
            &ctx,
            size,
            vec![touch(egui::TouchPhase::Start, start)],
            false,
        );
        for (x, y) in [(1., 60.), (180., 80.), (160., 20.)] {
            frame(
                &mut app,
                &ctx,
                size,
                vec![touch(egui::TouchPhase::Move, start + Vec2::new(x, y))],
                false,
            );
            assert!((app.transport.beat - (10. + y as f64 * step)).abs() < 1e-5);
            assert_eq!(app.transport.playing, playing);
            assert!(app.is_scrubbing());
        }
        frame(
            &mut app,
            &ctx,
            size,
            vec![touch(egui::TouchPhase::End, start + Vec2::new(100., 40.))],
            false,
        );
        assert!((app.transport.beat - (10. + 40. * step)).abs() < 1e-5);
        assert!(!app.is_scrubbing());
        assert!(app.preview.pick.is_none());
        app.transport.beat = step * 20.;
        frame(
            &mut app,
            &ctx,
            size,
            vec![touch(egui::TouchPhase::Start, start)],
            false,
        );
        frame(
            &mut app,
            &ctx,
            size,
            vec![touch(egui::TouchPhase::Move, start - Vec2::new(0., 100.))],
            false,
        );
        assert_eq!(app.transport.beat, 0.);
        frame(
            &mut app,
            &ctx,
            size,
            vec![touch(egui::TouchPhase::Move, start - Vec2::new(0., 90.))],
            false,
        );
        assert!((app.transport.beat - step * 10.).abs() < 1e-5);
        frame(
            &mut app,
            &ctx,
            size,
            vec![touch(egui::TouchPhase::End, start - Vec2::new(0., 80.))],
            false,
        );
        assert!((app.transport.beat - step * 20.).abs() < 1e-5);
        assert_eq!(app.transport.playing, playing);
    }
}

#[test]
fn fullscreen_multitouch_cancels_only_the_scrub_and_retains_playback_intent() {
    let size = Vec2::new(873., 393.);
    let mut app = Workbench::new(ChartDocument::empty("Multi", 120.).unwrap(), None);
    let ctx = egui::Context::default();
    app.preview.fullscreen = true;
    app.transport.playing = true;
    app.transport.beat = 5.;
    frame(&mut app, &ctx, size, vec![], false);
    let start = app.preview.rect.center();
    let touch = |id, phase| egui::Event::Touch {
        device_id: egui::TouchDeviceId(0),
        id: egui::TouchId(id),
        phase,
        pos: start,
        force: None,
    };
    frame(
        &mut app,
        &ctx,
        size,
        vec![touch(1, egui::TouchPhase::Start)],
        false,
    );
    frame(
        &mut app,
        &ctx,
        size,
        vec![touch(2, egui::TouchPhase::Start)],
        true,
    );
    assert!(app.transport.playing && app.is_scrubbing() && app.preview.owns_multitouch());
    frame(
        &mut app,
        &ctx,
        size,
        vec![touch(1, egui::TouchPhase::End)],
        false,
    );
    assert!(app.is_scrubbing());
    frame(
        &mut app,
        &ctx,
        size,
        vec![touch(2, egui::TouchPhase::End)],
        false,
    );
    assert!(app.transport.playing && !app.is_scrubbing());
    frame(
        &mut app,
        &ctx,
        size,
        vec![
            touch(3, egui::TouchPhase::Start),
            touch(3, egui::TouchPhase::Cancel),
        ],
        false,
    );
    assert!(!app.transport.playing);
}

#[test]
fn fullscreen_pinch_changes_grid_scale_and_scrub_speed_without_scaling_the_image() {
    use egui::TouchPhase::{End, Move, Start};
    for size in [Vec2::new(873., 393.), Vec2::new(393., 873.)] {
        let mut app = Workbench::new(ChartDocument::empty("Pinch preview", 120.).unwrap(), None);
        let texture = egui::TextureId::User(42);
        app.preview.texture = Some(texture);
        app.open_fullscreen_preview();
        app.transport.beat = 12.;
        app.transport.playing = true;
        app.timeline.zoom = 96.;
        app.options.scroll_speed = 1.;
        let context = egui::Context::default();
        let mut router = crate::touch::TouchRouter::default();
        frame(&mut app, &context, size, vec![], false);
        let viewport = app.preview.rect;
        let center = viewport.center() + egui::vec2(viewport.width() * 0.15, 0.);
        let mut send = |app: &mut Workbench, phase, id, point| {
            let (events, canceled) = router.event(phase, id, point);
            frame(app, &context, size, events, canceled);
        };

        send(&mut app, Start, 1, center - egui::vec2(28., 0.));
        send(&mut app, Start, 2, center + egui::vec2(28., 0.));
        send(&mut app, Move, 1, center - egui::vec2(56., 0.));
        send(&mut app, Move, 2, center + egui::vec2(56., 0.));
        assert!((app.timeline.zoom - 192.).abs() < 0.001);
        let output = crate::gui::run_headless(
            context.clone(),
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            },
            |ctx| app.ui(ctx, false),
        );
        let image = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) if mesh.texture_id == texture => Some(mesh),
                _ => None,
            })
            .unwrap();
        assert_eq!(image.calc_bounds(), viewport);

        send(&mut app, End, 2, center + egui::vec2(56., 0.));
        send(&mut app, Move, 1, center + egui::vec2(0., 60.));
        send(&mut app, End, 1, center + egui::vec2(0., 60.));
        assert!(app.preview.pick.is_none());
        assert!(!app.is_scrubbing());
        assert!(app.transport.playing);
        assert_eq!(app.transport.beat, 12.);

        send(&mut app, Start, 3, center);
        send(&mut app, End, 3, center + egui::vec2(0., 96.));
        assert!((app.transport.beat - 12.5).abs() < 0.001);

        let beat = app.transport.beat;
        send(&mut app, Start, 4, center - egui::vec2(56., 0.));
        send(&mut app, Start, 5, center + egui::vec2(56., 0.));
        send(&mut app, Move, 4, center - egui::vec2(28., 0.));
        send(&mut app, Move, 5, center + egui::vec2(28., 0.));
        send(&mut app, End, 5, center + egui::vec2(28., 0.));
        send(&mut app, End, 4, center - egui::vec2(28., 0.));
        assert!((app.timeline.zoom - 96.).abs() < 0.001);
        assert_eq!(app.transport.beat, beat);

        send(&mut app, Start, 6, center);
        send(&mut app, End, 6, center - egui::vec2(0., 96.));
        assert!((app.transport.beat - 11.5).abs() < 0.001);
        assert!(app.preview.pick.is_none());
        assert!(!app.editor.is_dirty());

        let exit = app.fullscreen_exit_rect(viewport).center();
        send(&mut app, Start, 7, exit);
        send(&mut app, End, 7, exit);
        assert!(!app.preview.fullscreen);
    }
}
