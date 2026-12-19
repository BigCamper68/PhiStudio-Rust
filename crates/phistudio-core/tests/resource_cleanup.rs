use phistudio_core::{
    ChartDocument, Editor, ProjectOptions,
    resources::{self, Usage},
};
use std::{fs, path::Path};

fn chart(texture: &str) -> ChartDocument {
    let mut raw = ChartDocument::empty("Review", 120.)
        .unwrap()
        .as_json()
        .clone();
    raw["judgeLineList"][0]["Texture"] = texture.into();
    ChartDocument::from_value(raw).unwrap()
}

fn setup() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let location = phistudio_core::create_project(dir.path(), &chart("saved.png")).unwrap();
    let assets = location.assets.unwrap();
    for file in ["saved.png", "active.png", "a.png", "b.png"] {
        fs::write(assets.join(file), b"same").unwrap();
    }
    (dir, assets)
}

fn unused(assets: &Path) -> Vec<resources::ReviewedFile> {
    resources::review(assets, &chart("active.png"), &Default::default())
        .unwrap()
        .files
        .into_iter()
        .filter(|f| !f.referenced)
        .collect()
}

#[test]
fn review_protects_active_saved_nested_sidecar_and_manifest_files_and_keeps_a_referenced_copy() {
    let (_dir, assets) = setup();
    fs::create_dir(assets.join("sub")).unwrap();
    fs::write(assets.join("sub/line.png"), b"line").unwrap();
    fs::write(assets.join("sub/data.json"), br#"{"unknown":"./line.png"}"#).unwrap();
    fs::write(assets.join("song.ogg"), b"audio").unwrap();
    fs::write(assets.join("info.yml"), "music: song.ogg").unwrap();
    fs::write(assets.join("c.png"), b"diff").unwrap();
    fs::write(assets.join(" spaced.png"), b"keep").unwrap();
    fs::write(assets.join("links.json"), br#"{"Texture":" spaced.png"}"#).unwrap();
    let files = unused(&assets);
    assert_eq!(files.len(), 3);
    assert_eq!(files[0].duplicate_of.as_deref(), Some("active.png"));
    assert_eq!(files[1].duplicate_of.as_deref(), Some("active.png"));
    assert_eq!(files[2].duplicate_of, None);
    fs::write(assets.join("sub/data.json"), b"{").unwrap();
    assert!(resources::review(&assets, &chart("active.png"), &Default::default()).is_err());
}

#[test]
fn cleanup_rechecks_selection_and_undo_retries_without_overwriting_conflicts() {
    let (dir, assets) = setup();
    let files = unused(&assets);
    let remove = || {
        resources::remove_reviewed(
            dir.path(),
            &assets,
            &chart("active.png"),
            &Default::default(),
            &files,
        )
    };
    fs::write(assets.join("b.png"), b"diff").unwrap();
    assert!(remove().is_err());
    assert!(assets.join("a.png").exists());
    fs::write(assets.join("b.png"), b"same").unwrap();
    fs::write(assets.join("data.json"), br#"{"plugin":"b.png"}"#).unwrap();
    assert!(remove().is_err());
    fs::write(assets.join("data.json"), b"{}").unwrap();
    let change = remove().unwrap();
    assert!(unused(&assets).is_empty());
    assert!(assets.join("saved.png").exists());
    fs::write(assets.join("b.png"), b"new").unwrap();
    assert!(resources::undo_checked(&change, &chart("active.png"), &Default::default()).is_err());
    assert_eq!(fs::read(assets.join("b.png")).unwrap(), b"new");
    assert!(!assets.join("a.png").exists());
    fs::remove_file(assets.join("b.png")).unwrap();
    resources::undo(change).unwrap();
    assert_eq!(unused(&assets), files);
}

#[test]
fn missing_paths_skip_builtins_and_relink_as_one_chart_edit() {
    let (_dir, assets) = setup();
    let options = ProjectOptions::default();
    assert!(
        resources::review(&assets, &chart("line.png"), &options)
            .unwrap()
            .missing
            .is_empty()
    );
    let mut raw = chart("sub\\gone.png").as_json().clone();
    raw["META"]["background"] = "sub/gone.png".into();
    raw["unknown"] = "sub/gone.png".into();
    let mut editor = Editor::new(ChartDocument::from_value(raw.clone()).unwrap());
    let review = resources::review(&assets, editor.document(), &options).unwrap();
    assert_eq!(review.missing.len(), 1);
    let missing = &review.missing[0];
    assert_eq!(missing.name, "sub/gone.png");
    assert_eq!(missing.count, 2);
    assert_eq!(missing.first_use, Usage::Texture(0));
    let relink = |new| {
        resources::prepare_relink(
            &assets,
            &editor.document_snapshot(),
            &options,
            &missing.name,
            new,
        )
    };
    fs::write(assets.join("sound.ogg"), b"sound").unwrap();
    assert!(relink("sound.ogg").is_err());
    assert!(relink("none.png").is_err());
    let change = relink("active.png").unwrap();
    editor.rename_resource(change).unwrap();
    assert_eq!(editor.document().as_json()["unknown"], "sub/gone.png");
    assert!(
        resources::review(&assets, editor.document(), &options)
            .unwrap()
            .missing
            .is_empty()
    );
    assert!(editor.undo());
    assert_eq!(editor.document().as_json(), &raw);
    assert!(editor.redo());
    assert!(assets.join("active.png").exists());
}

#[test]
fn imported_workspace_protects_the_working_chart_outside_the_asset_tree() {
    let (dir, assets) = setup();
    let export = phistudio_core::prepare_project_export(
        &chart("saved.png"),
        &Default::default(),
        Some(&assets),
        Some(&assets.join("chart.json")),
    )
    .unwrap();
    let imported = phistudio_core::import_project(
        export.path(),
        &dir.path().join("imported"),
        "Imported",
        true,
    )
    .unwrap();
    let working = &imported.charts[0].path;
    assert!(!working.starts_with(&imported.assets));
    phistudio_core::save_chart(&chart("a.png"), working).unwrap();
    let files = unused(&imported.assets);
    assert_eq!(
        files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
        ["b.png"]
    );
}

#[test]
fn manifest_links_and_existing_paths_cannot_be_repaired_as_missing() {
    let (_dir, assets) = setup();
    let editor = Editor::new(chart("gone.png"));
    let options = ProjectOptions {
        illustration: Some("gone.png".into()),
        ..Default::default()
    };
    let report = resources::review(&assets, editor.document(), &options).unwrap();
    assert!(report.missing[0].managed);
    assert!(!report.files[0].can_replace(&report.missing[0]));
    for path in ["gone.png", "saved.png", "../outside.png", "line.png"] {
        assert!(
            resources::prepare_relink(
                &assets,
                &editor.document_snapshot(),
                &options,
                path,
                "active.png"
            )
            .is_err()
        );
    }
}
