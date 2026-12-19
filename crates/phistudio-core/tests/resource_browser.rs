use phistudio_core::{
    ChartDocument, Command, Editor, Note, NoteId, ProjectOptions,
    resources::{self, Usage},
};
use std::fs;

fn editor() -> Editor {
    let mut raw = ChartDocument::empty("Chart", 120.)
        .unwrap()
        .as_json()
        .clone();
    let line = &mut raw["judgeLineList"][0];
    line["Texture"] = "art\\line.png".into();
    line["Name"] = "art/line.png".into();
    let mut note = serde_json::to_value(Note::default()).unwrap();
    note["hitsound"] = "hit.wav".into();
    note["phiStudioSoundGain"] =
        serde_json::json!({"source":"dry.wav","rendered":"hit.wav","volume":0.45});
    note["unknown"] = "hit.wav".into();
    line["notes"] = serde_json::json!([note]);
    line["numOfNotes"] = 1.into();
    Editor::new(ChartDocument::from_value(raw).unwrap())
}

#[test]
fn links_are_typed_and_rename_only_changes_the_expected_fields_in_one_edit() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("art")).unwrap();
    fs::write(root.join("art/line.png"), b"texture").unwrap();
    fs::write(root.join("hit.wav"), b"audio").unwrap();
    fs::write(root.join("dry.wav"), b"dry").unwrap();
    let mut editor = editor();
    let opts = ProjectOptions::default();
    let id = NoteId { line: 0, index: 0 };
    assert_eq!(
        resources::usages(editor.document(), &opts, "hit.wav"),
        [Usage::Hitsound(id), Usage::GainRendered(id)]
    );
    assert_eq!(
        resources::usages(editor.document(), &opts, "dry.wav"),
        [Usage::GainSource(id)]
    );
    assert_eq!(
        resources::usages(editor.document(), &opts, "art/line.png"),
        [Usage::Texture(0)]
    );
    let initial = editor.document().as_json().clone();
    let rename = resources::prepare_rename(
        root,
        &editor.document_snapshot(),
        &opts,
        "hit.wav",
        "tick.wav",
    )
    .unwrap();
    assert!(editor.rename_resource(rename).unwrap().is_none());
    let note = &editor.document().as_json()["judgeLineList"][0]["notes"][0];
    assert_eq!(note["hitsound"], "tick.wav");
    assert_eq!(note["phiStudioSoundGain"]["rendered"], "tick.wav");
    assert_eq!(note["phiStudioSoundGain"]["source"], "dry.wav");
    assert_eq!(note["unknown"], "hit.wav");
    assert_eq!(fs::read(root.join("tick.wav")).unwrap(), b"audio");
    assert!(editor.is_dirty() && editor.undo());
    assert_eq!(editor.document().as_json(), &initial);
    assert_eq!(fs::read(root.join("hit.wav")).unwrap(), b"audio");
    assert!(editor.redo());
    let rename = resources::prepare_rename(
        root,
        &editor.document_snapshot(),
        &opts,
        "art/line.png",
        "new.png",
    )
    .unwrap();
    editor.rename_resource(rename).unwrap();
    let line = &editor.document().as_json()["judgeLineList"][0];
    assert_eq!(line["Name"], "art/line.png");
    assert_eq!(line["Texture"], "art/new.png");
}

#[test]
fn invalid_collision_and_stale_renames_do_not_publish_changes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("hit.wav"), b"audio").unwrap();
    fs::write(root.join("in-use.wav"), b"keep").unwrap();
    let mut editor = editor();
    let opts = ProjectOptions::default();
    for bad in [
        "../hack.wav",
        "nested/bad.wav",
        "bad.mp3",
        "in-use.wav",
        "IN-USE.wav",
        "",
    ] {
        assert!(
            resources::prepare_rename(root, &editor.document_snapshot(), &opts, "hit.wav", bad)
                .is_err()
        );
    }
    let rename = resources::prepare_rename(
        root,
        &editor.document_snapshot(),
        &opts,
        "hit.wav",
        "new.wav",
    )
    .unwrap();
    editor
        .execute(Command::AddNote {
            line: 0,
            note: Note::default(),
        })
        .unwrap();
    assert!(editor.rename_resource(rename).is_err());
    assert!(!root.join("new.wav").exists());
    assert_eq!(fs::read(root.join("in-use.wav")).unwrap(), b"keep");
    assert_eq!(fs::read_dir(root).unwrap().count(), 2);
}

#[test]
fn unreferenced_rename_and_export_preserve_bytes_and_do_not_dirty_the_chart() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let bytes = [23, 0, 254, 217, 5];
    fs::write(root.join("old.png"), bytes).unwrap();
    let mut editor = editor();
    let rename = resources::prepare_rename(
        root,
        &editor.document_snapshot(),
        &Default::default(),
        "old.png",
        "new.png",
    )
    .unwrap();
    let undo = editor.rename_resource(rename).unwrap().unwrap();
    assert!(!root.join("old.png").exists());
    let export = resources::export(root, "new.png").unwrap();
    assert_eq!(export.name, "new.png");
    resources::undo_checked(undo, editor.document(), &Default::default()).unwrap();
    assert!(!root.join("new.png").exists());
    assert_eq!(fs::read(export.path()).unwrap(), bytes);
    assert_eq!(fs::read(root.join("old.png")).unwrap(), bytes);
    assert!(!editor.is_dirty());
    assert!(resources::export(root, "../bad.png").is_err());
}

#[test]
fn multi_import_preserves_names_rolls_back_failures_and_undo_checks_all_members() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let source = tempfile::NamedTempFile::new().unwrap();
    fs::write(source.path(), b"original").unwrap();
    let first = (source.path(), "tap.wav");
    let folder = root.join("phistudio-media");
    assert!(resources::import_many(root, &[first, (source.path(), "bad.txt")]).is_err());
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    let change = resources::import_many(root, &[first, first]).unwrap();
    assert!(folder.join("tap-2.wav").exists());
    resources::undo(change).unwrap();
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    let change = resources::import_many(root, &[first, first]).unwrap();
    fs::write(folder.join("tap-2.wav"), b"changed").unwrap();
    assert!(resources::undo(change).is_err());
    assert_eq!(fs::read(folder.join("tap.wav")).unwrap(), b"original");
    assert_eq!(fs::read(folder.join("tap-2.wav")).unwrap(), b"changed");
}

#[test]
fn late_destination_conflicts_keep_both_originals_and_leave_no_reservations() {
    for old in ["hit.wav", "unused.wav"] {
        let dir = tempfile::tempdir().unwrap();
        let assets = dir.path();
        let mut editor = editor();
        std::fs::write(assets.join(old), b"original").unwrap();
        let change = resources::prepare_rename(
            assets,
            &editor.document_snapshot(),
            &Default::default(),
            old,
            "new.wav",
        )
        .unwrap();
        std::fs::write(assets.join("new.wav"), b"keep").unwrap();
        assert!(editor.rename_resource(change).is_err());
        assert_eq!(fs::read(assets.join(old)).unwrap(), b"original");
        assert_eq!(fs::read(assets.join("new.wav")).unwrap(), b"keep");
        assert_eq!(fs::read_dir(assets).unwrap().count(), 2);
        assert!(!editor.is_dirty());
    }
}
