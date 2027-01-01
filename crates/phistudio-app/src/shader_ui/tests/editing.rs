use super::*;

#[test]
fn edit_paste_moves_shader_intervals_and_uniform_keys_to_the_fx_cursor() {
    let mut app = app();
    assert!(app.shader_command(ShaderAction::Tempo(json!(60.))));
    app.refresh_shaders();
    app.set_grid_beat(2.);
    app.add_shader();
    app.shaders.draft.as_mut().unwrap().raw["vars"]["power"] = json!([
        {"startTime":[3,0,1],"endTime":[4,0,1],"start":0.2,"end":0.8,"easingType":2,"custom":"keep"}
    ]);
    assert!(app.apply_shader_draft());
    app.set_grid_beat(8.);
    app.add_shader();
    let original = app.editor.document().as_json().clone();

    // Both the Edit button and Ctrl+V use the same FX grid cursor.
    let ctx = egui::Context::default();
    let size = vec2(900., 640.);
    app.select_shader(0);
    app.shader_key(egui::Key::C, egui::Modifiers::COMMAND);
    app.set_grid_beat(12.5);
    assert_eq!(app.transport.beat, 25.);
    app.windows.edit = true;
    for _ in 0..3 {
        frame(&mut app, &ctx, size, vec![]);
    }
    let output = frame(&mut app, &ctx, size, vec![]);
    click(
        &mut app,
        &ctx,
        size,
        text_position(&output, "Paste at cursor"),
    );
    let effect = &app.editor.document().as_json()[EXTRA_KEY]["effects"][2];
    assert_eq!(effect["start"], json!([12, 1, 2]));
    assert_eq!(effect["end"], json!([16, 1, 2]));
    assert_eq!(effect["vars"]["power"][0]["startTime"], json!([13, 1, 2]));
    assert_eq!(effect["vars"]["power"][0]["custom"], "keep");
    app.history_step(false);
    assert_eq!(app.editor.document().as_json(), &original);

    app.refresh_shaders();
    app.shaders.selection = [grid::Item::new(None, 0), grid::Item::new(None, 1)].into();
    app.shader_key(egui::Key::C, egui::Modifiers::COMMAND);
    app.set_grid_beat(20.);
    app.shader_key(egui::Key::V, egui::Modifiers::COMMAND);
    let effects = &app.editor.document().as_json()[EXTRA_KEY]["effects"];
    assert_eq!(effects[2]["start"], json!([20, 0, 1]));
    assert_eq!(
        effects[2]["vars"]["power"][0]["startTime"],
        json!([21, 0, 1])
    );
    assert_eq!(effects[3]["start"], json!([26, 0, 1]));
    app.history_step(false);
    assert_eq!(app.editor.document().as_json(), &original);

    app.select_shader(0);
    app.shaders.track = Some("power".into());
    app.shaders.page = ShaderPage::Animation;
    app.shaders.animation = app
        .shaders
        .draft
        .as_ref()
        .and_then(|d| animation_draft(&d.raw, "power", 0));
    app.shader_key(egui::Key::C, egui::Modifiers::COMMAND);
    app.set_grid_beat(5.);
    app.shader_key(egui::Key::V, egui::Modifiers::COMMAND);
    let key = &app.editor.document().as_json()[EXTRA_KEY]["effects"][0]["vars"]["power"][1];
    assert_eq!(key["startTime"], json!([5, 0, 1]));
    assert_eq!(key["endTime"], json!([6, 0, 1]));
    assert_eq!(key["custom"], "keep");
    app.history_step(false);
    assert_eq!(app.editor.document().as_json(), &original);
}

#[test]
fn selection_and_inspection_do_not_materialize_override_or_dirty_history() {
    let root = tempfile::tempdir().unwrap();
    let extra = json!({"bpm":120,"effects":[{"shader":"grayscale","start":[0,0,4],"end":[4,0,7],"unknown":"retained"}]});
    std::fs::write(root.path().join("extra.json"), extra.to_string()).unwrap();
    let mut app = Workbench::new(
        ChartDocument::empty("Imported", 120.).unwrap(),
        Some(root.path().join("chart.json")),
    );
    app.advanced.right_mode = RightMode::Shaders;
    app.set_tool(crate::workbench::Tool::Select);
    app.refresh_shaders();
    app.select_shader(0);
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&mut app, &ctx, vec2(873., 393.), vec![]);
    }
    assert!(app.apply_shader_draft());
    assert!(!app.editor.is_dirty());
    assert!(app.editor.document().as_json().get(EXTRA_KEY).is_none());
}

#[test]
fn source_edit_is_atomic_and_hidden_note_shortcuts_cannot_edit_chart() {
    let mut app = app();
    let notes = app.editor.document().as_json()["judgeLineList"].clone();
    app.new_shader_code(TEMPLATE.into());
    assert!(app.save_shader_code());
    assert!(app.shaders.effects.is_empty());
    app.add_shader();
    app.refresh_shaders();
    assert_eq!(app.shaders.effects.len(), 1);
    assert_eq!(app.editor.history_rows().len(), 2);
    app.select_shader(0);
    assert!(app.shaders.parameters.iter().any(|p| p.name == "amount"));
    app.shader_key(egui::Key::D, egui::Modifiers::COMMAND);
    app.refresh_shaders();
    assert_eq!(app.shaders.effects.len(), 2);
    app.shader_key(egui::Key::Delete, egui::Modifiers::NONE);
    app.refresh_shaders();
    assert_eq!(app.shaders.effects.len(), 1);
    assert_eq!(app.editor.document().as_json()["judgeLineList"], notes);
    app.history_step(false);
    app.history_step(false);
    app.history_step(false);
    app.history_step(false);
    assert!(!app.editor.is_dirty());
    assert!(app.editor.document().as_json().get(SOURCES_KEY).is_none());
}

#[test]
fn pending_effect_values_save_and_invalid_interval_is_not_committed() {
    let mut app = app();
    app.add_shader();
    let saved = app.editor.document().as_json().clone();
    app.shaders.draft.as_mut().unwrap().end = "-1".into();
    assert!(!app.apply_shader_draft());
    assert_eq!(app.editor.document().as_json(), &saved);
    app.shaders.draft.as_mut().unwrap().end = "8".into();
    assert!(app.apply_shader_draft());
    assert_eq!(
        app.editor.document().as_json()[EXTRA_KEY]["effects"][0]["end"],
        json!([8, 0, 1])
    );
    app.history_step(false);
    assert_eq!(app.editor.document().as_json(), &saved);
}

#[test]
fn interval_drag_commits_once_without_applying_pending_uniform_changes() {
    let mut app = app();
    let ctx = egui::Context::default();
    let size = vec2(1194., 834.);
    app.add_shader();
    app.open_panel(crate::workbench::Panel::Properties);
    for _ in 0..3 {
        frame(&mut app, &ctx, size, vec![]);
    }
    app.shaders.draft.as_mut().unwrap().raw["vars"]["power"] = json!(0.25);
    frame(&mut app, &ctx, size, vec![]);
    let grid = crate::grid_input::geometry(app.timeline.area, &app);
    let pos = pos2(effect_x(&app, grid, 0), grid.y(2.));
    click(&mut app, &ctx, size, pos);
    assert!(!app.modal_open() && app.inspector_dirty());
    assert!(app.panel_back());
    assert!(app.modal_open() && app.inspector_dirty());
    app.resolve_inspector(false);
    for _ in 0..3 {
        frame(&mut app, &ctx, size, vec![]);
    }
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
        vec![egui::Event::PointerMoved(pos - vec2(0., 48.))],
    );
    let count = app.editor.history_rows().len();
    frame(
        &mut app,
        &ctx,
        size,
        vec![pointer(pos - vec2(0., 96.), false)],
    );
    assert_eq!(app.editor.history_rows().len(), count + 1);
    assert_eq!(app.shaders.effects[0].start, Beat::ONE);
    assert!(!app.shaders.effects[0].vars.contains_key("power"));
    app.history_step(false);
    app.refresh_shaders();
    assert_eq!(app.shaders.effects[0].start, Beat::ZERO);
    assert!(!app.shaders.effects[0].vars.contains_key("power"));
}

#[test]
fn shader_vertical_resize_and_erase_are_single_reversible_gestures() {
    let mut app = app();
    app.add_shader();
    let original = app.editor.document().as_json().clone();
    let grid =
        crate::grid_input::geometry(Rect::from_min_max(pos2(0., 80.), pos2(900., 700.)), &app);
    let x = effect_x(&app, grid, 0);
    let start = pos2(x, grid.y(4.));
    let end = pos2(x, grid.y(5.));
    let count = app.editor.history_rows().len();
    crate::grid_input::handle(
        &mut app,
        &[
            pointer(start, true),
            egui::Event::PointerMoved(end),
            pointer(end, false),
        ],
        grid,
        grid.full_rect(),
        |_| true,
        false,
    );
    app.refresh_shaders();
    assert_eq!(app.shaders.effects[0].end, Beat::new(5, 0, 1).unwrap());
    assert_eq!(app.editor.history_rows().len(), count + 1);
    app.history_step(false);
    app.refresh_shaders();
    assert_eq!(app.editor.document().as_json(), &original);
    app.add_shader();
    app.shaders.draft.as_mut().unwrap().raw["phiStudioEditorX"] = json!(0.);
    assert!(app.apply_shader_draft());
    let erase_original = app.editor.document().as_json().clone();
    let count = app.editor.history_rows().len();
    app.set_tool(crate::workbench::Tool::Erase);
    let a = pos2(x, grid.y(2.));
    crate::grid_input::handle(
        &mut app,
        &[
            pointer(a, true),
            egui::Event::PointerMoved(a + vec2(0., 60.)),
            pointer(a, false),
        ],
        grid,
        grid.full_rect(),
        |_| true,
        false,
    );
    app.refresh_shaders();
    assert!(app.shaders.effects.is_empty());
    assert_eq!(app.editor.history_rows().len(), count + 1);
    app.history_step(false);
    assert_eq!(app.editor.document().as_json(), &erase_original);
}

#[test]
fn shader_rgba_uses_shared_palette_with_apply_cancel_and_undo() {
    let mut app = app();
    app.new_shader_code(TEMPLATE.replace(
        "uniform float amount;",
        "uniform vec4 tint; // %1,1,1,1%\nuniform float amount;",
    ));
    assert!(app.save_shader_code());
    assert!(app.shaders.effects.is_empty());
    app.add_shader();
    app.refresh_shaders();
    let before = app.editor.document().as_json().clone();
    let ctx = egui::Context::default();
    let size = vec2(873., 393.);
    app.open_shader_color("tint".into(), None, [30, 40, 50, 128]);
    for _ in 0..3 {
        frame(&mut app, &ctx, size, vec![]);
    }
    let out = frame(&mut app, &ctx, size, vec![]);
    let apply = text_position(&out, "Apply color");
    click(&mut app, &ctx, size, apply);
    assert!(app.palette.is_none());
    assert_eq!(app.editor.document().as_json(), &before);
    assert_eq!(
        app.shaders.draft.as_ref().unwrap().raw["vars"]["tint"],
        json!([30, 40, 50, 128])
    );
    app.open_shader_color("tint".into(), None, [255, 0, 0, 255]);
    assert!(app.close_color_picker());
    assert_eq!(
        app.shaders.draft.as_ref().unwrap().raw["vars"]["tint"],
        json!([30, 40, 50, 128])
    );
    assert!(app.apply_shader_draft());
    app.history_step(false);
    assert_eq!(app.editor.document().as_json(), &before);
}

#[test]
fn closing_properties_preserves_global_until_discard_and_apply_commits_it_once() {
    use crate::workbench::Panel;
    let mut app = app();
    app.add_shader();
    app.open_panel(Panel::Properties);
    let initial = app.editor.document().as_json().clone();
    let history = app.editor.history_rows().len();
    app.shaders.draft.as_mut().unwrap().raw["global"] = json!(true);
    app.shader_key(egui::Key::Space, egui::Modifiers::NONE);
    assert_eq!(app.editor.document().as_json(), &initial);
    app.panel_back();
    assert!(app.modal_open());
    app.back();
    assert!(!app.modal_open() && app.inspector_dirty());
    assert_eq!(app.windows.dock.current(), Some(Panel::Properties));
    app.panel_back();
    app.resolve_inspector(false);
    assert!(!app.inspector_dirty());
    app.open_panel(Panel::Properties);
    assert_eq!(
        app.shaders.draft.as_ref().unwrap().raw["global"],
        initial[EXTRA_KEY]["effects"][0]["global"]
    );
    assert_eq!(app.editor.history_rows().len(), history);
    app.shaders.draft.as_mut().unwrap().raw["global"] = json!(true);
    app.panel_back();
    assert!(app.modal_open());
    app.resolve_inspector(true);
    assert!(!app.inspector_dirty());
    app.open_panel(Panel::Properties);
    assert_eq!(app.shaders.draft.as_ref().unwrap().raw["global"], true);
    assert_eq!(app.editor.history_rows().len(), history + 1);
    app.history_step(false);
    assert_eq!(app.editor.document().as_json(), &initial);
}

#[test]
fn both_dedicated_inspectors_show_group_actions_and_return_home_on_clear() {
    for mode in [RightMode::Shaders, RightMode::NoiseFields] {
        let mut app = app();
        app.advanced.right_mode = mode;
        let ctx = egui::Context::default();
        let size = vec2(1194., 834.);
        if mode == RightMode::Shaders {
            app.add_shader();
            app.add_shader();
            assert!(app.shader_key(egui::Key::A, egui::Modifiers::COMMAND));
        } else {
            app.add_noise();
            app.add_noise();
            assert!(app.noise_key(egui::Key::A, egui::Modifiers::COMMAND));
        }
        let revision = app.editor.revision();
        for _ in 0..4 {
            frame(&mut app, &ctx, size, vec![]);
        }
        let out = frame(&mut app, &ctx, size, vec![]);
        text_position(&out, "Selection properties · 2");
        assert!(
            !out.shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Text(t)
            if matches!(t.galley.job.text.as_str(), "Apply effect" | "Apply field")))
        );
        click(&mut app, &ctx, size, text_position(&out, "Clear selection"));
        assert_eq!(app.windows.dock.current(), None);
        assert_eq!(app.editor.revision(), revision);
    }
}

#[test]
fn library_create_discard_apply_delete_and_undo_use_the_real_sidebar() {
    use crate::workbench::Panel;
    let mut app = app();
    let ctx = egui::Context::default();
    let size = vec2(1194., 834.);
    let press = |app: &mut Workbench, label: &str| {
        for _ in 0..3 {
            frame(app, &ctx, size, vec![]);
        }
        let out = frame(app, &ctx, size, vec![]);
        click(app, &ctx, size, text_position(&out, label));
    };
    let original = app.editor.document().as_json().clone();
    press(&mut app, "GLSL library");
    assert_eq!(app.windows.dock.current(), Some(Panel::ShaderLibrary));
    press(&mut app, "New GLSL");
    assert!(app.shaders.code.is_some());
    press(&mut app, "Close without applying");
    assert!(app.shaders.code.is_none());
    frame(&mut app, &ctx, size, vec![]);
    let center = crate::grid_input::geometry(app.timeline.area, &app)
        .rect
        .center();
    click(&mut app, &ctx, size, center);
    assert_eq!(app.editor.document().as_json(), &original);
    assert!(!app.editor.is_dirty());
    press(&mut app, "New GLSL");
    press(&mut app, "Apply source");
    assert_eq!(app.shaders.placement(), "/shaders/custom-1.glsl");
    assert_eq!(app.shaders.library.len(), 1);
    assert!(app.shaders.effects.is_empty());
    let saved = app.editor.document().as_json().clone();
    press(&mut app, "Delete");
    assert!(app.shaders.library.is_empty());
    assert_eq!(app.editor.document().as_json(), &original);
    app.history_step(false);
    app.refresh_shaders();
    assert_eq!(app.editor.document().as_json(), &saved);
    assert_eq!(app.shaders.library.len(), 1);
}

#[test]
fn shader_choices_deduplicate_references_and_new_sources_do_not_retarget_selection() {
    let mut app = app();
    app.new_shader_code(TEMPLATE.into());
    assert!(app.save_shader_code());
    app.add_shader();
    app.add_shader();
    let reference = "/shaders/custom-1.glsl";
    assert_eq!(app.shaders.library.len(), 1);
    assert_eq!(app.shaders.library[reference], 2);
    let before = app.editor.document().as_json()[EXTRA_KEY].clone();
    app.new_shader_code(TEMPLATE.into());
    app.back();
    assert!(app.shaders.code.is_none());
    app.select_shader(0);
    assert_eq!(app.shaders.library.len(), 1);
    app.new_shader_code(TEMPLATE.into());
    assert!(app.save_shader_code());
    assert_eq!(app.shaders.library.len(), 2);
    assert_eq!(app.shaders.selected, Some(0));
    assert_eq!(app.editor.document().as_json()[EXTRA_KEY], before);
    app.open_shader_source(reference);
    assert!(app.save_shader_code());
    assert_eq!(app.editor.document().as_json()[EXTRA_KEY], before);
}
