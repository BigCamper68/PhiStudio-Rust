use super::*;
use crate::plugins::tests::settle;
use phistudio_plugins::Status;

fn fixture() -> Value {
    let mut m = catalog::entries()[1].manifest.clone();
    m.id = "community.example".into();
    json!({
        "repository": "someone/project", "directory": "my-plugin", "revision": "a".repeat(40),
        "category": "Analysis", "sha256": "b".repeat(64), "manifest": m,
        "readme": "## Instructions\nUse **Magic**"
    })
}

fn index(items: &[Value]) -> Vec<u8> {
    serde_json::to_vec(&json!({"format":1, "plugins": items})).unwrap()
}

#[test]
fn catalog_checks_package_identity_paths_and_limits() {
    let item = fixture();
    for (field, bad) in [
        ("repository", "owner/../../repo"),
        ("directory", "../outside"),
        ("revision", "main"),
        ("sha256", "../../plugin"),
        ("category", "Unknown"),
        ("readme", " "),
        ("readme", &"x".repeat(65537)),
    ] {
        let mut changed = item.clone();
        changed[field] = json!(bad);
        assert!(source::parse(&index(&[changed])).is_none(), "{field}");
    }
    let mut native = item.clone();
    native["manifest"]["backend"]["kind"] = json!("native");
    assert!(source::parse(&index(&[native])).is_none());
    let mut collision = item.clone();
    collision["manifest"]["id"] = json!(catalog::entries()[0].manifest.id);
    assert!(source::parse(&index(&[collision])).is_none());
    assert!(source::parse(&index(&[item.clone(), item.clone()])).is_none());
    let mut future = item.clone();
    future["manifest"]["id"] = json!("community.future");
    future["manifest"]["minimum_editor"] = json!(">=9000");
    let entries = source::parse(&index(&[future, item])).unwrap();
    assert_eq!(entries.len(), 1);
    let entry = &entries[0];
    assert!(
        entry
            .url
            .ends_with(&format!("/tree/{}/my-plugin", "a".repeat(40)))
    );
    assert!(entry.search.contains("magic") && !entry.doc.is_empty());
    assert!(!entry.upgrades(&entry.manifest));
    let mut previous = entry.manifest.clone();
    previous.version = "0.0.0".parse().unwrap();
    assert!(entry.upgrades(&previous));
    previous.backend = Backend::Builtin;
    assert!(!entry.upgrades(&previous));
}

#[test]
fn rejects_modified_module() {
    let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    assert!(source::verified(b"abc", expected));
    assert!(!source::verified(b"abd", expected));
    assert!(!source::verified(b"", expected));
}

fn wait(app: &mut Workbench) {
    let deadline = Instant::now() + Duration::from_secs(40);
    while app.plugins.community.busy() {
        assert!(Instant::now() < deadline);
        app.poll_plugins();
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn refresh_failure_preserves_cached_readme_and_withdrawal_clears_it() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Workbench::new(
        phistudio_core::ChartDocument::empty("Catalog", 120.).unwrap(),
        None,
    );
    std::fs::write(
        root.path().join("community-catalog.json"),
        index(&[fixture()]),
    )
    .unwrap();
    app.plugins.community.check(Some(root.path()), false, false);
    wait(&mut app);
    app.plugins.community.start(|| ResultData::Index(None));
    wait(&mut app);
    assert!(app.plugins.community.offline);
    assert!(app.plugins.community.find("community.example").is_some());
    app.plugins
        .community
        .start(|| ResultData::Index(Some(vec![])));
    wait(&mut app);
    assert!(!app.plugins.community.offline);
    assert!(app.plugins.community.entries.is_empty());
}

#[test]
#[ignore = "requires GitHub and the published Note statistics example"]
fn live_community_install_and_activation() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Workbench::new(
        phistudio_core::ChartDocument::empty("Catalog", 120.).unwrap(),
        None,
    );
    app.workspace.root = Some(root.path().into());
    app.start_plugins(app.workspace.root.clone());
    settle(&mut app);
    app.plugins.community.check(Some(root.path()), true, true);
    wait(&mut app);
    assert!(!app.plugins.community.offline, "GitHub index unavailable");
    let id = "example.note-statistics";
    let entry = app.plugins.community.find(id).unwrap();
    assert!(entry.search.contains("histogram") && !entry.doc.is_empty());
    assert_eq!(
        entry.sha256,
        "55723e4a16d6f76e5452ab296ea355f34609871fceb552f9539cd73f002fb434"
    );
    assert!(source::cached(&root.path().join("community-catalog.json")).is_some());
    app.plugins.community.download(entry.clone(), None);
    wait(&mut app);
    settle(&mut app);
    let info = app
        .plugins
        .registry
        .plugins
        .iter()
        .find(|p| p.manifest.id == id)
        .unwrap();
    assert_eq!(info.status, Status::Disabled);
    assert_eq!(info.manifest, entry.manifest);
    app.enable_test_plugin(id.into());
    settle(&mut app);
    assert!(app.plugins.panels.keys().any(|key| key.0 == id));
    app.plugins.shutdown().unwrap();
}

#[test]
fn official_listings_do_not_reappear_from_local_assets_after_hiding() {
    let packages = catalog::entries();
    let mut snapshot: Value = serde_json::from_slice(
        &catalog::fixtures::snapshot(packages, json!({"format":1,"plugins":[fixture()]})).unwrap(),
    )
    .unwrap();
    let mut app = Workbench::new(
        phistudio_core::ChartDocument::empty("Catalog", 120.).unwrap(),
        None,
    );
    let load = |app: &mut Workbench, index: &Value| {
        app.plugins
            .community
            .load_snapshot(&serde_json::to_vec(index).unwrap())
    };
    assert!(load(&mut app, &snapshot));
    assert_eq!(app.plugins.community.entries.len(), packages.len() + 1);
    let list = snapshot["official"].as_array_mut().unwrap();
    let pos = list
        .iter()
        .position(|p| p["manifest"]["id"] == "studio.hands")
        .unwrap();
    let hidden = list.remove(pos);
    assert!(load(&mut app, &snapshot));
    assert!(app.plugins.community.find("studio.hands").is_none());
    assert!(app.plugins.community.find("studio.difficulty").is_some());
    snapshot["official"].as_array_mut().unwrap().push(hidden);
    assert!(load(&mut app, &snapshot));
    assert!(app.plugins.community.find("studio.hands").is_some());
    snapshot["official"][0]["repository"] = json!("impostor/source");
    assert!(!load(&mut app, &snapshot));
}

#[test]
#[ignore = "requires GitHub and all ten official releases matching the local build"]
fn live_official_packages_match_reviewed_bytes() {
    let entries = source::refresh(None).expect("GitHub catalog unavailable");
    let mut hashes = std::collections::HashSet::new();
    for package in catalog::entries() {
        let id = &package.manifest.id;
        let entry = entries
            .iter()
            .find(|e| e.manifest.id == *id)
            .unwrap_or_else(|| panic!("Missing {id}"));
        assert_eq!(entry.manifest, package.manifest);
        assert!(source::verified(&package.module, &entry.sha256));
        assert!(!entry.doc.is_empty());
        if hashes.insert(&entry.sha256) {
            let bytes = source::module(entry).expect("Could not verify the official module");
            assert!(bytes.as_slice() == &*package.module);
        }
    }
}
