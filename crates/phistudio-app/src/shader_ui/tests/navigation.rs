use super::*;

#[test]
fn shader_actions_fit_in_a_narrow_inspector() {
    let mut app = app();
    app.add_shader();
    let _language = crate::i18n::Scope::enter(phistudio_core::Language::Russian);
    let ctx = egui::Context::default();
    ctx.set_global_style(crate::theme::style());
    ctx.set_fonts(crate::fonts::definitions());
    let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(190., 820.));
    let out = crate::gui::run_headless(
        ctx.clone(),
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ctx| {
            ctx.root_ui(|root| {
                egui::CentralPanel::default_margins().show(root, |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    app.scroll_panel(
                        ui,
                        crate::workbench::Panel::Properties,
                        egui::ScrollArea::vertical(),
                    );
                })
            });
        },
    );
    for label in ["Apply", "Reset", "Source ↗"] {
        let label = crate::i18n::tr(label);
        let (clip, text) = out
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text == label => {
                    Some((shape.clip_rect, text))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing {label}"));
        assert_eq!(text.galley.rows.len(), 1, "{label}");
        assert!(clip.contains_rect(Rect::from_min_size(text.pos, text.galley.size())));
    }
}

#[test]
fn compact_and_tablet_workspace_switch_add_undo_and_return_use_real_widgets() {
    for size in [vec2(873., 393.), vec2(1194., 834.)] {
        let mut app = app();
        let ctx = egui::Context::default();
        for _ in 0..3 {
            frame(&mut app, &ctx, size, vec![]);
        }
        let out = frame(&mut app, &ctx, size, vec![]);
        assert!(app.timeline.area.is_positive());
        assert_eq!(
            out.shapes
                .iter()
                .filter(
                    |s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.job.text == "+ Shader")
                )
                .count(),
            1
        );
        let add = text_position(&out, "+ Shader");
        click(&mut app, &ctx, size, add);
        let grid = crate::grid_input::geometry(app.timeline.area, &app);
        let start = pos2(grid.rect.left() + surface::EFFECT_WIDTH * 0.5, grid.y(0.25));
        let end = pos2(start.x, grid.y(1.25));
        frame(&mut app, &ctx, size, vec![pointer(start, true)]);
        frame(
            &mut app,
            &ctx,
            size,
            vec![egui::Event::PointerMoved(end), pointer(end, false)],
        );
        assert_eq!(app.shaders.effects.len(), 1);
        assert!(app.editor.is_dirty());
        app.shader_key(egui::Key::Z, egui::Modifiers::COMMAND);
        frame(&mut app, &ctx, size, vec![]);
        assert!(app.shaders.effects.is_empty());
        assert!(!app.editor.is_dirty());
        app.shader_key(egui::Key::Y, egui::Modifiers::COMMAND);
        frame(&mut app, &ctx, size, vec![]);
        assert_eq!(app.shaders.effects.len(), 1);
        let out = frame(&mut app, &ctx, size, vec![]);
        let selector = text_position(&out, "Shaders");
        click(&mut app, &ctx, size, selector);
        let out = frame(&mut app, &ctx, size, vec![]);
        let events = text_position(&out, "Events");
        click(&mut app, &ctx, size, events);
        assert!(app.advanced.right_mode == RightMode::Events);
    }
}

#[test]
fn ruler_scrub_keeps_playback_intent_and_uses_final_release_position() {
    let mut app = app();
    let ctx = egui::Context::default();
    let size = vec2(1194., 834.);
    app.add_shader();
    for _ in 0..3 {
        frame(&mut app, &ctx, size, vec![]);
    }
    let grid = crate::grid_input::geometry(app.timeline.area, &app);
    let pos = pos2(grid.rect.left() - 12., grid.y(2.));
    app.transport.playing = true;
    frame(
        &mut app,
        &ctx,
        size,
        vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
    );
    frame(
        &mut app,
        &ctx,
        size,
        vec![egui::Event::PointerMoved(pos + vec2(0., 48.))],
    );
    assert!(app.transport.playing && app.is_scrubbing());
    let before = app.transport.beat;
    let release = pos + vec2(0., 96.);
    frame(&mut app, &ctx, size, vec![pointer(release, false)]);
    assert!(app.transport.playing && !app.is_scrubbing());
    assert!(
        (app.transport.beat - before - 0.5).abs() < 0.01,
        "final release must add another half beat"
    );
}

#[test]
fn vignette_color_radius_and_animation_have_visible_return_paths() {
    for size in [vec2(873., 393.), vec2(1194., 834.)] {
        let mut app = app();
        app.shaders.preset = PRESETS.iter().position(|p| *p == "vignette").unwrap();
        app.add_shader();
        let ctx = egui::Context::default();
        for _ in 0..4 {
            frame(&mut app, &ctx, size, vec![]);
        }
        let handle = pos2(app.timeline.area.right() - 3., size.y * 0.5);
        frame(&mut app, &ctx, size, vec![pointer(handle, true)]);
        frame(
            &mut app,
            &ctx,
            size,
            vec![egui::Event::PointerMoved(handle - vec2(200., 0.))],
        );
        frame(
            &mut app,
            &ctx,
            size,
            vec![pointer(handle - vec2(200., 0.), false)],
        );
        let original = app.editor.document().as_json().clone();
        choose_page(&mut app, &ctx, size, "Parameters");
        assert_eq!(app.shaders.page, ShaderPage::Parameters);
        assert_eq!(app.shaders.track.as_deref(), Some("color"));
        let out = frame(&mut app, &ctx, size, vec![]);
        for s in &out.shapes {
            if let egui::Shape::Text(t) = &s.shape
                && t.galley.job.text == "Back to effect"
            {
                assert!(
                    s.clip_rect
                        .contains_rect(Rect::from_min_size(t.pos, t.galley.size())),
                    "Back button was clipped at {size:?}"
                );
            }
        }
        let grid = crate::grid_input::geometry(app.timeline.area, &app);
        let header = pos2(
            grid.event_rect.center().x,
            app.timeline.area.top() - crate::timeline::NAVIGATION_HEIGHT / 2.,
        );
        if crate::scroll::at(&ctx, header).is_some() {
            let mut router = crate::touch::TouchRouter::default();
            for (phase, offset, time) in [
                (egui::TouchPhase::Start, 0., 1.),
                (egui::TouchPhase::Move, -160., 1.1),
                (egui::TouchPhase::End, -160., 1.2),
            ] {
                let (events, canceled) =
                    router.event_with_context(&ctx, phase, 1, header + vec2(offset, 0.), time);
                assert!(!canceled);
                frame(&mut app, &ctx, size, events);
            }
        }
        let out = frame(&mut app, &ctx, size, vec![]);
        let parameter = text_position(&out, "color");
        assert!(parameter.y < app.timeline.area.top());
        click(&mut app, &ctx, size, parameter);
        let out = frame(&mut app, &ctx, size, vec![]);
        let radius = out
            .shapes
            .iter()
            .rev()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.text == "radius" => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .expect("Parameter choice in popup");
        click(&mut app, &ctx, size, radius);
        assert_eq!(app.shaders.track.as_deref(), Some("radius"));
        assert!(app.shaders.animation_track().is_none());
        let out = frame(&mut app, &ctx, size, vec![]);
        click(&mut app, &ctx, size, text_position(&out, "Back to effect"));
        assert_eq!(app.shaders.page, ShaderPage::Effect);
        assert!(app.shaders.animation_track().is_none());
        assert_eq!(app.editor.document().as_json(), &original);
        choose_page(&mut app, &ctx, size, "Animation");
        assert_eq!(app.shaders.page, ShaderPage::Animation);
        for _ in 0..20 {
            frame(&mut app, &ctx, size, vec![]);
        }
        let out = frame(&mut app, &ctx, size, vec![]);
        click(
            &mut app,
            &ctx,
            size,
            text_position(&out, "Create animation"),
        );
        assert!(app.shaders.animation.is_some());
        assert!(is_animated(
            &app.editor.document().as_json()[EXTRA_KEY]["effects"][0]["vars"]["radius"]
        ));
        for _ in 0..20 {
            frame(&mut app, &ctx, size, vec![]);
        }
        app.shaders.animation.as_mut().unwrap().end = "unfinished".into();
        let out = frame(&mut app, &ctx, size, vec![]);
        click(&mut app, &ctx, size, text_position(&out, "Back to effect"));
        assert!(app.modal_open() && app.inspector_dirty());
        for _ in 0..3 {
            frame(&mut app, &ctx, size, vec![]);
        }
        let out = frame(&mut app, &ctx, size, vec![]);
        click(&mut app, &ctx, size, text_position(&out, "Discard changes"));
        assert_eq!(app.shaders.page, ShaderPage::Effect);
        assert!(app.shaders.animation_track().is_none());
        assert!(!app.close_requested);
        assert!(
            app.error.is_none(),
            "Explicit discard clears unfinished input"
        );
        assert!(app.shaders.animation.is_none());
        app.history_step(false);
        app.refresh_shaders();
        assert_eq!(app.editor.document().as_json(), &original);
    }
}

#[test]
fn native_back_unwinds_animation_parameter_and_workspace_without_closing_the_app() {
    let mut app = app();
    app.shaders.preset = 9;
    app.add_shader();
    app.shader_navigate(ShaderPage::Animation, Some("radius".into()));
    app.back();
    assert_eq!(app.shaders.page, ShaderPage::Parameters);
    app.back();
    assert_eq!(app.shaders.page, ShaderPage::Effect);
    app.back();
    assert!(app.advanced.right_mode == RightMode::Events);
    assert!(!app.close_requested);
}

#[test]
fn parameter_refresh_keeps_the_selected_keyframe_after_a_commit() {
    let mut app = app();
    app.shaders.preset = 9;
    app.add_shader();
    app.shaders.draft.as_mut().unwrap().raw["vars"]["radius"] = json!([
        {"startTime":[0,0,1],"endTime":[1,0,1],"start":1.,"end":2.,"easingType":1},
        {"startTime":[1,0,1],"endTime":[2,0,1],"start":2.,"end":3.,"easingType":1}
    ]);
    assert!(app.apply_shader_draft());
    app.refresh_shaders();
    app.shader_navigate(ShaderPage::Animation, Some("radius".into()));
    app.shaders.animation = app
        .shaders
        .draft
        .as_ref()
        .and_then(|d| animation_draft(&d.raw, "radius", 1));
    app.shaders.animation.as_mut().unwrap().raw["end"] = json!(4.);
    assert!(app.apply_shader_draft());
    app.refresh_shaders();
    assert_eq!(app.shaders.animation.as_ref().unwrap().index, 1);
    assert_eq!(app.shaders.animation.as_ref().unwrap().raw["end"], 4.);
}

#[test]
fn shader_bpm_grid_and_transport_keep_the_same_playback_time() {
    let mut app = app();
    app.add_shader();
    assert!(app.shader_command(ShaderAction::Tempo(json!(60.))));
    app.refresh_shaders();
    app.set_grid_beat(3.);
    assert_eq!(app.grid_beat(), 3.);
    assert_eq!(app.transport.beat, 6.);
    assert_eq!(app.grid_bpm(), 60.);
    let seconds = app.editor.document().tempo().seconds_at(app.transport.beat);
    assert_eq!(seconds, 3.);
    app.shader_navigate(ShaderPage::Tempo, None);
    let original = app.editor.document().as_json().clone();
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&mut app, &ctx, vec2(873., 393.), vec![]);
    }
    assert_eq!(app.editor.document().as_json(), &original);
    app.shader_navigate(ShaderPage::Effect, None);
    assert_eq!(
        app.editor.document().tempo().seconds_at(app.transport.beat),
        seconds
    );
}

#[test]
fn bundled_presets_embed_reusable_sources_and_preserve_existing_project_files() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app();
    app.file = Some(temp.path().join("chart.json"));
    let collision = temp.path().join("phistudio-sepia.glsl");
    std::fs::write(&collision, "A project shader").unwrap();
    let original = app.editor.document().as_json().clone();

    app.shaders.preset = PRESETS.iter().position(|p| *p == "sepia").unwrap();
    app.add_shader();
    let document = app.editor.document();
    assert_eq!(app.shaders.effects[0].shader, "/phistudio-sepia-1.glsl");
    let sepia = shader_sources(document).unwrap();
    assert_eq!(sepia.len(), 1);
    let code = sepia["phistudio-sepia-1.glsl"].as_str().unwrap();
    assert_eq!(Some(code), bundled_shader("sepia"));
    assert_eq!(
        std::fs::read_to_string(collision).unwrap(),
        "A project shader"
    );
    assert_eq!(app.shaders.parameters[0].name, "intensity");
    assert!(app.editor.undo());
    assert_eq!(app.editor.document().as_json(), &original);
    assert!(app.editor.redo());
    app.refresh_shaders();

    app.add_shader();
    assert_eq!(app.shaders.effects[1].shader, "/phistudio-sepia-1.glsl");
    assert_eq!(shader_sources(app.editor.document()).unwrap(), sepia);
    let mut posterize = app.shaders.source["effects"][1].clone();
    posterize["shader"] = json!("posterize");
    assert!(app.shader_command(ShaderAction::Update {
        index: 1,
        effect: posterize
    }));
    app.refresh_shaders();
    assert_eq!(app.shaders.effects[1].shader, "/phistudio-posterize.glsl");
    assert!(
        app.shaders
            .parameters
            .iter()
            .any(|p| p.name == "colorLevels")
    );
    assert!(app.editor.undo());
    assert_eq!(shader_sources(app.editor.document()).unwrap(), sepia);
}

#[test]
fn rainbow_preset_is_saved_as_an_embedded_shader_source() {
    let mut app = app();
    let before = app.editor.document().as_json().clone();
    app.shaders.preset = PRESETS.iter().position(|name| *name == "rainbow").unwrap();
    app.add_shader();

    assert_eq!(app.shaders.effects[0].shader, "/phistudio-rainbow.glsl");
    let sources = shader_sources(app.editor.document()).unwrap();
    assert_eq!(
        sources["phistudio-rainbow.glsl"].as_str(),
        bundled_shader("rainbow")
    );
    assert!(app.editor.undo());
    assert_eq!(app.editor.document().as_json(), &before);
}

#[test]
fn narrow_toolbar_scrolls_to_grid_and_expands_on_resize() {
    let mut app = app();
    let ctx = egui::Context::default();
    let size = vec2(440., 430.);
    for _ in 0..4 {
        frame(&mut app, &ctx, size, vec![]);
    }
    let out = frame(&mut app, &ctx, size, vec![]);
    let select = text_position(&out, "Select");
    let strip = crate::scroll::at(&ctx, select).unwrap();
    assert_eq!(strip.axis, 0);
    assert!(crate::scroll::move_by(&ctx, strip, -strip.max_offset));
    for _ in 0..3 {
        frame(&mut app, &ctx, size, vec![]);
    }
    let out = frame(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, text_position(&out, "Grid"));
    assert!(app.windows.grid);
    app.windows.grid = false;
    let size = vec2(1300., 730.);
    for _ in 0..3 {
        frame(&mut app, &ctx, size, vec![]);
    }
    let out = frame(&mut app, &ctx, size, vec![]);
    assert!(text_position(&out, "Grid").y > size.y - 70.);
}

#[test]
fn invalid_draft_blocks_apply_and_workspace_switch_until_explicit_discard() {
    let mut app = app();
    app.add_shader();
    let revision = app.editor.revision();
    app.shaders.draft.as_mut().unwrap().start = "unfinished".into();
    app.change_grid_mode(RightMode::NoiseFields);
    assert!(app.modal_open());
    app.resolve_inspector(true);
    assert!(app.error.is_some() && app.inspector_dirty());
    assert!(app.advanced.right_mode == RightMode::Shaders);
    app.change_grid_mode(RightMode::NoiseFields);
    app.resolve_inspector(false);
    assert!(app.advanced.right_mode == RightMode::NoiseFields);
    assert!(app.error.is_none());
    assert_eq!(app.editor.revision(), revision);
}

#[test]
fn dock_and_window_share_the_same_dirty_footer_and_undo_step() {
    use crate::workbench::Panel;
    let mut app = app();
    let ctx = egui::Context::default();
    let size = vec2(1080., 640.);
    app.add_shader();
    app.open_panel(Panel::Properties);
    let original = app.editor.document().as_json().clone();
    let count = app.editor.history_rows().len();
    app.shaders.draft.as_mut().unwrap().raw["global"] = json!(true);
    for floating in [false, true, false] {
        if floating {
            app.windows.floating_properties = true;
        } else {
            app.open_panel(Panel::Properties);
        }
        for _ in 0..4 {
            frame(&mut app, &ctx, size, vec![]);
        }
        let out = frame(&mut app, &ctx, size, vec![]);
        assert!(text_position(&out, "Unapplied changes").y < size.y);
        assert!(app.inspector_dirty() && !app.modal_open());
        assert_eq!(app.editor.document().as_json(), &original);
    }
    let out = frame(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, text_position(&out, "Apply effect"));
    assert!(!app.inspector_dirty());
    assert_eq!(app.editor.history_rows().len(), count + 1);
    app.history_step(false);
    assert_eq!(app.editor.document().as_json(), &original);
}

#[test]
fn fx_tempo_draft_resets_without_history_and_applies_once() {
    use crate::workbench::Panel;
    let mut app = app();
    let ctx = egui::Context::default();
    let size = vec2(1100., 700.);
    app.open_panel(Panel::Properties);
    app.shader_navigate(ShaderPage::Tempo, None);
    for _ in 0..4 {
        frame(&mut app, &ctx, size, vec![]);
    }
    let original = app.editor.document().as_json().clone();
    assert!(!app.inspector_dirty());
    app.shaders.tempo_rows.as_mut().unwrap()[0].bpm = 155.;
    let out = frame(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, text_position(&out, "Reset edits"));
    assert!(!app.inspector_dirty());
    assert_eq!(app.editor.document().as_json(), &original);
    for _ in 0..3 {
        frame(&mut app, &ctx, size, vec![]);
    }
    app.shaders.tempo_rows.as_mut().unwrap()[0].bpm = 155.;
    app.shader_back();
    assert!(app.modal_open());
    app.resolve_inspector(true);
    assert_eq!(app.grid_bpm(), 155.);
    app.history_step(false);
    assert_eq!(app.editor.document().as_json(), &original);
}

#[test]
fn save_close_and_switch_protect_the_shader_draft() {
    let mut app = app();
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.json");
    let b = dir.path().join("b.json");
    phistudio_core::save_chart(&ChartDocument::empty("Next", 120.).unwrap(), &b).unwrap();
    app.add_shader();
    app.save(a.clone());
    app.open_panel(crate::workbench::Panel::Properties);
    let original = app.shaders.draft.as_ref().unwrap().raw["global"]
        .as_bool()
        .unwrap_or(false);
    app.shaders.draft.as_mut().unwrap().raw["global"] = json!(!original);
    assert!(app.inspector_dirty() && !app.editor.is_dirty());
    app.save_action();
    assert!(app.modal_open());
    app.resolve_inspector(false);
    assert!(app.inspector_dirty() && !app.editor.is_dirty());
    let saved = phistudio_core::load_chart(&a).unwrap();
    app.request_close();
    assert!(app.modal_open() && !app.close_requested);
    app.back();
    app.shaders.draft.as_mut().unwrap().start = "broken".into();
    app.open_projects();
    app.resolve_inspector(true);
    assert!(!app.show_projects && app.error.is_some() && app.inspector_dirty());
    assert_eq!(app.file.as_ref(), Some(&a));
    app.shaders.draft.as_mut().unwrap().start = app.shaders.effects[0].start.to_string();
    app.save_action();
    app.resolve_inspector(true);
    assert!(!app.unsaved_edits(), "{:?}", app.error);
    let reopened = phistudio_core::load_chart(&a).unwrap();
    assert_ne!(saved.as_json(), reopened.as_json());
    assert_eq!(app.editor.document().as_json(), reopened.as_json());
    app.shaders.draft.as_mut().unwrap().raw["global"] = json!(original);
    app.open_created_project(phistudio_core::ProjectLocation {
        chart: b.clone(),
        assets: None,
    });
    assert_eq!(app.file, Some(a));
    assert!(app.modal_open() && app.inspector_dirty());
    app.resolve_inspector(false);
    assert_eq!(app.file, Some(b));
}

#[test]
fn panning_either_grid_keeps_the_shader_draft_until_leaving() {
    let mut app = app();
    app.add_shader();
    app.open_panel(crate::workbench::Panel::Properties);
    let revision = app.editor.revision();
    app.shaders.draft.as_mut().unwrap().start = "unfinished".into();
    let area = Rect::from_min_max(pos2(0., 80.), pos2(900., 700.));
    for keys in [false, true] {
        let grid = crate::grid_input::geometry(area, &app);
        let p = if keys {
            grid.event_rect.center()
        } else {
            grid.rect.center()
        };
        let before = app.transport.beat;
        let events = [pointer(p, true), pointer(p + vec2(0., 40.), false)];
        crate::grid_input::handle(&mut app, &events, grid, area, |_| true, false);
        assert!(app.transport.beat > before);
        assert!(app.inspector_dirty() && !app.modal_open());
    }
    app.options.warn_event_drafts = false;
    app.panel_back();
    assert!(!app.inspector_dirty() && !app.modal_open());
    assert_eq!(app.editor.revision(), revision);
}
