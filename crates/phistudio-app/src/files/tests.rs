use super::*;
#[test]
fn an_export_prepared_for_an_older_revision_is_discarded_before_a_destination_is_offered() {
    let document = phistudio_core::ChartDocument::empty("Export source", 120.).unwrap();
    let package =
        phistudio_core::prepare_project_export(&document, &Default::default(), None, None).unwrap();
    let path = package.path().to_owned();
    let mut app = Workbench::new(document, None);
    let version = app.plugin_version();
    app.editor
        .execute(phistudio_core::Command::AddNote {
            line: 0,
            note: Default::default(),
        })
        .unwrap();
    let mut files = FileManager::new(None);
    let (sender, receiver) = mpsc::channel();
    files.worker = Some(receiver);
    app.files.busy = true;
    assert!(
        sender
            .send(Ok(WorkerResult::Exported {
                package,
                version,
                content: phistudio_sdk::FileContent::Project,
            }))
            .is_ok()
    );
    files.update(&mut app);
    assert!(!app.files.busy);
    assert!(app.files.export_package.is_none());
    assert!(!path.exists());
    assert!(app.editor.is_dirty() && app.editor.can_undo());
}
#[test]
fn closing_a_loading_resource_query_leaves_editor_unblocked_and_ignores_late_results() {
    let mut app = Workbench::new(
        phistudio_core::ChartDocument::empty("Query", 120.).unwrap(),
        None,
    );
    let mut files = FileManager::new(None);
    let (sender, result) = mpsc::channel();
    app.workspace.view = Some(crate::workspace_ui::View::Resources);
    app.workspace.loading = true;
    files.query = Some(WorkspaceQuery {
        session: app.session,
        view: app.workspace.view.clone(),
        result,
    });
    files.update(&mut app);
    assert!(app.modal_open() && !app.files.busy);
    app.back();
    files.update(&mut app);
    assert!(!app.modal_open() && !app.files.busy && files.query.is_some());
    sender
        .send(Ok(crate::workspace_ui::WorkspaceResult::Resources {
            entries: vec![phistudio_core::resources::Resource {
                name: "late.png".into(),
                kind: phistudio_core::resources::ResourceKind::Image,
                bytes: 1,
                references: 0,
                saved_only: false,
            }],
            undo: None,
            changed: false,
        }))
        .unwrap();
    files.update(&mut app);
    assert!(!app.modal_open() && !app.files.busy && files.query.is_none());
    assert!(!app.workspace.loading && app.workspace.resources.is_empty());
}
fn media_fixture(root: &std::path::Path) -> phistudio_core::NewProjectMedia {
    let audio = root.join("audio.ogg");
    let illustration = root.join("art.png");
    std::fs::write(&audio, b"fixture audio").unwrap();
    std::fs::write(&illustration, b"fixture image").unwrap();
    phistudio_core::NewProjectMedia {
        audio,
        audio_name: "audio.ogg".into(),
        illustration,
        illustration_name: "art.png".into(),
    }
}
#[test]
fn package_import_rejects_a_loose_json_file_without_changing_the_project() {
    let root = tempfile::tempdir().unwrap();
    let chart = phistudio_core::ChartDocument::empty("Loose chart", 120.).unwrap();
    let input = root.path().join("loose.json");
    let bytes = chart.to_json().unwrap();
    std::fs::write(&input, &bytes).unwrap();
    let mut app = Workbench::new(
        phistudio_core::ChartDocument::empty("Current", 150.).unwrap(),
        None,
    );
    let original = app.editor.document().as_json().clone();
    let mut files = FileManager::new(Some(root.path().to_owned()));
    files.request(
        &mut app,
        FileRequest::ImportPath {
            path: input.clone(),
            name: "loose.json".into(),
        },
    );
    let result = files
        .worker
        .take()
        .unwrap()
        .recv_timeout(std::time::Duration::from_secs(3))
        .expect("Archive validation result");
    assert!(result.is_err());
    assert_eq!(std::fs::read_to_string(input).unwrap(), bytes);
    assert_eq!(app.editor.document().as_json(), &original);
    assert!(
        phistudio_core::list_projects(root.path())
            .unwrap()
            .projects
            .is_empty()
    );
}
#[test]
fn export_captures_unsaved_edits_without_saving_the_working_copy() {
    let root = tempfile::tempdir().unwrap();
    let document = phistudio_core::ChartDocument::empty("Saved", 120.).unwrap();
    let location = phistudio_core::create_project(root.path(), &document).unwrap();
    let mut app = Workbench::new(document, Some(location.chart.clone()));
    app.execute(phistudio_core::Command::AddNote {
        line: 0,
        note: phistudio_core::Note::default(),
    });
    let mut files = FileManager::new(Some(root.path().to_owned()));
    files.request(&mut app, FileRequest::ExportCurrent);
    let result = files
        .worker
        .take()
        .unwrap()
        .recv_timeout(std::time::Duration::from_secs(3))
        .unwrap()
        .unwrap();
    let WorkerResult::Exported { package, .. } = result else {
        panic!("Expected package snapshot");
    };
    let imported = phistudio_core::import_project(
        package.path(),
        &root.path().join("roundtrip"),
        &package.name,
        true,
    )
    .unwrap();
    let chart = &imported.charts[imported.suggested.unwrap()].path;
    assert_eq!(phistudio_core::load_chart(chart).unwrap().note_count(), 1);
    assert_eq!(
        phistudio_core::load_chart(&location.chart)
            .unwrap()
            .note_count(),
        0
    );
    assert!(app.editor.is_dirty());
    assert!(app.editor.can_undo());
}
#[test]
fn creating_another_chart_retains_dirty_history_until_the_switch_is_resolved() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Workbench::new(
        phistudio_core::ChartDocument::empty("Current", 120.).unwrap(),
        None,
    );
    app.execute(phistudio_core::Command::AddNote {
        line: 0,
        note: phistudio_core::Note::default(),
    });
    app.show_projects = true;
    let mut files = FileManager::new(Some(root.path().to_owned()));
    files.request(
        &mut app,
        FileRequest::CreateProject {
            document: phistudio_core::ChartDocument::empty("New", 170.).unwrap(),
            media: media_fixture(root.path()),
        },
    );
    let result = files
        .worker
        .take()
        .unwrap()
        .recv_timeout(std::time::Duration::from_secs(3))
        .unwrap()
        .unwrap();
    let WorkerResult::Created(location) = result else {
        panic!("Expected new project");
    };
    app.open_created_project(location.clone());
    assert!(!app.show_projects);
    assert_eq!(app.files.pending_open, Some(location.chart));
    assert_eq!(app.editor.document().name(), "Current");
    assert_eq!(app.editor.document().note_count(), 1);
    assert!(app.editor.is_dirty());
    assert!(app.editor.can_undo());
}
#[test]
fn deleting_an_active_project_clears_recovery_and_returns_to_projects() {
    let root = tempfile::tempdir().unwrap();
    let document = phistudio_core::ChartDocument::empty("Delete current", 120.).unwrap();
    let location = phistudio_core::create_project(root.path(), &document).unwrap();
    let workspace = location.assets.clone().unwrap();
    let mut app = Workbench::new(document, Some(location.chart.clone()));
    app.managed_storage = true;
    app.execute(phistudio_core::Command::AddNote {
        line: 0,
        note: phistudio_core::Note::default(),
    });
    let mut files = FileManager::new(Some(root.path().to_owned()));
    files.checkpoint(&app, false).unwrap();
    assert!(root.path().join("recovery/session.json").exists());
    files.request(
        &mut app,
        FileRequest::TrashProject {
            workspace: workspace.clone(),
            name: "Delete current".into(),
        },
    );
    let result = files
        .worker
        .take()
        .unwrap()
        .recv_timeout(std::time::Duration::from_secs(3))
        .unwrap()
        .unwrap();
    let WorkerResult::Deleted { trash, library, .. } = result else {
        panic!("Expected deletion");
    };
    app.project_deleted(trash, library);
    assert!(app.show_projects && app.file.is_none() && !app.editor.is_dirty());
    assert!(app.files.last_deleted.is_some());
    assert!(!workspace.exists());
    assert!(!root.path().join("recovery/session.json").exists());
}
#[test]
fn deleting_another_project_keeps_current_edits_and_recovery() {
    let root = tempfile::tempdir().unwrap();
    let document = phistudio_core::ChartDocument::empty("Current", 120.).unwrap();
    let location = phistudio_core::create_project(root.path(), &document).unwrap();
    let other = phistudio_core::create_project(
        root.path(),
        &phistudio_core::ChartDocument::empty("Other", 130.).unwrap(),
    )
    .unwrap();
    let mut app = Workbench::new(document, Some(location.chart));
    app.execute(phistudio_core::Command::AddNote {
        line: 0,
        note: phistudio_core::Note::default(),
    });
    let mut files = FileManager::new(Some(root.path().to_owned()));
    files.checkpoint(&app, false).unwrap();
    let recovery = root.path().join("recovery/session.json");
    let before = std::fs::read(&recovery).unwrap();
    files.request(
        &mut app,
        FileRequest::TrashProject {
            workspace: other.assets.unwrap(),
            name: "Other".into(),
        },
    );
    let result = files
        .worker
        .take()
        .unwrap()
        .recv_timeout(std::time::Duration::from_secs(3))
        .unwrap()
        .unwrap();
    let WorkerResult::Deleted { trash, library, .. } = result else {
        panic!("Expected deletion");
    };
    app.project_deleted(trash, library);
    assert!(app.editor.is_dirty());
    assert_eq!(app.editor.document().note_count(), 1);
    assert_eq!(std::fs::read(recovery).unwrap(), before);
}

#[test]
fn project_deletions_replace_the_undo_slot_only_after_success_and_purge_on_exit() {
    let root = tempfile::tempdir().unwrap();
    let document = phistudio_core::ChartDocument::empty("Project", 120.).unwrap();
    let first = phistudio_core::create_project(root.path(), &document)
        .unwrap()
        .assets
        .unwrap();
    let second = phistudio_core::create_project(root.path(), &document)
        .unwrap()
        .assets
        .unwrap();
    let mut app = Workbench::new(document, None);
    let mut files = FileManager::new(Some(root.path().to_owned()));
    let delete = |path: &std::path::Path| FileRequest::TrashProject {
        workspace: path.to_owned(),
        name: "Project".to_owned(),
    };
    let run = |files: &mut FileManager, app: &mut Workbench, request| {
        files.request(app, request);
        let result = files
            .worker
            .take()
            .unwrap()
            .recv_timeout(std::time::Duration::from_secs(3))
            .unwrap();
        let (sender, receiver) = mpsc::channel();
        assert!(sender.send(result).is_ok());
        files.worker = Some(receiver);
        files.update(app);
    };

    run(&mut files, &mut app, delete(&first));
    let first_slot = app.files.last_deleted.as_ref().unwrap().entry().to_owned();
    assert!(first_slot.join("project/chart.json").is_file());
    run(&mut files, &mut app, delete(&root.path().join("missing")));
    assert!(app.error.is_some() && first_slot.exists());
    assert_eq!(app.files.last_deleted.as_ref().unwrap().entry(), first_slot);

    run(&mut files, &mut app, delete(&second));
    assert!(!first_slot.exists());
    let undo = app.files.last_deleted.as_ref().unwrap().clone();
    assert!(undo.entry().join("project/chart.json").is_file());
    run(&mut files, &mut app, FileRequest::UndoDelete(undo));
    assert!(app.files.last_deleted.is_none());
    assert!(!first.exists() && second.join("chart.json").is_file());

    run(&mut files, &mut app, delete(&second));
    let last_slot = app.files.last_deleted.as_ref().unwrap().entry().to_owned();
    files.finish(&mut app).unwrap();
    assert!(app.files.last_deleted.is_none());
    assert!(!last_slot.exists());
}

#[test]
fn known_path_saves_pin_the_revision_and_ignore_results_from_other_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chart.json");
    let mut app = Workbench::new(
        phistudio_core::ChartDocument::empty("Chart", 120.).unwrap(),
        Some(path.clone()),
    );
    let mut files = FileManager::new(None);
    files.update(&mut app);
    let insert = |app: &mut Workbench| {
        app.execute(phistudio_core::Command::AddNote {
            line: 0,
            note: Default::default(),
        })
    };
    insert(&mut app);
    app.save_action();
    assert!(app.files.saving && app.editor.is_dirty() && !path.exists());
    insert(&mut app);
    let wait = |files: &mut FileManager, app: &mut Workbench| {
        let start = std::time::Instant::now();
        while app.files.saving {
            assert!(start.elapsed() < std::time::Duration::from_secs(10));
            files.update(app);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    };
    wait(&mut files, &mut app);
    assert_eq!(phistudio_core::load_chart(&path).unwrap().note_count(), 1);
    assert!(app.editor.is_dirty());
    app.save_action();
    wait(&mut files, &mut app);
    assert!(!app.editor.is_dirty());
    assert_eq!(phistudio_core::load_chart(&path).unwrap().note_count(), 2);
    insert(&mut app);
    app.save(dir.path().to_owned());
    wait(&mut files, &mut app);
    assert!(app.editor.is_dirty() && app.error.is_some());
    let saved = ChartSave::capture(&app, path).run();
    app.replace_document(
        phistudio_core::ChartDocument::empty("Next", 120.).unwrap(),
        None,
        None,
    );
    insert(&mut app);
    saved.finish(&mut app);
    assert!(app.file.is_none() && app.editor.is_dirty());
}

#[test]
fn undo_during_save_keeps_the_on_disk_state_as_the_history_checkpoint() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chart.json");
    let mut app = Workbench::new(
        phistudio_core::ChartDocument::empty("Chart", 120.).unwrap(),
        Some(path.clone()),
    );
    app.save(path.clone());
    app.execute(phistudio_core::Command::AddNote {
        line: 0,
        note: Default::default(),
    });
    let pending = ChartSave::capture(&app, path.clone());
    app.history_step_now(false);
    assert!(!app.editor.is_dirty());
    pending.run().finish(&mut app);
    assert_eq!(phistudio_core::load_chart(&path).unwrap().note_count(), 1);
    assert_eq!(app.editor.document().note_count(), 0);
    assert!(
        app.editor.is_dirty(),
        "Undo differs from the saved snapshot"
    );
    app.history_step_now(true);
    assert_eq!(app.editor.document().note_count(), 1);
    assert!(!app.editor.is_dirty(), "Redo returns to the saved snapshot");
}
