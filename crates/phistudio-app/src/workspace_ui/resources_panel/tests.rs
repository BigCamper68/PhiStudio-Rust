use super::super::tests::run;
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
        saved_only: false,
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
    state.accept("a/Light.png", 0, vec![], Err("Previous file".into()));
    assert!(state.inspect && state.preview.is_none());
    state.inspect = false;
    state.accept("b/Light.png", 0, vec![], Err("Corrupt image".into()));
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
                    let _ = crate::gui::run_headless(
                        ctx.clone(),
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
    run(
        &mut files,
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
    run(&mut files, &mut app, WorkspaceJob::InspectResource(path));
    assert!(matches!(app.workspace.browser.preview, Some(Ok(_))));
    let undo = app.workspace.resource_undo.take().unwrap();
    run(&mut files, &mut app, WorkspaceJob::UndoResource(undo));
    assert!(app.workspace.resources.is_empty() && app.workspace.browser.selected.is_none());
    assert!(app.workspace.browser.preview.is_none() && !app.editor.is_dirty());
}

#[test]
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn batch_import_then_relink_export_and_undo_through_the_worker() {
    let root = tempfile::tempdir().unwrap();
    let mut raw = ChartDocument::empty("Batch", 120.)
        .unwrap()
        .as_json()
        .clone();
    let mut note = serde_json::to_value(core::Note::default()).unwrap();
    let old = "phistudio-media/hit.wav";
    note["hitsound"] = old.into();
    raw["judgeLineList"][0]["notes"] = serde_json::json!([note]);
    raw["judgeLineList"][0]["numOfNotes"] = 1.into();
    let doc = ChartDocument::from_value(raw.clone()).unwrap();
    let loc = core::create_project(root.path(), &doc).unwrap();
    let mut app = Workbench::new(doc.clone(), None);
    app.replace_document(doc, Some(loc.chart), loc.assets);
    let mut files = crate::files::FileManager::new(Some(root.path().to_owned()));
    files.update(&mut app);
    app.workspace.view = Some(View::Resources);
    let source = root.path().join("sound.wav");
    let bytes = crate::media::tests::wav_bytes();
    std::fs::write(&source, &bytes).unwrap();
    let sound = MediaFile::new(source, "hit.wav".into(), false);
    run(
        &mut files,
        &mut app,
        WorkspaceJob::ImportResources(vec![sound.clone(), sound]),
    );
    assert_eq!(app.workspace.resources.len(), 2);
    assert_eq!(app.workspace.browser.selected.as_deref(), Some(old));
    run(
        &mut files,
        &mut app,
        WorkspaceJob::RenameResource {
            name: old.into(),
            filename: "tick.wav".into(),
        },
    );
    let new = "phistudio-media/tick.wav";
    assert_eq!(app.workspace.browser.selected.as_deref(), Some(new));
    assert_eq!(
        app.editor.document().as_json()["judgeLineList"][0]["notes"][0]["hitsound"],
        new
    );
    assert_eq!(
        app.workspace.renamed_state,
        Some(app.editor.current_state_id())
    );
    run(
        &mut files,
        &mut app,
        WorkspaceJob::ExportResource(new.into()),
    );
    let export = app.files.export_package.take().unwrap();
    assert_eq!(export.name, "tick.wav");
    assert_eq!(std::fs::read(export.path()).unwrap(), bytes);
    app.history_step_now(false);
    assert_eq!(app.editor.document().as_json(), &raw);
    assert!(!app.editor.is_dirty());
}

#[test]
fn scan_cleanup_undo_and_relink_through_the_worker() {
    let root = tempfile::tempdir().unwrap();
    let mut raw = ChartDocument::empty("Cleanup", 120.)
        .unwrap()
        .as_json()
        .clone();
    raw["judgeLineList"][0]["Texture"] = "missing.png".into();
    let doc = ChartDocument::from_value(raw.clone()).unwrap();
    let loc = core::create_project(root.path(), &doc).unwrap();
    let assets = loc.assets.unwrap();
    for file in ["line-a.png", "line-b.png"] {
        std::fs::write(assets.join(file), b"same").unwrap();
    }
    let mut app = Workbench::new(doc.clone(), None);
    app.replace_document(doc, Some(loc.chart), Some(assets.clone()));
    let mut files = crate::files::FileManager::new(Some(root.path().to_owned()));
    files.update(&mut app);
    app.workspace.view = Some(View::Resources);
    run(&mut files, &mut app, WorkspaceJob::Resources);
    app.workspace.browser.review = Some(cleanup::Panel::default());
    run(&mut files, &mut app, WorkspaceJob::ReviewResources);
    let review = app
        .workspace
        .browser
        .review
        .as_ref()
        .unwrap()
        .report
        .as_ref()
        .unwrap();
    assert_eq!(review.missing.len(), 1);
    let selection = review
        .files
        .iter()
        .filter(|f| f.duplicate_of.is_some())
        .cloned()
        .collect();
    run(
        &mut files,
        &mut app,
        WorkspaceJob::RemoveReviewed(selection),
    );
    assert!(app.workspace.browser.review.is_none());
    assert_eq!(app.workspace.resources.len(), 1);
    assert!(!assets.join("line-b.png").exists());
    let undo = app.workspace.resource_undo.clone().unwrap();
    run(&mut files, &mut app, WorkspaceJob::UndoResource(undo));
    assert_eq!(app.workspace.resources.len(), 2);
    assert!(app.workspace.resource_undo.is_none());
    assert_eq!(std::fs::read(assets.join("line-b.png")).unwrap(), b"same");
    assert!(!app.editor.is_dirty());
    run(
        &mut files,
        &mut app,
        WorkspaceJob::RelinkResource {
            old: "missing.png".into(),
            new: "line-a.png".into(),
        },
    );
    assert_eq!(
        app.workspace.browser.selected.as_deref(),
        Some("line-a.png")
    );
    assert_eq!(
        app.editor.document().as_json()["judgeLineList"][0]["Texture"],
        "line-a.png"
    );
    app.history_step_now(false);
    assert_eq!(app.editor.document().as_json(), &raw);
}

use crate::touch::TouchRouter;
use egui::{Pos2, TouchPhase};

#[derive(Default)]
pub(super) struct Surface {
    ctx: egui::Context,
    router: TouchRouter,
    time: f64,
}

impl Surface {
    pub(super) fn draw(
        &mut self,
        touch: Option<(TouchPhase, u64, Pos2)>,
        mut render: impl FnMut(&mut Ui) -> Rect,
    ) -> Rect {
        self.time += 1. / 60.;
        let events = touch
            .map(|(phase, id, pos)| {
                self.router
                    .event_with_context(&self.ctx, phase, id, pos, self.time)
                    .0
            })
            .unwrap_or_default();
        let mut area = Rect::NOTHING;
        let _ = crate::gui::run_headless(
            self.ctx.clone(),
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(320., 160.))),
                time: Some(self.time),
                events,
                ..Default::default()
            },
            |ctx| {
                crate::scroll::begin_frame(ctx);
                ctx.root_ui(|root| {
                    egui::CentralPanel::default_margins().show(root, |ui| {
                        let scroll = ScrollArea::vertical()
                            .scroll_source(
                                egui::scroll_area::ScrollSource::SCROLL_BAR
                                    | egui::scroll_area::ScrollSource::MOUSE_WHEEL,
                            )
                            .touch_show_y(ui, |ui| {
                                area = render(ui);
                                ui.add_space(300.);
                            });
                        crate::scroll::exclude(ctx, scroll.id, area.intersect(scroll.inner_rect));
                        assert_eq!(scroll.state.clamped_offset().y, 0.);
                    })
                });
            },
        );
        area
    }
}
