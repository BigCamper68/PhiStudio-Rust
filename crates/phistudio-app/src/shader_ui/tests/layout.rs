use super::*;

#[test]
fn shader_navigation_and_lane_labels_match_the_other_workspaces() {
    for size in [vec2(873., 393.), vec2(1194., 834.)] {
        let mut app = app();
        app.add_shader();
        for index in 0..8 {
            app.shaders.draft.as_mut().unwrap().raw["vars"][format!("uniform{index}")] = json!(1.);
        }
        assert!(app.apply_shader_draft());
        app.refresh_shaders();
        let ctx = egui::Context::default();
        ctx.set_global_style(crate::theme::style());
        for _ in 0..4 {
            frame(&mut app, &ctx, size, vec![]);
        }
        let out = frame(&mut app, &ctx, size, vec![]);
        let shader_grid = crate::grid_input::geometry(app.timeline.area, &app);
        assert!(surface::max_offset(&app, shader_grid.events()) > 0.);
        let preset = text_position(&out, "New: chromatic");
        let field = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Rect(r) if r.rect.contains(preset) => Some(r.rect),
                _ => None,
            })
            .min_by(|a, b| a.area().total_cmp(&b.area()))
            .unwrap();
        let label = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.text == "New: chromatic" => Some(t),
                _ => None,
            })
            .unwrap();
        assert_eq!(label.galley.rows.len(), 1);
        assert!(!label.galley.elided);
        let gap = field.width() - label.galley.size().x;
        assert!((28. ..=42.).contains(&gap), "{field:?} {gap}");
        let offset = text_position(&out, "X ");
        assert!((preset.y - offset.y).abs() < 1.);
        assert!(preset.x > offset.x && preset.x < shader_grid.rect.right());
        click(&mut app, &ctx, size, preset);
        let out_menu = frame(&mut app, &ctx, size, vec![]);
        let grayscale = text_position(&out_menu, "grayscale");
        click(&mut app, &ctx, size, grayscale);
        assert_eq!(PRESETS[app.shaders.preset], "grayscale");

        let lane_format = |out: &egui::FullOutput| {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.job.text == "X 1" => {
                        Some(t.galley.job.sections[0].format.clone())
                    }
                    _ => None,
                })
                .unwrap()
        };
        let shader_format = lane_format(&out);
        app.advanced.right_mode = RightMode::NoiseFields;
        let noise = frame(&mut app, &ctx, size, vec![]);
        let noise_format = lane_format(&noise);
        assert_eq!(shader_format.font_id, noise_format.font_id);
        assert_eq!(shader_format.color, noise_format.color);

        app.advanced.right_mode = RightMode::Events;
        frame(&mut app, &ctx, size, vec![]);
        let events_grid = crate::grid_input::geometry(app.timeline.area, &app);
        assert_eq!(shader_grid.rect.top(), events_grid.rect.top());
    }
}

#[test]
fn shader_column_guides_border_the_effect_and_parameter_lanes() {
    let mut app = app();
    app.add_shader();
    let ctx = egui::Context::default();
    let size = vec2(1194., 834.);
    for _ in 0..4 {
        frame(&mut app, &ctx, size, vec![]);
    }
    let grid = crate::grid_input::geometry(app.timeline.area, &app);
    let out = frame(&mut app, &ctx, size, vec![]);
    let has_guide = |x: f32, rect: Rect| {
        out.shapes.iter().any(|s| {
            matches!(&s.shape, egui::Shape::LineSegment { points, stroke }
                if *stroke == egui::Stroke::new(1_f32, border())
                && points[0].y == rect.top()
                && points[1].y == rect.bottom()
                && points.iter().all(|p| (p.x - x).abs() < 0.1))
        })
    };
    let effect = surface::column(&app, grid, false, 0.);
    let uniform = surface::column(&app, grid.events(), true, 0.);
    for (column, rect) in [(effect, grid.rect), (uniform, grid.event_rect)] {
        assert!(has_guide(column.left(), rect));
        assert!(has_guide(column.right(), rect));
        assert!(!has_guide(column.center().x, rect));
    }
    assert!((text_position(&out, "X 1").x - effect.center().x).abs() < 2.);
}

#[test]
fn dedicated_toolbars_open_edit_and_create_shaders_and_keys_at_the_fx_cursor() {
    let mut app = app();
    let ctx = egui::Context::default();
    let size = vec2(1194., 834.);
    assert!(app.shader_command(ShaderAction::Tempo(json!(60.))));
    app.transport.beat = 5.;
    for _ in 0..4 {
        frame(&mut app, &ctx, size, vec![]);
    }
    let out = frame(&mut app, &ctx, size, vec![]);
    assert!(!out.shapes.iter().any(
        |s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.job.text == "Add shader at cursor")
    ));
    click(&mut app, &ctx, size, text_position(&out, "+ Shader"));
    let g = crate::grid_input::geometry(app.timeline.area, &app);
    let at = pos2(g.rect.left() + 40., g.y(2.5));
    let end = pos2(at.x, g.y(4.5));
    frame(&mut app, &ctx, size, vec![pointer(at, true)]);
    frame(
        &mut app,
        &ctx,
        size,
        vec![egui::Event::PointerMoved(end), pointer(end, false)],
    );
    assert_eq!(surface::lane(&app.shaders.source["effects"][0], 0), 0.);
    let effect = &app.shaders.effects[0];
    assert_eq!(effect.start, Beat::new(2, 1, 2).unwrap());
    assert_eq!(effect.end, Beat::new(4, 1, 2).unwrap());

    app.shader_navigate(ShaderPage::Animation, Some("power".into()));
    let out = frame(&mut app, &ctx, size, vec![]);
    assert!(!out.shapes.iter().any(
        |s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.job.text == "Add key at cursor")
    ));
    click(&mut app, &ctx, size, text_position(&out, "+ Keyframe"));
    let g = crate::grid_input::geometry(app.timeline.area, &app);
    let at = pos2(parameter_x(&app, g, "power"), g.y(2.5));
    click(&mut app, &ctx, size, at);
    app.set_tool(crate::workbench::Tool::Select);
    let key = &app.shaders.effects[0].vars["power"][0];
    assert_eq!(key["startTime"], json!([2, 1, 2]));
    assert_eq!(key["endTime"], json!([2, 3, 4]));
    assert_eq!(app.shaders.animation.as_ref().unwrap().index, 0);

    for mode in [RightMode::Shaders, RightMode::NoiseFields] {
        app.advanced.right_mode = mode;
        if mode == RightMode::NoiseFields {
            app.add_noise();
        }
        let out = frame(&mut app, &ctx, size, vec![]);
        let toolbar = egui::containers::panel::PanelState::load(
            &ctx,
            egui::ViewportId::ROOT.root_ui_id().with("tools"),
        )
        .unwrap()
        .outer_rect;
        assert!(!out.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Text(t) if toolbar.contains(t.pos)
                && ["Duplicate", "Copy", "Paste", "Delete", "Properties", "Add key at cursor", "New GLSL", "GLSL"].contains(&t.galley.job.text.as_str())
        )));
        let before = app.editor.document().as_json().clone();
        click(&mut app, &ctx, size, text_position(&out, "Edit"));
        assert_eq!(
            app.windows.dock.current(),
            Some(crate::workbench::Panel::Edit)
        );
        for _ in 0..4 {
            frame(&mut app, &ctx, size, vec![]);
        }
        let out = frame(&mut app, &ctx, size, vec![]);
        click(&mut app, &ctx, size, text_position(&out, "Delete"));
        assert_ne!(app.editor.document().as_json(), &before);
        app.history_step(false);
        assert_eq!(app.editor.document().as_json(), &before);
        app.back();
        assert_ne!(
            app.windows.dock.current(),
            Some(crate::workbench::Panel::Edit)
        );
    }
}

#[test]
fn paired_shader_grids_reflow_with_the_inspector() {
    let mut app = app();
    app.add_shader();
    app.transport.beat = 2.;
    let ctx = egui::Context::default();
    let size = vec2(1194., 834.);
    for _ in 0..4 {
        frame(&mut app, &ctx, size, vec![]);
    }
    let original = app.editor.document().as_json().clone();
    let before = crate::grid_input::geometry(app.timeline.area, &app);
    assert!(before.rect.right() < before.event_rect.left());
    assert!((before.rect.left() - app.timeline.area.left() - 38.).abs() < 0.1);
    assert!((app.timeline.area.right() - before.event_rect.right() - 14.).abs() < 0.1);
    let handle = pos2(app.timeline.area.right() - 3., 350.);
    frame(&mut app, &ctx, size, vec![pointer(handle, true)]);
    frame(
        &mut app,
        &ctx,
        size,
        vec![egui::Event::PointerMoved(handle - vec2(80., 0.))],
    );
    frame(
        &mut app,
        &ctx,
        size,
        vec![pointer(handle - vec2(80., 0.), false)],
    );
    let narrow = crate::grid_input::geometry(app.timeline.area, &app);
    assert!(narrow.rect.width() < before.rect.width() - 25.);
    assert_eq!(before.y(3.), narrow.y(3.));
    assert_eq!(app.transport.beat, 2.);
    let out = frame(&mut app, &ctx, size, vec![]);
    for label in ["Notes", "Lock X"] {
        assert!(
            !out.shapes.iter().any(
                |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.job.text==label && t.pos.y > 40.)
            ),
            "Unexpected note-grid UI: {label}"
        );
    }
    app.windows.sidebar = false;
    for _ in 0..3 {
        frame(&mut app, &ctx, size, vec![]);
    }
    let wide = crate::grid_input::geometry(app.timeline.area, &app);
    assert!(wide.rect.width() > narrow.rect.width() + 100.);
    let out = frame(&mut app, &ctx, size, vec![]);
    assert!(
        (text_position(&out, "X 1").x - wide.rect.left() - surface::EFFECT_WIDTH / 2.).abs() < 2.
    );
    assert_eq!(app.editor.document().as_json(), &original);
}

#[test]
fn preview_header_style_and_size_are_shared_by_all_workspaces() {
    for size in [vec2(873., 393.), vec2(1194., 834.)] {
        let mut header = None;
        let mut preview_height: Option<f32> = None;
        for mode in [RightMode::Events, RightMode::Storyboard, RightMode::Shaders] {
            let mut app = app();
            app.advanced.right_mode = mode;
            if mode == RightMode::Shaders {
                app.add_shader();
            }
            app.windows.scroll_to_properties = false;
            let ctx = egui::Context::default();
            ctx.set_global_style(crate::theme::style());
            let mut out = frame(&mut app, &ctx, size, vec![]);
            for _ in 0..5 {
                out = frame(&mut app, &ctx, size, vec![]);
            }
            let format = out
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.job.text == "PREVIEW" => {
                        Some(t.galley.job.sections[0].format.clone())
                    }
                    _ => None,
                })
                .expect("Shared Preview header");
            if let Some((font, color)) = &header {
                assert_eq!(&format.font_id, font);
                assert_eq!(&format.color, color);
            } else {
                header = Some((format.font_id, format.color));
            }
            let height = app.preview.rect.height();
            assert!(height > 120., "Preview is too small on {size:?}: {height}");
            if let Some(previous) = preview_height {
                assert!(
                    (height - previous).abs() < 8.,
                    "Preview differs between workspaces"
                );
            } else {
                preview_height = Some(height);
            }
            assert!(!out.shapes.iter().any(
                |s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.job.text == "Effects")
            ));
        }
    }
}

#[test]
fn shader_inspector_stays_inside_the_screen_with_the_native_theme() {
    let mut app = app();
    app.shaders.preset = 9;
    app.add_shader();
    let ctx = egui::Context::default();
    ctx.set_global_style(crate::theme::style());
    let size = vec2(873., 393.);
    for page in [
        ShaderPage::Effect,
        ShaderPage::Parameters,
        ShaderPage::Animation,
        ShaderPage::Effect,
    ] {
        app.shader_navigate(page, Some("color".into()));
        if page == ShaderPage::Animation {
            app.shader_create_animation();
        }
        for _ in 0..6 {
            frame(&mut app, &ctx, size, vec![]);
        }
        let panel = egui::containers::panel::PanelState::load(
            &ctx,
            egui::ViewportId::ROOT.root_ui_id().with("context"),
        )
        .unwrap();
        assert!(
            panel.outer_rect.right() <= size.x + 0.5,
            "Inspector overflow on {page:?}: {:?}",
            panel.outer_rect
        );
        assert!((panel.outer_rect.left() - app.timeline.area.right()).abs() < 0.5);
    }
}

#[test]
fn inspector_resize_uses_down_and_final_touch_release_when_events_are_batched() {
    for mode in [RightMode::Events, RightMode::Shaders] {
        let mut app = app();
        app.advanced.right_mode = mode;
        app.transport.beat = 2.;
        let ctx = egui::Context::default();
        ctx.set_global_style(crate::theme::style());
        let size = vec2(873., 393.);
        for _ in 0..4 {
            frame(&mut app, &ctx, size, vec![]);
        }
        let original = app.editor.document().as_json().clone();
        let before = app.timeline.area.right();
        let a = pos2(before - 1., size.y * 0.5);
        let b = a - vec2(70., 0.);
        frame(
            &mut app,
            &ctx,
            size,
            vec![
                pointer(a, true),
                egui::Event::PointerMoved(a - vec2(30., 0.)),
                pointer(b, false),
                egui::Event::PointerGone,
            ],
        );
        assert!(app.timeline.area.right() < before - 50.);
        assert!((app.timeline.area.right() - b.x).abs() < 1.);
        assert_eq!(app.transport.beat, 2.);
        assert_eq!(app.editor.document().as_json(), &original);
        app.set_tool(crate::workbench::Tool::Event);
        let a = pos2(app.timeline.area.right() - 1., size.y * 0.5);
        let b = a + vec2(40., 0.);
        let dragging = frame(
            &mut app,
            &ctx,
            size,
            vec![pointer(a, true), egui::Event::PointerMoved(b)],
        );
        let highlighted = |out: &egui::FullOutput, edge: f32| {
            out.shapes.iter().any(|s| {
                matches!(&s.shape,
                    egui::Shape::LineSegment { points, stroke }
                    if stroke.color == egui::Color32::WHITE
                        && (points[0].x - edge).abs() <= 2.
                        && points[0].x == points[1].x
                        && (points[0].y - points[1].y).abs() > 200.
                )
            })
        };
        assert!(highlighted(&dragging, app.timeline.area.right()));
        let release = b + vec2(30., 0.);
        let released = frame(
            &mut app,
            &ctx,
            size,
            vec![pointer(release, false), egui::Event::PointerGone],
        );
        assert!(!highlighted(&released, app.timeline.area.right()));
        assert!((app.timeline.area.right() - release.x).abs() < 1.);
        assert_eq!(app.editor.document().as_json(), &original);
        assert!(!app.timeline.input.is_scrubbing());
    }
}
