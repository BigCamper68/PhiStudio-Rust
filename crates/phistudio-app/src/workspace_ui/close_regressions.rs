use super::*;
fn render(app: &mut Workbench, ctx: &egui::Context, events: Vec<egui::Event>) -> egui::FullOutput {
    crate::gui::run_headless(
        ctx.clone(),
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(873., 393.),
            )),
            events,
            ..Default::default()
        },
        |ctx| app.ui(ctx, false),
    )
}
fn pointer(p: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}
#[test]
fn closing_empty_resources_with_the_titlebar_restores_file_menu_interaction() {
    let mut app = Workbench::new(ChartDocument::empty("Empty", 120.).unwrap(), None);
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::fonts::definitions());
    app.workspace.view = Some(View::Resources);
    for _ in 0..4 {
        render(&mut app, &ctx, vec![]);
    }
    let rect = app.workspace.rect;
    let at = egui::pos2(rect.right() - 14., rect.top() + 16.);
    render(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(at), pointer(at, true)],
    );
    render(&mut app, &ctx, vec![pointer(at, false)]);
    assert!(
        app.workspace.view.is_none(),
        "Close failed at {at:?} in {rect:?}"
    );
    assert!(!app.modal_open());
    for _ in 0..4 {
        render(&mut app, &ctx, vec![]);
    }
    let output = render(&mut app, &ctx, vec![]);
    let file = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.job.text == "File" => {
                Some(t.pos + t.galley.size() * 0.5)
            }
            _ => None,
        })
        .unwrap();
    render(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(file), pointer(file, true)],
    );
    render(&mut app, &ctx, vec![pointer(file, false)]);
    let output = render(&mut app, &ctx, vec![]);
    let texts = output
        .shapes
        .iter()
        .filter_map(|s| {
            if let egui::Shape::Text(t) = &s.shape {
                Some(t.galley.job.text.as_str())
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert!(
        texts.contains(&"Export MP4…"),
        "File is not clickable after resource close: {texts:?}"
    );
}

#[test]
fn history_only_asks_for_confirmation_when_edits_need_a_backup() {
    let root = tempfile::tempdir().unwrap();
    let doc = ChartDocument::empty("History", 120.).unwrap();
    let loc = core::create_project(root.path(), &doc).unwrap();
    let workspace = loc.assets.clone().unwrap();
    let working = core::vcs::Working {
        document: &doc,
        location: &loc,
        options: &Default::default(),
    };
    let mut repo = core::vcs::Repository::open(root.path(), &workspace, &working).unwrap();
    let id = repo.create_version(&working, "My draft", "").unwrap();
    repo.edit_version(&id, "My draft", "", true).unwrap();
    let mut app = Workbench::new(doc, Some(loc.chart));
    app.workspace.root = Some(root.path().to_owned());
    app.workspace.view = Some(View::Versions(workspace));
    app.accept_repository(repository::History {
        revision: repo.state.revision,
        entries: repo.history().unwrap(),
        selected: None,
        current: None,
        base: repo.state.history_base.clone(),
    });
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::fonts::definitions());
    let tap = |app: &mut Workbench, text: &str| {
        for _ in 0..3 {
            render(app, &ctx, vec![]);
        }
        let output = render(app, &ctx, vec![]);
        let point = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.text == text => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing {text}"));
        render(
            app,
            &ctx,
            vec![egui::Event::PointerMoved(point), pointer(point, true)],
        );
        render(app, &ctx, vec![pointer(point, false)]);
    };
    app.workspace.repository.current = Some(id);
    tap(&mut app, "My draft");
    tap(&mut app, "Current version");
    assert!(app.files.request.is_none());
    tap(&mut app, "Back");
    tap(&mut app, "Initial version");
    assert_eq!(app.workspace.repository.selected, 1);
    tap(&mut app, "Restore version");
    assert!(matches!(
        app.files.request.take(),
        Some(FileRequest::Workspace(WorkspaceJob::Repository {
            action: repository::Action::Restore {
                confirmed: false,
                ..
            },
            ..
        }))
    ));
    app.workspace.repository.current = None;
    tap(&mut app, "Restore version…");
    assert_eq!(app.workspace.repository.page, repository::Page::Restore);
    assert!(app.files.request.is_none());
    app.back();
    assert_eq!(app.workspace.repository.page, repository::Page::Browse);
    tap(&mut app, "Back");
    tap(&mut app, "+ Create version");
    assert_eq!(app.workspace.repository.page, repository::Page::Create);
    tap(&mut app, "Save version");
    assert!(matches!(
        app.files.request,
        Some(FileRequest::Workspace(WorkspaceJob::Repository {
            action: repository::Action::Create(..),
            ..
        }))
    ));
}
