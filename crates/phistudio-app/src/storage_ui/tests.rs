use super::*;
use std::fs;

fn put(root: &std::path::Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, bytes).unwrap();
    path
}
fn age(path: &std::path::Path, hours: u64) {
    let mut options = fs::File::options();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_BACKUP_SEMANTICS and FILE_WRITE_ATTRIBUTES for directories.
        options.custom_flags(0x02000000).access_mode(0x100);
    }
    options
        .read(true)
        .open(path)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - Duration::from_secs(hours * 3600))
        .unwrap();
}

#[test]
fn automatic_keeps_active_and_unknown_files_and_protects_manual_categories() {
    let temp = tempfile::tempdir().unwrap();
    let root = &temp.path().canonicalize().unwrap();
    let audio = put(root, "editor-sounds/tick.wav-ABC123", b"effect");
    let model = put(
        root,
        "audio-stems-v1/open-unmix/vocals-c8df74a5.pth",
        b"model",
    );
    let download = put(
        root,
        "audio-stems-v1/open-unmix/.phistudio-download-Abc123",
        b"partial",
    );
    let active = put(root, "resource-undo/undo-QWERTY/0", b"recover");
    let pending = put(root, "resource-undo/undo-ASDFGH/pending", b"recover");
    let unknown = put(root, "resource-undo/.tmpABCDEF/0", b"legacy");
    let staging = put(root, "staging/generation-1a2b3c/chart.json", b"stale");
    let merge = put(root, "staging/vcs-merge-Abc123/chart.json", b"stale");
    let imported = put(root, "projects/.importing-AA9876/source/song.ogg", b"stale");
    let saved = put(
        root,
        "projects/project-import-AA9876/source/song.ogg",
        b"keep",
    );
    let manual = put(
        root,
        "projects/.importing-not-a-stage/source/song.ogg",
        b"keep",
    );
    let private = put(
        root,
        ".runtime/session-123abc/.owner",
        b"PhiStudio runtime v1",
    );
    let unrelated = put(root, ".runtime/session-654def/.owner", b"unknown");
    let undo = put(root, "resource-undo/undo-old123/0", b"old");
    let plugins = put(
        root,
        "plugins/.removed/example.json-tools123abc/example.json-tools/manifest.json",
        include_bytes!("../../../../examples/plugins/json-tools/manifest.json"),
    );
    let ctx = Context {
        protected: vec![active.parent().unwrap().into()],
        ..Default::default()
    };
    scan::apply(root, &ctx, None).unwrap();
    for file in [active, pending, unknown, saved, manual, unrelated] {
        assert!(file.exists(), "{file:?}");
    }
    for file in [staging, merge, imported, private, undo, download] {
        assert!(!file.exists(), "{file:?}");
    }
    assert!(plugins.exists() && model.exists() && audio.exists());
    let holding = plugins.parent().unwrap().parent().unwrap();
    let marker = put(holding, ".updating", b"");
    age(holding, 169);
    scan::apply(root, &ctx, None).unwrap();
    assert!(plugins.exists());
    fs::remove_file(marker).unwrap();
    age(holding, 169);
    scan::apply(root, &ctx, None).unwrap();
    assert!(!plugins.exists());
    for (kind, path) in [(Kind::Models, model), (Kind::Sounds, audio)] {
        let choice = scan::scan(root, &ctx, false)
            .unwrap()
            .choices
            .remove(&kind)
            .unwrap();
        let size = path.metadata().unwrap().len();
        assert_eq!(choice.bytes(), size);
        assert_eq!(scan::apply(root, &ctx, Some((kind, choice))).unwrap(), size);
        assert!(!path.exists());
    }
}

#[test]
fn cache_quota_age_and_unfinished_transfers_are_independent() {
    let dir = tempfile::tempdir().unwrap();
    let root = &dir.path().canonicalize().unwrap();
    let valid = put(
        root,
        "room-cache/ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        b"abc",
    );
    let file = |c: &str| put(root, &format!("room-cache/{}", c.repeat(64)), b"partial");
    let partial = file("a");
    let fresh = file("b");
    let unknown = put(root, "room-cache/notes.txt", b"keep");
    let ctx = Context::default();
    age(&partial, 49);
    age(&valid, 49);
    scan::apply(root, &ctx, None).unwrap();
    assert!(!partial.exists() && valid.exists() && fresh.exists());
    age(&valid, 169);
    scan::apply(root, &ctx, None).unwrap();
    assert!(!valid.exists());
    let mut ctx = ctx;
    ctx.policy.cache_mib = 16;
    age(&fresh, 1);
    let newest = file("c");
    fs::File::options()
        .write(true)
        .open(&newest)
        .unwrap()
        .set_len(16 * 1024 * 1024)
        .unwrap();
    scan::apply(root, &ctx, None).unwrap();
    assert!(newest.exists() && !fresh.exists() && unknown.exists());
}

#[test]
fn changed_selection_and_new_sound_references_cancel_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let file = put(dir.path(), "editor-sounds/pack-ABC123/0.audio", b"original");
    let choice = || {
        scan::scan(dir.path(), &ctx, false)
            .unwrap()
            .choices
            .remove(&Kind::Sounds)
            .unwrap()
    };
    let old = choice();
    fs::write(&file, b"new contents").unwrap();
    assert!(scan::apply(dir.path(), &ctx, Some((Kind::Sounds, old))).is_err());
    let protected = Context {
        protected: vec![file.clone()],
        ..Default::default()
    };
    assert!(scan::apply(dir.path(), &protected, Some((Kind::Sounds, choice()))).is_err());
    assert!(file.exists());
}

#[cfg(unix)]
#[test]
fn cleanup_never_follows_a_symlink_to_other_files() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let file = put(outside.path(), &"f".repeat(64), b"safe");
    std::os::unix::fs::symlink(outside.path(), dir.path().join("room-cache")).unwrap();
    let ctx = Context::default();
    scan::apply(dir.path(), &ctx, None).unwrap();
    assert!(
        scan::scan(dir.path(), &ctx, false)
            .unwrap()
            .choices
            .is_empty()
    );
    assert!(file.is_file());
}

fn editor(root: &std::path::Path) -> Workbench {
    let mut app = Workbench::new(
        phistudio_core::ChartDocument::empty("Storage", 120.).unwrap(),
        None,
    );
    app.workspace.root = Some(root.to_owned());
    app.workspace
        .storage
        .attach(Some(Session::open(root).unwrap()));
    app.windows.settings = true;
    app.options.storage_cleanup.automatic = false;
    app
}
fn finish(app: &mut Workbench) {
    let end = Instant::now() + Duration::from_secs(8);
    while app.workspace.storage.worker.is_some() {
        app.poll_storage();
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn scan_and_remove_only_the_confirmed_category_then_refresh() {
    let dir = tempfile::tempdir().unwrap();
    let root = &dir.path().canonicalize().unwrap();
    let file = put(root, "release-notes.json", b"1234");
    let other = put(
        root,
        "audio-stems-v1/open-unmix/vocals-c8df74a5.pth",
        b"model",
    );
    let mut app = editor(root);
    app.poll_storage();
    app.storage_job(Job::Scan);
    finish(&mut app);
    let choice = app
        .workspace
        .storage
        .report
        .as_mut()
        .unwrap()
        .choices
        .remove(&Kind::Cache)
        .unwrap();
    assert!(file.exists() && other.exists());
    app.storage_job(Job::Delete(Kind::Cache, choice));
    finish(&mut app);
    assert!(!file.exists() && other.exists());
    assert_eq!(app.workspace.storage.released, Some(4));
    let report = app.workspace.storage.report.as_ref().unwrap();
    assert!(!report.choices.contains_key(&Kind::Cache));
    assert_eq!(report.sizes[&Kind::Models], 5);
}

#[test]
fn storage_controls_fit_narrow_and_wide_translations() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "release-notes.json", b"1234");
    let mut app = editor(dir.path());
    app.options.storage_cleanup.automatic = true;
    app.workspace.storage.report =
        Some(scan::scan(dir.path(), &Context::default(), false).unwrap());
    let ctx = egui::Context::default();
    ctx.set_global_style(crate::theme::style());
    ctx.set_fonts(crate::fonts::definitions());
    for language in phistudio_core::Language::ALL {
        let _scope = crate::i18n::Scope::enter(language);
        for width in [245., 540.] {
            for confirm in [None, Some(Kind::Cache)] {
                app.workspace.storage.confirm = confirm;
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 1800.));
                let output = crate::gui::run_headless(
                    ctx.clone(),
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ctx| {
                        ctx.root_ui(|root| {
                            egui::CentralPanel::default_margins().show(root, |ui| {
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                                app.settings_storage(ui);
                            });
                        });
                    },
                );
                let mut found = false;
                for shape in output.shapes {
                    if let egui::Shape::Text(text) = shape.shape {
                        let s = &text.galley.job.text;
                        found |= s
                            == &tr(if confirm.is_some() {
                                "Cancel"
                            } else {
                                "Clear cache"
                            });
                        assert!(
                            screen.expand(1.).contains_rect(egui::Rect::from_min_size(
                                text.pos,
                                text.galley.size()
                            )),
                            "{language:?} {width} {s}"
                        );
                    }
                }
                assert!(found, "{language:?} {width} {confirm:?}");
            }
        }
    }
}

#[test]
fn automatic_reclaims_five_duplicate_restores_and_keeps_saved_media() {
    use phistudio_core::{
        ChartDocument, ProjectOptions, create_project,
        vcs::{Repository, Working, save_working_copy},
    };
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let doc = ChartDocument::empty("Restores", 120.).unwrap();
    let location = create_project(&root, &doc).unwrap();
    let workspace = location.chart.parent().unwrap();
    let media = vec![61; 1024 * 1024];
    put(workspace, "cover.bin", &media);
    let options = ProjectOptions::default();
    let working = Working {
        document: &doc,
        location: &location,
        options: &options,
    };
    let mut repo = Repository::open(&root, workspace, &working).unwrap();
    let id = repo.state.head_id().unwrap().to_owned();
    let mut copies = Vec::new();
    for _ in 0..6 {
        let copy = repo.restore_checked(&id, &working, false).unwrap().unwrap();
        copies.push(copy.location.chart);
    }
    drop(repo);
    let saved = copies.pop().unwrap();
    assert!(save_working_copy(&root, &saved, &doc, &options).unwrap());
    let ctx = Context::default();
    let bytes = scan::apply(&root, &ctx, None).unwrap();
    assert!(bytes >= 5 * media.len() as u64);
    assert!(copies.iter().all(|chart| !chart.parent().unwrap().exists()));
    assert!(saved.is_file());
    assert_eq!(fs::read(saved.with_file_name("cover.bin")).unwrap(), media);
    assert_eq!(scan::apply(&root, &ctx, None).unwrap(), 0);
}

#[test]
fn disabled_cleanup_survives_restart_and_manual_actions_remain_available() {
    let dir = tempfile::tempdir().unwrap();
    let root = &dir.path().canonicalize().unwrap();
    let mut prefs = phistudio_core::EditorPreferences::default();
    prefs.options.storage_cleanup.automatic = false;
    prefs.options.storage_cleanup.cache_mib = 1024;
    phistudio_core::save_editor_preferences(root, &prefs).unwrap();
    let loaded = phistudio_core::load_editor_preferences(root).unwrap();
    assert_eq!(
        loaded.options.storage_cleanup,
        prefs.options.storage_cleanup
    );
    let stale = put(root, "resource-undo/undo-123456", b"backup");
    let ctx = Context::default();
    assert_eq!(scan::apply(root, &ctx, None).unwrap(), 0);
    assert!(stale.exists());
    let choice = scan::scan(root, &ctx, false)
        .unwrap()
        .choices
        .remove(&Kind::Temporary)
        .unwrap();
    scan::apply(root, &ctx, Some((Kind::Temporary, choice))).unwrap();
    assert!(!stale.exists());
}

#[test]
fn cleanup_lists_only_available_actions_and_keeps_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    let file = put(dir.path(), "release-notes.json", b"1234");
    let mut app = editor(dir.path());
    app.workspace.storage.report =
        Some(scan::scan(dir.path(), &Context::default(), false).unwrap());
    let ctx = egui::Context::default();
    ctx.set_global_style(crate::theme::style());
    let frame = |app: &mut Workbench, events| {
        crate::gui::run_headless(
            ctx.clone(),
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(640., 700.),
                )),
                events,
                ..Default::default()
            },
            |ctx| {
                ctx.root_ui(|root| {
                    egui::CentralPanel::default_margins().show(root, |ui| app.settings_storage(ui))
                });
            },
        )
    };
    let locate = |out: &egui::FullOutput, text: &str| {
        out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.job.text == text => {
                Some(t.pos + t.galley.size() * 0.5)
            }
            _ => None,
        })
    };
    let click = |app: &mut Workbench, pos| {
        for pressed in [true, false] {
            frame(
                app,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
    };
    let out = frame(&mut app, vec![]);
    let clear = locate(&out, "Clear cache").unwrap();
    for kind in Kind::ACTIONS {
        assert_eq!(locate(&out, kind.action()).is_some(), kind == Kind::Cache);
    }
    assert_eq!(
        locate(&out, "Scan project resources").unwrap().y,
        locate(&out, "Version history").unwrap().y
    );
    click(&mut app, clear);
    assert_eq!(app.workspace.storage.confirm, Some(Kind::Cache));
    let out = frame(&mut app, vec![]);
    click(&mut app, locate(&out, "Cancel").unwrap());
    assert!(file.exists() && app.workspace.storage.confirm.is_none());
    app.workspace.storage.report = Some(Report::default());
    let out = frame(&mut app, vec![]);
    assert!(locate(&out, "No unused files").is_some());
    assert!(locate(&out, "Clear cache").is_none());
}
