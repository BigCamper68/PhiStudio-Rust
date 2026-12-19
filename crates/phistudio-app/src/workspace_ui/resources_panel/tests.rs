use super::*;

fn inventory() -> Vec<Resource> {
    [
        ("a/Light.png", 4, 1),
        ("b/Light.png", 8, 0),
        ("music.ogg", 10, 4),
        ("type.otf", 2, 0),
    ]
    .into_iter()
    .map(|(name, bytes, references)| Resource {
        name: name.into(),
        kind: ResourceKind::from_name(name).unwrap(),
        bytes,
        references,
    })
    .collect()
}

#[test]
fn filter_by_path_and_type_then_sort_without_changing_the_project_inventory() {
    let files = inventory();
    let mut state = Browser {
        query: " A/lIgHt ".into(),
        ..Default::default()
    };
    state.refresh(&files, None);
    assert_eq!(state.visible, [0]);
    state.query.clear();
    state.filter = 1;
    state.sort = 1;
    state.rebuild(&files);
    assert_eq!(state.visible, [1, 0]);
    state.filter = 5;
    state.rebuild(&files);
    assert_eq!(state.visible, [1, 3]);
    state.filter = 0;
    state.sort = 2;
    state.rebuild(&files);
    assert_eq!(state.visible, [2, 0, 1, 3]);
    assert_eq!(files[0].name, "a/Light.png");
}

#[test]
fn imported_files_are_revealed_and_deleted_files_cannot_keep_their_inspector() {
    let files = inventory();
    let mut state = Browser {
        query: "light".into(),
        filter: 1,
        ..Default::default()
    };
    state.refresh(&files, Some("type.otf"));
    assert_eq!(state.visible.len(), 4);
    assert!(state.reveal && state.compact_detail && state.inspect);
    assert_eq!(state.selected.as_deref(), Some("type.otf"));
    state.refresh(&files[..3], Some("type.otf"));
    assert!(state.selected.is_none() && !state.compact_detail && !state.inspect);
}

#[test]
fn quick_selection_does_not_accept_an_old_preview() {
    let mut state = Browser::default();
    state.select("a/Light.png", false);
    state.inspect = false;
    state.select("b/Light.png", false);
    state.accept("a/Light.png", Err("Previous file".into()));
    assert!(state.inspect && state.preview.is_none());
    state.inspect = false;
    state.accept("b/Light.png", Err("Corrupt image".into()));
    assert!(matches!(state.preview, Some(Err(_))));
    state.select("b/Light.png", false);
    assert!(state.inspect);
}

#[test]
fn resource_window_fits_all_languages_and_compact_back_keeps_selection() {
    for size in [
        vec2(873., 393.),
        vec2(582., 262.),
        vec2(480., 270.),
        vec2(345., 300.),
    ] {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::definitions());
        let mut app = Workbench::new(ChartDocument::empty("Browser", 120.).unwrap(), None);
        app.workspace.view = Some(View::Resources);
        app.workspace.resources = inventory();
        app.workspace
            .browser
            .refresh(&app.workspace.resources, None);
        for language in core::Language::ALL {
            app.options.language = language;
            for detail in [false, true] {
                app.workspace.browser.select("a/Light.png", detail);
                app.workspace.browser.inspect = false;
                for _ in 0..3 {
                    let _ = ctx.run(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
                            ..Default::default()
                        },
                        |ctx| app.ui(ctx, false),
                    );
                }
                let rect = app.workspace.rect;
                assert!(
                    rect.left() >= 0.
                        && rect.top() >= 0.
                        && rect.right() <= size.x + 1.
                        && rect.bottom() <= size.y + 1.,
                    "{} {rect:?} in {size:?}",
                    language.code()
                );
                if detail && size.x < 530. {
                    assert!(app.workspace.browser.compact_detail);
                    app.back();
                    assert_eq!(app.workspace.view, Some(View::Resources));
                    assert_eq!(
                        app.workspace.browser.selected.as_deref(),
                        Some("a/Light.png")
                    );
                    assert!(!app.workspace.browser.compact_detail);
                }
            }
        }
    }
}

#[test]
fn import_inspect_and_undo_follow_the_actual_generated_path() {
    use crate::files::FileManager;
    let root = tempfile::tempdir().unwrap();
    let doc = ChartDocument::empty("Media", 120.).unwrap();
    let loc = core::create_project(root.path(), &doc).unwrap();
    let mut app = Workbench::new(doc.clone(), None);
    app.replace_document(doc, Some(loc.chart), loc.assets);
    let mut files = FileManager::new(Some(root.path().to_owned()));
    files.update(&mut app);
    app.workspace.view = Some(View::Resources);
    app.workspace.browser.filter = 1;
    let source = root.path().join("sound.wav");
    std::fs::write(&source, crate::media::tests::wav_bytes()).unwrap();
    let mut run = |app: &mut Workbench, job: WorkspaceJob| {
        app.workspace_request(job);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
        loop {
            files.update(app);
            assert!(app.error.is_none(), "{:?}", app.error);
            if !app.files.busy && !app.workspace.loading && app.files.request.is_none() {
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    run(
        &mut app,
        WorkspaceJob::ImportResource {
            file: MediaFile::new(source, "sound.wav".into(), false),
            replace: None,
        },
    );
    let path = app.workspace.resources[0].name.clone();
    assert_eq!(app.workspace.browser.selected.as_ref(), Some(&path));
    assert_eq!(app.workspace.browser.filter, 0);
    app.workspace.browser.inspect = false;
    run(&mut app, WorkspaceJob::InspectResource(path));
    assert!(matches!(app.workspace.browser.preview, Some(Ok(_))));
    let undo = app.workspace.resource_undo.take().unwrap();
    run(&mut app, WorkspaceJob::UndoResource(undo));
    assert!(app.workspace.resources.is_empty() && app.workspace.browser.selected.is_none());
    assert!(app.workspace.browser.preview.is_none() && !app.editor.is_dirty());
}
