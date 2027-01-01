use super::*;

#[test]
fn the_last_scrolled_project_accepts_every_more_menu_action_by_touch() {
    let _language = crate::i18n::Scope::enter(phistudio_core::Language::Russian);
    let ctx = egui::Context::default();
    ctx.set_global_style(crate::theme::style());
    ctx.set_fonts(crate::fonts::definitions());
    let mut app = Workbench::new(ChartDocument::empty("Projects", 120.).unwrap(), None);
    app.options.language = phistudio_core::Language::Russian;
    let last = PathBuf::from("project-9");
    app.show_projects = true;
    app.library = Some(phistudio_core::ProjectLibrary {
        projects: (0..10)
            .map(|index| phistudio_core::ProjectSummary {
                workspace: PathBuf::from(format!("project-{index}")),
                name: format!("Project {index}"),
                source_name: String::new(),
                notes: 0,
                events: Some(0),
                edit_time_ms: 0,
                last_opened_ms: 0,
                cover: None,
            })
            .collect(),
        issues: vec![],
    });
    let size = egui::vec2(873., 393.);
    let draw = |app: &mut Workbench| {
        crate::gui::run_headless(
            ctx.clone(),
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            },
            |ctx| app.ui(ctx, false),
        )
    };
    let text_pos = |out: &egui::FullOutput, label| {
        let label = crate::i18n::tr(label);
        out.shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text == label => {
                    let point = text.pos + text.galley.size() * 0.5;
                    shape.clip_rect.contains(point).then_some(point)
                }
                _ => None,
            })
            .max_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap_or_else(|| panic!("Missing {label}"))
    };
    let mut router = crate::touch::TouchRouter::default();
    let mut time = 1.;
    let mut tap = |app: &mut Workbench, pos| {
        for phase in [egui::TouchPhase::Start, egui::TouchPhase::End] {
            let (events, canceled) = router.event_with_context(&ctx, phase, 1, pos, time);
            frame(app, &ctx, size, events, canceled);
            time += 0.1;
        }
        time += 0.5;
    };
    draw(&mut app);
    let zone = crate::scroll::at(&ctx, egui::pos2(size.x * 0.5, size.y * 0.7)).unwrap();
    assert!(crate::scroll::move_by(&ctx, zone, -zone.max_offset));
    for action in ["Export…", "Rename / duplicate…", "Versions…", "Delete"] {
        let out = draw(&mut app);
        let more = text_pos(&out, "More…");
        assert!(more.y > size.y - 100.);
        tap(&mut app, more);
        draw(&mut app);
        let item = text_pos(&draw(&mut app), action);
        tap(&mut app, item);
        match action {
            "Export…" => assert!(matches!(
                app.files.request.take(),
                Some(crate::files::FileRequest::ExportProject(path)) if path == last
            )),
            "Rename / duplicate…" => assert_eq!(
                app.workspace.view.take(),
                Some(crate::workspace_ui::View::Project(last.clone()))
            ),
            "Delete" => {
                assert_eq!(
                    app.files.delete_project.take(),
                    Some((last.clone(), "Project 9".into()))
                );
                assert!(app.files.request.is_none());
            }
            _ => {
                assert_eq!(
                    app.workspace.view.take(),
                    Some(crate::workspace_ui::View::Versions(last.clone()))
                );
                assert!(matches!(
                    app.files.request.take(),
                    Some(crate::files::FileRequest::Workspace(_))
                ));
            }
        }
    }
}

#[test]
fn note_viewport_index_reuses_cursor_frames_and_tracks_edit_undo_and_document_changes() {
    let mut app = Workbench::new(ChartDocument::empty("Indexed notes", 120.).unwrap(), None);
    app.execute(Command::AddNote {
        line: 0,
        note: Note {
            start_time: Beat::new(2, 0, 1).unwrap(),
            end_time: Beat::new(2, 0, 1).unwrap(),
            ..Note::default()
        },
    });
    let cached = app.notes();
    assert_eq!(app.note_candidates(1., 3.), vec![0]);
    app.transport.beat = 500.;
    assert!(app.note_candidates(499., 501.).is_empty());
    assert!(std::sync::Arc::ptr_eq(&cached, &app.notes()));
    app.execute(Command::AddNote {
        line: 0,
        note: Note {
            start_time: Beat::new(500, 0, 1).unwrap(),
            end_time: Beat::new(500, 0, 1).unwrap(),
            ..Note::default()
        },
    });
    assert_eq!(app.note_candidates(499., 501.), vec![1]);
    app.history_step(false);
    assert!(app.note_candidates(499., 501.).is_empty());
    app.history_step(true);
    assert_eq!(app.note_candidates(499., 501.), vec![1]);
    app.replace_document(ChartDocument::empty("Empty", 120.).unwrap(), None, None);
    assert!(app.note_candidates(-1., 1000.).is_empty());
}

#[test]
fn undo_active_line_creation_returns_to_an_existing_line() {
    let mut app = Workbench::new(ChartDocument::empty("Test", 120.).unwrap(), None);
    app.execute(Command::AddLine { name: "New".into() });
    app.line = 1;
    frame(
        &mut app,
        &egui::Context::default(),
        Vec2::new(1280., 800.),
        shortcut(
            egui::Key::Z,
            egui::Modifiers::CTRL | egui::Modifiers::COMMAND,
        ),
        false,
    );
    assert_eq!(app.editor.document().line_count(), 1);
    assert_eq!(app.line, 0);
}

#[test]
fn open_shortcut_is_for_packages_and_save_uses_the_project_library() {
    let mut app = Workbench::new(
        ChartDocument::empty("Package workflow", 120.).unwrap(),
        None,
    );
    app.managed_storage = true;
    frame(
        &mut app,
        &egui::Context::default(),
        Vec2::new(873., 393.),
        shortcut(egui::Key::O, egui::Modifiers::COMMAND),
        false,
    );
    assert!(app.files.package_dialog);
    assert!(app.files.path_input.is_empty());
    app.files.package_dialog = false;
    app.save_action();
    assert!(matches!(
        app.files.request,
        Some(crate::files::FileRequest::SaveWorkspace)
    ));
    assert!(!app.files.package_dialog);
}

#[test]
fn recovery_prompt_blocks_editing_and_restores_an_unsaved_document_with_its_location() {
    let mut app = Workbench::new(ChartDocument::empty("Saved", 120.).unwrap(), None);
    let mut recovered = Editor::new(ChartDocument::empty("Recovered", 150.).unwrap());
    recovered
        .execute(Command::AddNote {
            line: 0,
            note: Note::default(),
        })
        .unwrap();
    let expected = recovered.document().as_json().clone();
    let location = phistudio_core::ProjectLocation {
        chart: PathBuf::from("/private/projects/example/chart.json"),
        assets: Some(PathBuf::from("/private/projects/example/assets")),
    };
    app.managed_storage = true;
    app.timeline.tool = Tool::Place(NoteKind::Tap);
    app.files.recovery = Some(phistudio_core::RecoverySnapshot {
        document: recovered.document().clone(),
        location: Some(location.clone()),
        beat: 12.25,
        line: 0,
    });
    let ctx = egui::Context::default();
    let size = Vec2::new(873., 393.);
    frame(&mut app, &ctx, size, vec![], false);
    frame(
        &mut app,
        &ctx,
        size,
        shortcut(egui::Key::Space, egui::Modifiers::NONE),
        false,
    );
    let pos = app.timeline.area.left_top() + egui::vec2(50., 50.);
    frame(
        &mut app,
        &ctx,
        size,
        vec![pointer(pos, true), pointer(pos, false)],
        false,
    );
    assert_eq!(app.editor.document().note_count(), 0);
    assert!(!app.transport.playing);
    app.restore_recovery();
    assert!(app.files.recovery.is_none());
    assert_eq!(app.editor.document().as_json(), &expected);
    assert!(app.editor.is_dirty());
    assert!(!app.editor.can_undo());
    assert_eq!(app.file, Some(location.chart));
    assert_eq!(app.asset_root(), location.assets.as_deref());
    assert_eq!(app.transport.beat, 12.25);
    assert!(app.managed_storage);
}

#[test]
fn a_project_browser_blocks_shortcuts_without_discarding_the_current_history() {
    let mut app = Workbench::new(ChartDocument::empty("Current", 120.).unwrap(), None);
    app.execute(Command::AddNote {
        line: 0,
        note: Note::default(),
    });
    app.library = Some(phistudio_core::ProjectLibrary::default());
    app.show_projects = true;
    let ctx = egui::Context::default();
    frame(
        &mut app,
        &ctx,
        Vec2::new(600., 320.),
        shortcut(egui::Key::Z, egui::Modifiers::COMMAND),
        false,
    );
    assert_eq!(app.editor.document().note_count(), 1);
    assert!(app.editor.is_dirty());
    app.show_projects = false;
    frame(
        &mut app,
        &ctx,
        Vec2::new(600., 320.),
        shortcut(egui::Key::Z, egui::Modifiers::COMMAND),
        false,
    );
    assert_eq!(app.editor.document().note_count(), 0);
}

#[test]
fn clicking_the_current_project_closes_the_browser_and_keeps_unsaved_state() {
    let root = tempfile::tempdir().unwrap();
    let document = ChartDocument::empty("Current project fixture", 120.).unwrap();
    let location = phistudio_core::create_project(root.path(), &document).unwrap();
    let mut app = Workbench::new(document, Some(location.chart));
    app.library = Some(phistudio_core::list_projects(root.path()).unwrap());
    app.execute(Command::AddNote {
        line: 0,
        note: Note::default(),
    });
    app.show_projects = true;
    app.transport.beat = 3.5;
    let session = app.session;
    let revision = app.editor.revision();
    let ctx = egui::Context::default();
    let size = Vec2::new(700., 420.);
    let output = crate::gui::run_headless(
        ctx.clone(),
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        },
        |ctx| app.ui(ctx, false),
    );
    let row = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text)
                if text.galley.job.text.starts_with("Current project fixture") =>
            {
                Some(text.pos + text.galley.size() * 0.5)
            }
            _ => None,
        })
        .unwrap();
    frame(
        &mut app,
        &ctx,
        size,
        vec![egui::Event::PointerMoved(row), pointer(row, true)],
        false,
    );
    frame(&mut app, &ctx, size, vec![pointer(row, false)], false);
    assert!(!app.show_projects);
    assert!(app.files.request.is_none());
    assert_eq!(app.session, session);
    assert_eq!(app.editor.revision(), revision);
    assert_eq!(app.transport.beat, 3.5);
    assert!(app.editor.is_dirty() && app.editor.can_undo());
}

#[test]
fn saving_a_managed_project_keeps_its_private_location() {
    let root = tempfile::tempdir().unwrap();
    let saved = ChartDocument::empty("Saved project", 120.).unwrap();
    let location = phistudio_core::create_project(root.path(), &saved).unwrap();
    let mut app = Workbench::new(saved, Some(location.chart.clone()));
    app.asset_directory = location.assets.clone();
    app.managed_storage = true;
    app.execute(Command::AddNote {
        line: 0,
        note: Note::default(),
    });
    app.save_action();
    assert_eq!(app.file, Some(location.chart.clone()));
    assert_eq!(app.asset_root(), location.assets.as_deref());
    assert!(!app.editor.is_dirty());
    assert_eq!(
        load_chart(&location.chart).unwrap().as_json(),
        app.editor.document().as_json()
    );
}

#[test]
fn opening_another_document_keeps_grid_layout_and_audio_preferences() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Workbench::new(ChartDocument::empty("First", 120.).unwrap(), None);
    app.timeline.lanes = 21;
    app.timeline.division = 12;
    app.timeline.zoom = 140.;
    app.transport.music_volume = 0.3;
    app.transport.hitsound_volume = 0.6;
    app.windows.sidebar = false;
    let expected = app.preferences();
    let path = root.path().join("second.json");
    phistudio_core::save_chart(&ChartDocument::empty("Second", 170.).unwrap(), &path).unwrap();
    app.open(path);
    assert_eq!(app.preferences(), expected);
}

#[test]
fn back_closes_advanced_forms_and_shortcut_capture_before_requesting_exit() {
    let mut app = Workbench::new(ChartDocument::empty("Back", 120.).unwrap(), None);
    let raw = app.editor.document().as_json().clone();
    app.open_chart_properties();
    app.back();
    assert!(app.advanced.metadata.is_none());
    app.advanced.history = true;
    app.back();
    assert!(!app.advanced.history);
    app.advanced.shortcuts_window = true;
    app.advanced.shortcut_capture = Some("Space".into());
    app.back();
    assert!(app.advanced.shortcut_capture.is_none());
    assert!(app.advanced.shortcuts_window);
    app.back();
    assert!(!app.advanced.shortcuts_window);
    assert!(!app.close_requested);
    assert_eq!(app.editor.document().as_json(), &raw);
}

#[test]
fn skin_library_and_selected_skin_survive_switching_chart_documents() {
    let mut app = Workbench::new(ChartDocument::empty("First", 120.).unwrap(), None);
    app.options.skin = Some("skin-fixture".into());
    app.skins.loaded = true;
    app.skins.root = Some("/private/skins".into());
    app.skins.entries.push(phistudio_core::skins::SkinEntry {
        id: "skin-fixture".into(),
        name: "Custom".into(),
        author: "Author".into(),
        description: String::new(),
        assets: "/private/skins/skin-fixture/assets".into(),
    });
    app.options.theme.colors[6] = [200, 80, 240, 255];
    app.replace_document(ChartDocument::empty("Second", 150.).unwrap(), None, None);
    assert!(app.skins.loaded);
    assert_eq!(app.skins.entries[0].id, "skin-fixture");
    assert_eq!(app.options.skin.as_deref(), Some("skin-fixture"));
    assert_eq!(app.options.theme.colors[6], [200, 80, 240, 255]);
}

#[test]
fn project_search_matches_title_and_source_then_clears_without_opening_a_chart() {
    let mut app = Workbench::new(ChartDocument::empty("Search", 120.).unwrap(), None);
    app.show_projects = true;
    app.library = Some(phistudio_core::ProjectLibrary {
        projects: (0..12)
            .map(|i| phistudio_core::ProjectSummary {
                workspace: format!("chart-{i}").into(),
                name: format!("Track #{i}"),
                source_name: if i == 4 {
                    "Special.zip".into()
                } else {
                    "Demo.pez".into()
                },
                notes: 0,
                events: None,
                edit_time_ms: 0,
                last_opened_ms: 0,
                cover: None,
            })
            .collect(),
        issues: vec![],
    });
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::fonts::definitions());
    let size = egui::vec2(745., 335.);
    let draw = |app: &mut Workbench, events| {
        crate::gui::run_headless(
            ctx.clone(),
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |ctx| app.ui(ctx, false),
        )
        .shapes
        .into_iter()
        .filter_map(|s| {
            let egui::Shape::Text(t) = s.shape else {
                return None;
            };
            let center = t.pos + t.galley.size() * 0.5;
            s.clip_rect
                .contains(center)
                .then(|| (t.galley.job.text.clone(), center))
        })
        .collect::<Vec<_>>()
    };
    let click = |app: &mut Workbench, p| {
        draw(app, vec![egui::Event::PointerMoved(p), pointer(p, true)]);
        draw(app, vec![pointer(p, false)]);
    };
    draw(&mut app, vec![]);
    let zone = crate::scroll::at(&ctx, egui::pos2(200., 190.)).unwrap();
    crate::scroll::move_by(&ctx, zone, -zone.max_offset);
    let labels = draw(&mut app, vec![]);
    let search = labels
        .iter()
        .find(|(t, _)| t == "Search projects…")
        .unwrap()
        .1;
    click(&mut app, search);
    draw(
        &mut app,
        vec![egui::Event::Text("TRACK  Special.ZIP".into())],
    );
    let filtered = draw(&mut app, vec![]);
    assert!(filtered.iter().any(|(t, _)| t == "Track #4"));
    assert_eq!(filtered.iter().filter(|(t, _)| t == "More…").count(), 1);
    assert!(!filtered.iter().any(|(t, _)| t == "Delete"));
    draw(&mut app, vec![egui::Event::Text("x".into())]);
    let empty = draw(&mut app, vec![]);
    assert!(empty.iter().any(|(t, _)| t == "No matching projects"));
    let clear = empty
        .iter()
        .filter(|(t, _)| t == "×")
        .map(|(_, p)| *p)
        .min_by(|a, b| a.x.total_cmp(&b.x))
        .unwrap();
    click(&mut app, clear);
    assert!(draw(&mut app, vec![]).iter().any(|(t, _)| t == "Track #0"));
    assert!(app.show_projects && app.files.request.is_none());
    assert!(!app.editor.is_dirty());
}
