use super::*;
use crate::touch::TouchRouter;

fn raw(events: Vec<egui::Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(900., 700.),
        )),
        events,
        ..Default::default()
    }
}
fn text_at(out: &egui::FullOutput, label: &str) -> Option<egui::Pos2> {
    out.shapes.iter().rev().find_map(|item| match &item.shape {
        egui::Shape::Text(t) if t.galley.job.text == label => {
            let point = t.pos + t.galley.rect.center().to_vec2();
            item.clip_rect.contains(point).then_some(point)
        }
        _ => None,
    })
}
fn frame(app: &mut Workbench, ctx: &egui::Context, events: Vec<egui::Event>) -> egui::FullOutput {
    crate::gui::run_headless(ctx.clone(), raw(events), |ctx| app.ui(ctx, false))
}
fn tap(app: &mut Workbench, ctx: &egui::Context, touch: &mut TouchRouter, label: &str) {
    for _ in 0..3 {
        frame(app, ctx, vec![]);
    }
    let out = frame(app, ctx, vec![]);
    let point = text_at(&out, label).unwrap_or_else(|| panic!("Missing control: {label}"));
    tap_point(app, ctx, touch, point);
}
fn tap_point(app: &mut Workbench, ctx: &egui::Context, touch: &mut TouchRouter, point: egui::Pos2) {
    for (phase, time) in [(egui::TouchPhase::Start, 0.1), (egui::TouchPhase::End, 0.2)] {
        frame(
            app,
            ctx,
            touch.event_with_context(ctx, phase, 1, point, time).0,
        );
    }
}
fn settle(app: &mut Workbench) {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        app.poll_plugins();
        if !app.plugins.working() && !app.plugins.community.busy() {
            break;
        }
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(app.error.is_none(), "{:?}", app.error);
}

#[test]
fn tables_trees_tabs_and_masked_inputs_use_real_touch_routing() {
    let ctx = egui::Context::default();
    let mut touch = TouchRouter::default();
    let mut widgets = vec![Widget::Tabs {
        id: "pages".into(),
        selected: "table".into(),
        tabs: vec![
            UiTab {
                id: "table".into(),
                title: "Results".into(),
                children: vec![Widget::Table {
                    id: "results".into(),
                    columns: vec!["Name".into(), "Value".into()],
                    rows: vec![TableRow {
                        id: "r1".into(),
                        cells: vec!["First result".into(), "42".into()],
                    }],
                    selected: None,
                    height: 180.,
                }],
            },
            UiTab {
                id: "tree".into(),
                title: "Resources".into(),
                children: vec![
                    Widget::Tree {
                        id: "files".into(),
                        nodes: vec![TreeNode {
                            id: "root".into(),
                            text: "Project files".into(),
                            expanded: true,
                            children: vec![TreeNode {
                                id: "music".into(),
                                text: "Music file".into(),
                                children: vec![],
                                expanded: false,
                            }],
                        }],
                        selected: None,
                    },
                    Widget::Password {
                        id: "token".into(),
                        text: "Token".into(),
                        value: "canary-private-value".into(),
                    },
                ],
            },
        ],
    }];
    let mut events = vec![];
    let mut paint = |input| {
        crate::gui::run_headless(ctx.clone(), raw(input), |ctx| {
            crate::scroll::begin_frame(ctx);
            ctx.root_ui(|root| {
                egui::CentralPanel::default_margins().show(root, |ui| {
                    super::super::widgets::show(
                        ui,
                        "panel",
                        &mut widgets,
                        &mut events,
                        &Default::default(),
                        Default::default(),
                    )
                })
            });
        })
    };
    for label in ["First result", "Resources", "Music file"] {
        for _ in 0..3 {
            paint(vec![]);
        }
        let point = text_at(&paint(vec![]), label).unwrap();
        for (phase, time) in [(egui::TouchPhase::Start, 0.1), (egui::TouchPhase::End, 0.2)] {
            paint(touch.event_with_context(&ctx, phase, 1, point, time).0);
        }
    }
    let out = paint(vec![]);
    assert!(out.shapes.iter().all(|s|!matches!(&s.shape,egui::Shape::Text(t) if t.galley.job.text.contains("canary-private-value"))));
    assert!(
        events
            .iter()
            .any(|(e, _)| e.widget == "results" && e.value == json!("r1"))
    );
    assert!(
        events
            .iter()
            .any(|(e, _)| e.widget == "pages" && e.value == json!("tree"))
    );
    assert!(
        events
            .iter()
            .any(|(e, _)| e.widget == "files" && e.value == json!("music"))
    );
    assert!(!format!("{widgets:?}").contains("canary-private-value"));
}

struct DialogPeer;
impl Plugin for DialogPeer {
    fn call(&mut self, request: &Request) -> Result<Response, String> {
        let version = request
            .context()
            .map_or(DocumentVersion::default(), |c| c.version);
        Ok(match request {
            Request::Activate { .. } => Response {
                contributions: vec![
                    Contribution::Panel {
                        id: "confirm".into(),
                        title: "Confirm changes".into(),
                        location: PanelLocation::Window,
                        snapshot: false,
                    },
                    Contribution::Command {
                        id: "open".into(),
                        title: "Open dialog".into(),
                        shortcut: None,
                        snapshot: false,
                    },
                ],
                effects: vec![
                    Effect::Panel {
                        id: "confirm".into(),
                        widgets: vec![Widget::Label {
                            text: "Dialog body".into(),
                        }],
                    },
                    Effect::Dialog {
                        panel: "confirm".into(),
                        open: true,
                        version,
                    },
                ],
                ..Default::default()
            },
            Request::Command { .. } | Request::Ui { .. } => Response {
                effects: vec![Effect::Dialog {
                    panel: "confirm".into(),
                    open: true,
                    version,
                }],
                ..Default::default()
            },
            _ => Response::default(),
        })
    }
}
#[test]
fn dialogs_require_user_actions_close_on_back_and_reject_stale_document_contexts() {
    let manifest:Manifest=serde_json::from_value(json!({"api":1,"id":"test.dialog","name":"Dialog","version":"1.0.0","backend":{"kind":"builtin"},"capabilities":["ui"]})).unwrap();
    let mut app = Workbench::new(ChartDocument::empty("Dialog", 120.).unwrap(), None);
    app.plugins.runtime = Some(
        Runtime::spawn(
            None,
            vec![Builtin {
                manifest,
                enabled: true,
                create: Arc::new(|| Box::new(DialogPeer)),
            }],
        )
        .unwrap(),
    );
    app.plugins.pending.insert(0, None);
    settle(&mut app);
    assert!(!app.plugin_dialog_modal());
    app.plugin_command("test.dialog", "open", Value::Null);
    settle(&mut app);
    assert!(app.plugin_dialog_modal());
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&mut app, &ctx, vec![]);
    }
    assert!(text_at(&frame(&mut app, &ctx, vec![]), "Dialog body").is_some());
    app.back();
    settle(&mut app);
    assert!(
        !app.plugin_dialog_modal(),
        "Close acknowledgement cannot reopen the dialog"
    );
    app.plugin_command("test.dialog", "open", Value::Null);
    settle(&mut app);
    let version = app.plugin_version();
    app.editor
        .apply_patch(
            version.revision,
            "Change document".into(),
            vec![PatchOperation::Replace {
                path: "/META/name".into(),
                value: json!("Changed"),
            }],
        )
        .unwrap();
    settle(&mut app);
    assert!(!app.plugin_dialog_modal());
    app.plugin_command("test.dialog", "open", Value::Null);
    settle(&mut app);
    assert!(app.plugin_dialog_modal());
    app.plugin_action(Action::Reload);
    settle(&mut app);
    assert!(!app.plugin_dialog_modal());
    assert_eq!(
        app.plugins.registry.plugins[0].status,
        phistudio_plugins::Status::Enabled
    );
    app.plugins.shutdown().unwrap();
}

#[test]
fn manager_touch_consent_can_deny_access_and_revoke_an_enabled_external_package() {
    let source = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    std::fs::write(source.path().join("manifest.json"),serde_json::to_vec(&json!({"api":1,"id":"test.review","name":"Review","version":"1.0.0","backend":{"kind":"wasm","entry":"plugin.wasm"},"capabilities":["document_read","services"]})).unwrap()).unwrap();
    let module = wat::parse_str(
        r#"(module (memory (export "memory") 1) (data (i32.const 1024) "{}")
        (func (export "phistudio_api_version") (result i32) i32.const 1)
        (func (export "phistudio_alloc") (param i32) (result i32) i32.const 8192)
        (func (export "phistudio_free") (param i32 i32))
        (func (export "phistudio_call") (param i32 i32) (result i64) i64.const 8589935616))"#,
    )
    .unwrap();
    std::fs::write(source.path().join("plugin.wasm"), module).unwrap();
    let mut app = Workbench::new(ChartDocument::empty("Permissions", 120.).unwrap(), None);
    app.workspace.root = Some(root.path().into());
    app.start_plugins(Some(root.path().into()));
    settle(&mut app);
    app.install_plugin(MediaFile::new(source.path().into(), "Review".into(), false));
    settle(&mut app);
    app.show_projects = true;
    app.plugins.open = true;
    let ctx = egui::Context::default();
    let mut touch = TouchRouter::default();
    tap(&mut app, &ctx, &mut touch, "Enable plugin");
    assert!(app.plugins.permissions_open());
    assert!(app.plugins.registry.plugins[0].granted.is_empty());
    tap(&mut app, &ctx, &mut touch, "Read chart");
    tap(&mut app, &ctx, &mut touch, "Apply and enable");
    settle(&mut app);
    let info = &app.plugins.registry.plugins[0];
    assert_eq!(info.status, phistudio_plugins::Status::Enabled);
    assert!(!info.granted.contains(&Capability::DocumentRead));
    assert!(info.granted.contains(&Capability::Services));
    tap(&mut app, &ctx, &mut touch, "More…");
    tap(&mut app, &ctx, &mut touch, "Plugin permissions");
    tap(&mut app, &ctx, &mut touch, "Revoke permissions");
    settle(&mut app);
    assert_eq!(
        app.plugins.registry.plugins[0].status,
        phistudio_plugins::Status::Disabled
    );
    assert!(app.plugins.registry.plugins[0].granted.is_empty());
    tap(&mut app, &ctx, &mut touch, "Enable plugin");
    assert!(app.plugins.permissions_open());
    app.back();
    assert!(!app.plugins.permissions_open() && app.plugins.open);
    app.plugins.shutdown().unwrap();
}

#[test]
fn same_version_catalog_fix_replaces_active_install_and_requests_new_consent() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Workbench::new(ChartDocument::empty("Update", 120.).unwrap(), None);
    app.workspace.root = Some(root.path().to_owned());
    app.start_plugins(app.workspace.root.clone());
    settle(&mut app);
    catalog::fixtures::seed(&mut app);
    let entry = catalog::entries()
        .iter()
        .find(|e| e.manifest.id == "studio.hands")
        .unwrap();
    let mut legacy = entry.manifest.clone();
    legacy.capabilities.remove(&Capability::Services);
    app.plugin_action(Action::Catalog {
        manifest: Box::new(legacy),
        module: entry.module.to_vec().into(),
        update: false,
    });
    settle(&mut app);
    app.enable_test_plugin(entry.manifest.id.clone());
    settle(&mut app);
    app.show_projects = true;
    app.plugins.open = true;
    let ctx = egui::Context::default();
    let mut touch = TouchRouter::default();
    tap(&mut app, &ctx, &mut touch, "Update plugin");
    settle(&mut app);
    let info = &app.plugins.registry.plugins[0];
    assert_eq!(info.manifest, entry.manifest);
    assert_eq!(info.status, phistudio_plugins::Status::Disabled);
    assert!(info.granted.is_empty());
    assert!(
        !app.plugins
            .community
            .find(&info.manifest.id)
            .unwrap()
            .upgrades(&info.manifest)
    );
    tap(&mut app, &ctx, &mut touch, "Enable plugin");
    assert!(app.plugins.permissions_open());
    for _ in 0..3 {
        frame(&mut app, &ctx, vec![]);
    }
    let modal = egui::Id::unique("plugin-permissions-modal");
    let title = text_at(&frame(&mut app, &ctx, vec![]), "Plugin permissions").unwrap();
    let center = ctx.viewport_rect().center();
    assert!((title.x - center.x).abs() < 1.);
    assert_eq!(ctx.layer_id_at(center).unwrap().id, modal);
    for (phase, pos, time) in [
        (egui::TouchPhase::Start, title, 0.3),
        (egui::TouchPhase::Move, title + egui::vec2(140., 80.), 0.4),
        (egui::TouchPhase::End, title + egui::vec2(140., 80.), 0.5),
    ] {
        frame(
            &mut app,
            &ctx,
            touch.event_with_context(&ctx, phase, 1, pos, time).0,
        );
    }
    assert_eq!(
        text_at(&frame(&mut app, &ctx, vec![]), "Plugin permissions"),
        Some(title)
    );
    tap(&mut app, &ctx, &mut touch, "Apply and enable");
    settle(&mut app);
    assert!(
        app.plugins.registry.plugins[0]
            .granted
            .contains(&Capability::Services)
    );
    tap(&mut app, &ctx, &mut touch, "Diagnostics");
    let out = frame(&mut app, &ctx, vec![]);
    assert!(text_at(&out, "studio.hands").is_some());
    tap(
        &mut app,
        &ctx,
        &mut touch,
        &format!("Catalog  {}", catalog::entries().len()),
    );
    assert!(text_at(&frame(&mut app, &ctx, vec![]), "All categories").is_some());
    app.plugins.shutdown().unwrap();
}

#[test]
fn catalog_row_opens_a_profile_and_back_keeps_the_filtered_list() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Workbench::new(ChartDocument::empty("Catalog", 120.).unwrap(), None);
    app.workspace.root = Some(root.path().to_owned());
    app.start_plugins(app.workspace.root.clone());
    settle(&mut app);
    app.show_projects = true;
    app.plugins.open = true;
    let ctx = egui::Context::default();
    let mut touch = TouchRouter::default();
    catalog::fixtures::seed(&mut app);
    tap(&mut app, &ctx, &mut touch, "Plugin catalog");
    // The filter and some list rows share the category label.
    let mut list = frame(&mut app, &ctx, vec![]);
    list.shapes.reverse();
    let filter = text_at(&list, "Analysis").unwrap();
    tap_point(&mut app, &ctx, &mut touch, filter);
    let list = frame(&mut app, &ctx, vec![]);
    let title = text_at(&list, "Plugins").unwrap();
    let search = text_at(&list, "Search plugins…").unwrap();
    let close = text_at(&list, "×").unwrap();
    assert!(title.x < search.x && search.x < close.x && close.x > 830.);
    assert!((title.y - search.y).abs() < 3. && (title.y - close.y).abs() < 3.);
    assert!(text_at(&list, "Preview").is_none());
    assert!(text_at(&list, "Pattern Studio").is_none());
    tap(&mut app, &ctx, &mut touch, "Hand Analyzer");
    let profile = frame(&mut app, &ctx, vec![]);
    assert!(text_at(&profile, "About plugin").is_some());
    assert!(text_at(&profile, "Search plugins…").is_none());
    tap(&mut app, &ctx, &mut touch, "Install plugin");
    settle(&mut app);
    tap(&mut app, &ctx, &mut touch, "Enable plugin");
    assert!(app.plugins.permissions_open());
    app.back();
    assert!(!app.plugins.permissions_open());
    tap(&mut app, &ctx, &mut touch, "Remove plugin");
    app.back();
    assert!(app.plugins.manager.page.is_some());
    app.back();
    let list = frame(&mut app, &ctx, vec![]);
    assert!(app.plugins.open && app.plugins.manager.page.is_none());
    assert!(text_at(&list, "Pattern Studio").is_none());
    assert!(text_at(&list, "Hand Analyzer").is_some());
    tap(&mut app, &ctx, &mut touch, "More…");
    tap(&mut app, &ctx, &mut touch, "About plugin");
    tap(&mut app, &ctx, &mut touch, "×");
    assert!(app.plugins.open && app.plugins.manager.page.is_none());
    tap(&mut app, &ctx, &mut touch, "×");
    assert!(app.show_projects && !app.plugins.open);
    app.plugins.shutdown().unwrap();
}

#[test]
fn compact_catalog_keeps_search_close_and_first_row_visible() {
    use crate::i18n::{Scope, tr};
    let root = tempfile::tempdir().unwrap();
    let mut app = Workbench::new(ChartDocument::empty("Compact", 120.).unwrap(), None);
    app.workspace.root = Some(root.path().to_owned());
    app.start_plugins(app.workspace.root.clone());
    settle(&mut app);
    app.show_projects = true;
    app.plugins.open = true;
    catalog::fixtures::seed(&mut app);
    app.plugins.manager.tab = manager::Tab::Catalog;
    for language in phistudio_core::Language::ALL {
        let ctx = egui::Context::default();
        app.options.language = language;
        let _language = Scope::enter(language);
        for size in [egui::vec2(420., 290.), egui::vec2(1016., 480.)] {
            let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let render = |app: &mut Workbench| {
                crate::gui::run_headless(
                    ctx.clone(),
                    egui::RawInput {
                        screen_rect: Some(bounds),
                        ..Default::default()
                    },
                    |ctx| app.ui(ctx, false),
                )
            };
            render(&mut app);
            let out = render(&mut app);
            let at = |key: &str| {
                out.shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.job.text == tr(key) => {
                            let point = t.pos + t.galley.rect.center().to_vec2();
                            (bounds.contains(point) && s.clip_rect.contains(point)).then_some(point)
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("{language:?} {size:?} missing {key}"))
            };
            let close = at("×");
            assert!(close.x > size.x - 60. && (at("Search plugins…").y - close.y).abs() < 3.);
            let more = at("More…");
            assert!(at("Chart Linter").x < more.x && more.y > close.y);
            if size.x > 800. {
                assert!((at("Install plugin").y - more.y).abs() < 1.);
            }
        }
    }
    app.plugins.shutdown().unwrap();
}
