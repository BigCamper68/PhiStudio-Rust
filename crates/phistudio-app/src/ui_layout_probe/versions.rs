use super::*;
use crate::{
    files::FileManager,
    workspace_ui::{View, repository::Action},
};
use phistudio_core::{Beat, Command, Note};
async fn settle(
    gui: &mut Gui,
    app: &mut Workbench,
    preview: &mut Preview,
    files: &mut FileManager,
) -> Result<()> {
    let until = get_time() + 30.;
    loop {
        files.update(app);
        paint(gui, app, preview, 280.)?;
        next_frame().await;
        ensure!(app.error.is_none(), "Repository worker: {:?}", app.error);
        if app.files.idle() {
            return Ok(());
        }
        ensure!(get_time() < until, "Repository worker timeout");
    }
}
pub(super) async fn run(
    gui: &mut Gui,
    app: &mut Workbench,
    preview: &mut Preview,
    out: &std::path::Path,
) -> Result<()> {
    let root = tempfile::tempdir()?;
    let doc = ChartDocument::empty("Version history", 120.)?;
    let loc = phistudio_core::create_project(root.path(), &doc)?;
    let workspace = loc.assets.clone().unwrap();
    app.replace_document(doc, Some(loc.chart.clone()), Some(workspace.clone()));
    app.options.language = Language::Russian;
    let mut files = FileManager::new(Some(root.path().into()));
    files.update(app);
    app.open_workspace(View::Versions(workspace.clone()));
    settle(gui, app, preview, &mut files).await?;
    for (beat, message) in [(1, "Main rhythm"), (3, "Accents")] {
        app.editor.execute(Command::AddNote {
            line: 0,
            note: Note {
                start_time: Beat::new(beat, 0, 1)?,
                end_time: Beat::new(beat, 0, 1)?,
                x: 0.,
                ..Default::default()
            },
        })?;
        app.repository_request(
            workspace.clone(),
            Action::Create(message.into(), String::new()),
        );
        settle(gui, app, preview, &mut files).await?;
    }
    let id = app.workspace.repository.entries[app.workspace.repository.selected]
        .snapshot
        .id
        .clone();
    let initial = app
        .workspace
        .repository
        .entries
        .iter()
        .find(|e| e.snapshot.notes == 0)
        .unwrap()
        .snapshot
        .id
        .clone();
    for target in [initial, id.clone()] {
        app.repository_request(
            workspace.clone(),
            Action::Restore {
                id: target,
                confirmed: false,
            },
        );
        settle(gui, app, preview, &mut files).await?;
        ensure!(
            app.workspace.repository.entries.len() == 3
                && app.workspace.repository.other.is_empty(),
            "Switching created duplicates"
        );
    }
    app.editor.execute(Command::AddNote {
        line: 0,
        note: Note::default(),
    })?;
    app.repository_request(workspace.clone(), Action::Refresh);
    settle(gui, app, preview, &mut files).await?;
    ensure!(
        app.workspace.repository.current.is_none()
            && app.workspace.repository.base.as_ref() == Some(&id),
        "Changed base missing"
    );
    app.repository_request(
        workspace.clone(),
        Action::Restore {
            id: id.clone(),
            confirmed: false,
        },
    );
    settle(gui, app, preview, &mut files).await?;
    ensure!(
        app.workspace.repository.page == crate::workspace_ui::repository::Page::Restore
            && app.editor.document().note_count() == 3,
        "Missing confirmation"
    );
    app.repository_request(
        workspace.clone(),
        Action::Restore {
            id,
            confirmed: true,
        },
    );
    settle(gui, app, preview, &mut files).await?;
    ensure!(
        app.workspace.repository.entries.len() == 3
            && app.workspace.repository.other.len() == 1
            && app.workspace.repository.other[0].backup(),
        "Expected one separate backup"
    );
    ensure!(
        app.editor.document().note_count() == 2 && app.editor.is_dirty(),
        "Restored working copy is incorrect"
    );
    let saved = phistudio_core::open_project(root.path(), &workspace)?;
    ensure!(
        phistudio_core::load_chart(&saved.charts[0].path)?.note_count() == 0,
        "Restore overwrote the saved chart"
    );
    preview
        .replace_chart(
            app.editor.document(),
            app.asset_root(),
            &app.project_options,
        )
        .await?;
    ensure!(
        preview.note_count() == 2,
        "Version notes did not reach native preview"
    );
    app.repository_request(
        workspace.clone(),
        Action::Create("Temporary".into(), String::new()),
    );
    settle(gui, app, preview, &mut files).await?;
    let item = &app.workspace.repository.entries[app.workspace.repository.selected];
    app.repository_request(workspace.clone(), Action::Delete(item.snapshot.id.clone()));
    settle(gui, app, preview, &mut files).await?;
    let first = app
        .workspace
        .repository
        .entries
        .iter()
        .find(|e| e.snapshot.notes == 1)
        .unwrap()
        .snapshot
        .id
        .clone();
    app.workspace.repository.selected = app
        .workspace
        .repository
        .entries
        .iter()
        .position(|e| e.snapshot.id == first)
        .unwrap();
    app.repository_request(workspace.clone(), Action::Compare(first, None));
    settle(gui, app, preview, &mut files).await?;
    ensure!(
        app.workspace
            .repository
            .comparison
            .as_ref()
            .is_some_and(|c| c.stats[0].notes == 1 && c.stats[1].notes == 2),
        "Unexpected comparison"
    );
    app.repository_request(workspace.clone(), Action::Storage);
    settle(gui, app, preview, &mut files).await?;
    ensure!(
        app.workspace
            .repository
            .storage
            .as_ref()
            .is_some_and(|s| s.reclaimable > 0),
        "No cleanup estimate"
    );
    app.options.automatic_versions = true;
    for language in Language::ALL {
        app.options.language = language;
        use crate::workspace_ui::repository::Page;
        for tab in [
            Page::Browse,
            Page::Edit,
            Page::Restore,
            Page::Create,
            Page::Copy,
            Page::Delete,
            Page::Archive,
            Page::Compare,
            Page::Choose,
            Page::Clean,
        ] {
            app.workspace.repository.page = tab;
            for _ in 0..3 {
                paint(gui, app, preview, 280.)?;
                next_frame().await;
            }
            if language == Language::Russian
                && matches!(tab, Page::Archive | Page::Compare | Page::Choose)
            {
                paint(gui, app, preview, 280.)?;
                super::read_framebuffer()
                    .export_png(out.join(format!("history-{tab:?}.png")).to_str().unwrap());
            }
        }
    }
    app.options.language = Language::Russian;
    app.workspace.repository.page = crate::workspace_ui::repository::Page::Browse;
    app.workspace.repository.notice.clear();
    for _ in 0..5 {
        paint(gui, app, preview, 280.)?;
        next_frame().await;
    }
    paint(gui, app, preview, 280.)?;
    let image = super::read_framebuffer();
    ensure!(
        image
            .bytes
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0].max(p[1]).max(p[2]) > 80)
            .count()
            > 500,
        "Version UI capture is blank"
    );
    image.export_png(out.join("project-versions.png").to_str().unwrap());
    app.repository_request(workspace.clone(), Action::Clean);
    settle(gui, app, preview, &mut files).await?;
    ensure!(
        app.workspace
            .repository
            .storage
            .as_ref()
            .is_some_and(|s| s.reclaimable == 0),
        "Cleanup did not finish"
    );
    app.save(app.file.clone().unwrap());
    settle(gui, app, preview, &mut files).await?;
    ensure!(app.error.is_none() && !app.editor.is_dirty(), "Save failed");
    let saved = phistudio_core::open_project(root.path(), &workspace)?;
    ensure!(
        phistudio_core::load_chart(&saved.charts[0].path)?.note_count() == 2,
        "Save did not publish working copy"
    );
    std::fs::write(
        out.join("project-versions.json"),
        serde_json::to_vec_pretty(
            &serde_json::json!({"native_notes":2,"saved_before":0,"saved_after":2,"pages":10,"locales":7,"framebuffer":[screen_width(),screen_height()],"pixels_per_point":app.pixels_per_point}),
        )?,
    )?;
    println!(
        "PASS: native version UI, history, restore, all ten views and seven locales, deferred Save"
    );
    Ok(())
}
