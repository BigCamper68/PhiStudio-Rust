use super::*;
use phistudio_core::ChartDocument;
use phistudio_plugins::{Builtin, Runtime};
use phistudio_sdk::*;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

struct Extension {
    explicit_menu: bool,
    buttons: Option<Vec<EditorButton>>,
}
impl Plugin for Extension {
    fn call(&mut self, request: &Request) -> Result<Response, String> {
        Ok(match request {
            Request::Activate { .. } => {
                let mut response = Response {
                    contributions: vec![
                        Contribution::Panel {
                            id: "view".into(),
                            title: "Menu fixture panel".into(),
                            location: PanelLocation::Window,
                            snapshot: false,
                        },
                        Contribution::Menu {
                            id: "open".into(),
                            title: "Menu fixture panel".into(),
                            location: EditorMenu::File,
                            panel: "view".into(),
                        },
                        Contribution::Track {
                            id: "track".into(),
                            title: "Menu fixture track".into(),
                        },
                        Contribution::Command {
                            id: "run".into(),
                            title: "Hidden loader command".into(),
                            shortcut: None,
                            snapshot: false,
                        },
                    ],
                    effects: vec![Effect::Panel {
                        id: "view".into(),
                        widgets: vec![Widget::Label {
                            text: "Panel payload".into(),
                        }],
                    }],
                    ..Default::default()
                };
                if !self.explicit_menu {
                    response
                        .contributions
                        .retain(|c| !matches!(c, Contribution::Menu { .. }));
                }
                if let Some(buttons) = &self.buttons {
                    response.contributions.push(Contribution::Buttons {
                        buttons: buttons.clone(),
                    });
                    response.contributions.push(Contribution::Tool {
                        id: "stamp".into(),
                        title: "Automatic stamp".into(),
                        surfaces: default_input_surfaces(),
                        buttons: default_input_buttons(),
                        gesture: ToolGesture::default(),
                    });
                }
                response
            }
            Request::Command { .. } => Response {
                effects: vec![Effect::Panel {
                    id: "view".into(),
                    widgets: vec![Widget::Label {
                        text: "Updated payload".into(),
                    }],
                }],
                ..Default::default()
            },
            _ => Response::default(),
        })
    }
}
fn fixture() -> Workbench {
    fixture_with_menu(true)
}
fn fixture_with_menu(explicit_menu: bool) -> Workbench {
    fixture_with_buttons(explicit_menu, None)
}
fn fixture_with_buttons(explicit_menu: bool, buttons: Option<Vec<EditorButton>>) -> Workbench {
    let manifest=serde_json::from_value(json!({"api":1,"id":"test.menu","name":"Menu fixture","version":"1.0.0","backend":{"kind":"builtin"},"capabilities":["ui","timeline"],"settings":{"flag":{"kind":"bool","title":"Hidden loader setting","default":false}}})).unwrap();
    let mut manifest: Manifest = manifest;
    if buttons.is_some() {
        manifest.capabilities.insert(Capability::Input);
    }
    if !explicit_menu {
        manifest.name = "Menu fixture panel".into();
    }
    let mut app = Workbench::new(ChartDocument::empty("Menus", 120.).unwrap(), None);
    app.plugins.runtime = Some(
        Runtime::spawn(
            None,
            vec![Builtin {
                manifest,
                enabled: true,
                create: Arc::new(move || {
                    Box::new(Extension {
                        explicit_menu,
                        buttons: buttons.clone(),
                    })
                }),
            }],
        )
        .unwrap(),
    );
    app.plugins.pending.insert(0, None);
    settle(&mut app);
    app
}

#[test]
fn legacy_file_actions_are_distinct_from_the_window_entry() {
    let mut app = fixture_with_menu(false);
    let ctx = egui::Context::default();
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, "Windows");
    assert!(visible(
        &frame(&mut app, &ctx, vec![]),
        "Menu fixture panel"
    ));
    click(&mut app, &ctx, "Windows");
    click(&mut app, &ctx, "File");
    let output = frame(&mut app, &ctx, vec![]);
    assert!(!visible(&output, "Menu fixture panel"));
    assert!(visible(&output, "Menu fixture panel · More…"));
    click(&mut app, &ctx, "Menu fixture panel · More…");
    assert!(visible(
        &frame(&mut app, &ctx, vec![]),
        "Hidden loader command"
    ));
    assert!(!app.plugins.panels[&("test.menu".into(), "view".into())].open);
    app.plugins.shutdown().unwrap();
}

#[test]
fn legacy_file_actions_remain_open_after_a_touch_and_accept_commands() {
    for batched in [false, true] {
        let mut app = fixture_with_menu(false);
        let ctx = egui::Context::default();
        let mut touch = crate::touch::TouchRouter::default();
        tap(&mut app, &ctx, &mut touch, "File", batched);
        tap(
            &mut app,
            &ctx,
            &mut touch,
            "Menu fixture panel · More…",
            batched,
        );
        for _ in 0..12 {
            frame(&mut app, &ctx, vec![]);
        }
        assert!(
            visible(&frame(&mut app, &ctx, vec![]), "Hidden loader command"),
            "The actions disappeared after lifting the finger (batched: {batched})"
        );
        tap(&mut app, &ctx, &mut touch, "Hidden loader command", batched);
        settle(&mut app);
        let panel = &app.plugins.panels[&("test.menu".into(), "view".into())];
        assert!(matches!(&panel.widgets[0], Widget::Label { text } if text == "Updated payload"));
        assert!(!panel.open);
        assert!(!visible(
            &frame(&mut app, &ctx, vec![]),
            "Menu fixture panel · More…"
        ));
        app.plugins.shutdown().unwrap();
    }
}

#[test]
#[ignore = "requires the archived Chart Linter 0.1.0 ZIP"]
fn archived_chart_linter_010_exposes_its_file_actions_and_windows_panel() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Workbench::new(ChartDocument::empty("Legacy linter", 120.).unwrap(), None);
    app.start_plugins(Some(root.path().into()));
    settle(&mut app);
    let package = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/plugins/chart-linter-0.1.0.zip");
    app.install_plugin(MediaFile::new(package, "Chart Linter".into(), false));
    settle(&mut app);
    app.enable_test_plugin("phistudio.chart-linter".into());
    settle(&mut app);
    let info = &app.plugins.registry.plugins[0];
    assert_eq!(info.manifest.version.to_string(), "0.1.0");
    assert_eq!(info.status, phistudio_plugins::Status::Enabled);
    assert!(
        !info
            .contributions
            .iter()
            .any(|c| matches!(c, Contribution::Menu { .. }))
    );
    let ctx = egui::Context::default();
    click(&mut app, &ctx, "File");
    assert!(visible(
        &frame(&mut app, &ctx, vec![]),
        "Chart Linter · More…"
    ));
    click(&mut app, &ctx, "Chart Linter · More…");
    assert!(visible(
        &frame(&mut app, &ctx, vec![]),
        "Chart Linter: scan chart"
    ));
    click(&mut app, &ctx, "File");
    click(&mut app, &ctx, "Windows");
    click(&mut app, &ctx, "Chart Linter");
    assert!(app.plugins.panels[&("phistudio.chart-linter".into(), "report".into())].open);
    app.plugins
        .panels
        .get_mut(&("phistudio.chart-linter".into(), "report".into()))
        .unwrap()
        .open = false;
    let ctx = egui::Context::default();
    let size = egui::vec2(800., 360.);
    let mut touch = crate::touch::TouchRouter::default();
    tap_at_size(&mut app, &ctx, &mut touch, "File", true, size);
    assert!(crate::scroll::at(&ctx, egui::pos2(100., 260.)).is_some());
    for (phase, y, time) in [
        (egui::TouchPhase::Start, 260., 0.3),
        (egui::TouchPhase::Move, 70., 0.5),
        (egui::TouchPhase::End, 70., 0.6),
    ] {
        let events = touch
            .event_with_context(&ctx, phase, 1, egui::pos2(100., y), time)
            .0;
        frame_at_size(&mut app, &ctx, events, size);
    }
    tap_at_size(
        &mut app,
        &ctx,
        &mut touch,
        "Chart Linter · More…",
        true,
        size,
    );
    for _ in 0..12 {
        frame_at_size(&mut app, &ctx, vec![], size);
    }
    assert!(visible(
        &frame_at_size(&mut app, &ctx, vec![], size),
        "Chart Linter: scan chart"
    ));
    tap_at_size(
        &mut app,
        &ctx,
        &mut touch,
        "Chart Linter: scan chart",
        true,
        size,
    );
    settle(&mut app);
    assert!(!app.plugins.panels[&("phistudio.chart-linter".into(), "report".into())].open);
    app.plugins.shutdown().unwrap();
}

#[test]
fn opening_a_cached_window_does_not_wait_for_worker_commands() {
    let mut app = fixture();
    let ctx = egui::Context::default();
    app.plugins.pending.insert(u64::MAX, None);
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, "File");
    click(&mut app, &ctx, "Menu fixture panel");
    assert!(app.plugins.panels[&("test.menu".into(), "view".into())].open);
    app.plugins.pending.remove(&u64::MAX);
    app.plugins.shutdown().unwrap();
}
fn settle(app: &mut Workbench) {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        app.poll_plugins();
        if !app.plugins.working() {
            break;
        }
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(app.error.is_none(), "{:?}", app.error);
}
fn frame(app: &mut Workbench, ctx: &egui::Context, events: Vec<egui::Event>) -> egui::FullOutput {
    frame_at_size(app, ctx, events, egui::vec2(1000., 720.))
}
fn frame_at_size(
    app: &mut Workbench,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    size: egui::Vec2,
) -> egui::FullOutput {
    crate::gui::run_headless(
        ctx.clone(),
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        },
        |ctx| app.ui(ctx, false),
    )
}
fn visible(output: &egui::FullOutput, label: &str) -> bool {
    output.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.job.text==label && s.clip_rect.intersects(egui::Rect::from_min_size(t.pos,t.galley.size()))))
}
fn click(app: &mut Workbench, ctx: &egui::Context, label: &str) {
    click_at_size(app, ctx, label, egui::vec2(1000., 720.));
}
fn click_at_size(app: &mut Workbench, ctx: &egui::Context, label: &str, size: egui::Vec2) {
    let point = control_at_size(app, ctx, label, size);
    for pressed in [true, false] {
        frame_at_size(
            app,
            ctx,
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            size,
        );
    }
}
fn control_at_size(
    app: &mut Workbench,
    ctx: &egui::Context,
    label: &str,
    size: egui::Vec2,
) -> egui::Pos2 {
    frame_at_size(app, ctx, vec![], size);
    let output = frame_at_size(app, ctx, vec![], size);
    output
        .shapes
        .iter()
        .rev()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.job.text == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                s.clip_rect.contains(p).then_some(p)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing menu control: {label}"))
}
fn tap(
    app: &mut Workbench,
    ctx: &egui::Context,
    touch: &mut crate::touch::TouchRouter,
    label: &str,
    batched: bool,
) {
    tap_at_size(app, ctx, touch, label, batched, egui::vec2(1000., 720.));
}
fn tap_at_size(
    app: &mut Workbench,
    ctx: &egui::Context,
    touch: &mut crate::touch::TouchRouter,
    label: &str,
    batched: bool,
    size: egui::Vec2,
) {
    let point = control_at_size(app, ctx, label, size);
    let mut events = touch
        .event_with_context(ctx, egui::TouchPhase::Start, 1, point, 0.1)
        .0;
    if !batched {
        frame_at_size(app, ctx, std::mem::take(&mut events), size);
    }
    events.extend(
        touch
            .event_with_context(ctx, egui::TouchPhase::End, 1, point, 0.2)
            .0,
    );
    frame_at_size(app, ctx, events, size);
}

#[test]
fn windows_stay_closed_after_enable_reload_and_background_panel_updates() {
    let mut app = fixture();
    let key = ("test.menu".into(), "view".into());
    assert!(!app.plugins.panels[&key].open);
    let origin = app.plugins.registry.plugins[0].origin.clone().unwrap();
    app.open_plugin_panel(&origin, "view");
    assert!(app.plugins.panels[&key].open);
    app.plugins.panels.get_mut(&key).unwrap().open = false;
    app.plugin_command("test.menu", "run", Value::Null);
    settle(&mut app);
    assert!(!app.plugins.panels[&key].open);
    app.open_plugin_panel(&origin, "view");
    app.plugin_action(Action::Reload);
    settle(&mut app);
    assert!(!app.plugins.panels[&key].open);
    app.open_plugin_panel(&origin, "view");
    assert!(
        !app.plugins.panels[&key].open,
        "Old menu owners cannot open reloaded views"
    );
    app.plugin_action(Action::Disable("test.menu".into()));
    settle(&mut app);
    app.enable_test_plugin("test.menu".into());
    settle(&mut app);
    assert!(!app.plugins.panels[&key].open);
    let ctx = egui::Context::default();
    frame(&mut app, &ctx, vec![]);
    assert!(app.plugins.rendering.tracks.values().all(|v| !v.open));
    app.plugins.shutdown().unwrap();
}

#[test]
fn editor_file_opens_the_panel_and_loader_only_appears_in_projects() {
    let mut app = fixture();
    let ctx = egui::Context::default();
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, "Windows");
    let output = frame(&mut app, &ctx, vec![]);
    assert!(!visible(&output, "Plugins"));
    assert!(!visible(&output, "Menu fixture panel"));
    click(&mut app, &ctx, "Windows");
    click(&mut app, &ctx, "File");
    assert!(visible(
        &frame(&mut app, &ctx, vec![]),
        "Menu fixture panel"
    ));
    click(&mut app, &ctx, "Menu fixture panel");
    assert!(app.plugins.panels[&("test.menu".into(), "view".into())].open);
    frame(&mut app, &ctx, vec![]);
    assert!(visible(&frame(&mut app, &ctx, vec![]), "Panel payload"));
    app.show_projects = true;
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, "Plugins");
    let output = frame(&mut app, &ctx, vec![]);
    assert!(visible(&output, "Disable plugin"));
    assert!(!visible(&output, "Menu fixture panel"));
    assert!(!visible(&output, "Hidden loader command"));
    assert!(!visible(&output, "Hidden loader setting"));
    assert!(!visible(&output, "Menu fixture track"));
    app.back();
    assert!(app.show_projects && !app.plugins.open);
    app.back();
    assert!(!app.show_projects);
    assert!(app.plugins.panels[&("test.menu".into(), "view".into())].open);
    frame(&mut app, &ctx, vec![]);
    assert!(!app.plugins.open);
    app.plugins.shutdown().unwrap();
}

#[test]
fn docking_a_plugin_retains_its_view_and_remembers_placement() {
    let mut app = fixture();
    let key = ("test.menu".to_string(), "view".to_string());
    let origin = app.plugins.panels[&key].origin.clone();
    app.open_plugin_panel(&origin, "view");
    assert!(app.plugins.panels[&key].open);
    app.dock_plugin_panel(key.0.clone(), key.1.clone());
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&mut app, &ctx, vec![]);
    }
    assert!(visible(&frame(&mut app, &ctx, vec![]), "Panel payload"));
    assert!(!app.plugins.panels[&key].open);
    let prefs = app.preferences();
    app.panel_back();
    app.float_plugin_panel();
    assert!(app.plugins.panels[&key].open);
    app.apply_preferences(&prefs);
    app.open_plugin_panel(&origin, "view");
    assert_eq!(
        app.windows.dock.current(),
        Some(crate::workbench::Panel::Plugin)
    );
    assert!(!app.plugins.panels[&key].open);
}

#[test]
fn plugin_workspace_renders_in_place_of_the_timeline_and_back_restores_it() {
    let mut app = fixture();
    let ctx = egui::Context::default();
    app.plugins.workspace_panel = Some(("test.menu".into(), "view".into()));
    for _ in 0..2 {
        frame(&mut app, &ctx, vec![]);
    }
    assert!(visible(&frame(&mut app, &ctx, vec![]), "Panel payload"));
    assert!(!app.timeline.area.is_positive());
    assert!(app.plugins.close_top(true));
    frame(&mut app, &ctx, vec![]);
    assert!(app.timeline.area.is_positive());
}

#[test]
#[ignore = "build examples/plugins/editor-shell/plugin.wasm first"]
fn installed_editor_shell_rotates_and_releases_native_views() {
    let root = tempfile::tempdir().unwrap();
    let source = tempfile::tempdir().unwrap();
    for file in ["manifest.json", "plugin.wasm"] {
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../examples/plugins/editor-shell")
                .join(file),
            source.path().join(file),
        )
        .unwrap();
    }
    let mut app = Workbench::new(ChartDocument::empty("Studio", 120.).unwrap(), None);
    app.workspace.root = Some(root.path().into());
    app.start_plugins(Some(root.path().into()));
    settle(&mut app);
    app.install_plugin(MediaFile::new(
        source.path().into(),
        "Studio Layout".into(),
        false,
    ));
    settle(&mut app);
    let id = "example.editor-shell";
    app.enable_test_plugin(id.into());
    settle(&mut app);
    assert!(app.plugins.layout.is_none());
    let ctx = egui::Context::default();
    let open = |app: &mut Workbench| {
        app.plugin_command(id, "open", Value::Null);
        settle(app);
        assert!(app.plugins.layout.is_some());
    };
    open(&mut app);
    assert!(app.shell_allows_portrait());
    for size in [
        egui::vec2(768., 460.),
        egui::vec2(390., 820.),
        egui::vec2(1000., 720.),
    ] {
        frame_at_size(&mut app, &ctx, vec![], size);
        let output = frame_at_size(&mut app, &ctx, vec![], size);
        assert!(visible(&output, "Studio"));
        assert!(
            app.timeline.area.is_positive() && app.preview.rect.is_positive(),
            "{:?} {:?}",
            app.timeline.area,
            app.preview.rect
        );
        assert!(!app.timeline.area.intersects(app.preview.rect));
        if size.x > size.y {
            assert!(app.timeline.area.left() > app.preview.rect.right())
        } else {
            assert!(app.timeline.area.top() > app.preview.rect.bottom())
        }
    }
    click(&mut app, &ctx, "Pad");
    assert!(visible(&frame(&mut app, &ctx, vec![]), "Curve pad"));
    settle(&mut app);
    click(&mut app, &ctx, "×");
    assert!(!app.shell_allows_portrait());
    assert!(app.plugins.layout.is_none());
    assert!(visible(&frame(&mut app, &ctx, vec![]), "File"));
    open(&mut app);
    assert!(app.plugin_key(
        egui::Key::L,
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT
    ));
    settle(&mut app);
    assert!(app.plugins.layout.is_none());
    open(&mut app);
    app.plugin_action(Action::Disable(id.into()));
    frame(&mut app, &ctx, vec![]);
    assert!(app.plugins.layout.is_none());
    settle(&mut app);
    assert!(!app.editor.is_dirty());
    app.plugins.shutdown().unwrap();
}

#[test]
fn editor_layout_relocates_native_controls_and_back_restores_the_document() {
    let mut app = fixture();
    let owner = app.plugins.registry.plugins[0].origin.clone().unwrap();
    let ctx = egui::Context::default();
    let mut layout = EditorLayout::default();
    layout.root.hide(NativeView::Header);
    layout.root.dock(NativeView::Toolbar, DockSide::Top, 64.);
    layout.root.dock(NativeView::Sidebar, DockSide::Left, 256.);
    let original = app.plugin_version();
    app.install_editor_layout(owner, Some(Box::new(layout)));
    let output = frame(&mut app, &ctx, vec![]);
    assert!(!visible(&output, "File"));
    assert!(app.timeline.area.left() >= 256.);
    assert!(app.timeline.area.top() >= 64.);
    app.back();
    assert!(app.plugins.layout.is_none());
    assert!(visible(&frame(&mut app, &ctx, vec![]), "File"));
    assert_eq!(app.plugin_version(), original);
    assert!(!app.close_requested);
    app.plugins.shutdown().unwrap();
}

#[test]
fn empty_button_list_suppresses_automatic_entries_but_respects_explicit_menus() {
    for explicit in [false, true] {
        let mut app = fixture_with_buttons(explicit, Some(vec![]));
        let ctx = egui::Context::default();
        assert_eq!(
            app.plugins.registry.plugins[0].editor_buttons(),
            Some([].as_slice())
        );
        for label in ["File", "Windows"] {
            click(&mut app, &ctx, label);
            let out = frame(&mut app, &ctx, vec![]);
            assert_eq!(
                visible(&out, "Menu fixture panel"),
                explicit && label == "File"
            );
            assert!(!visible(&out, "Menu fixture panel · More…"));
            assert!(!visible(&out, "Menu fixture track"));
            click(&mut app, &ctx, label);
        }
        app.open_panel(crate::workbench::Panel::Tools);
        let out = frame(&mut app, &ctx, vec![]);
        assert!(!visible(&out, "Plugins"));
        assert!(!visible(&out, "Automatic stamp"));
        app.plugins.shutdown().unwrap();
    }
}

#[test]
fn buttons_are_placed_in_order_and_dispatch_owned_targets() {
    use ButtonLocation::*;
    let command = ButtonTarget::Command { id: "run".into() };
    let buttons = [
        ("second", SidebarAfterPreview, 20, command.clone()),
        ("first", SidebarAfterPreview, -1, command.clone()),
        ("above", SidebarBeforePreview, 0, command.clone()),
        ("left", ToolbarBeforeTools, 0, command.clone()),
        ("right", ToolbarAfterTools, 0, command.clone()),
        ("inspect", Inspector, 0, command),
        ("stamp", Tools, 0, ButtonTarget::Tool { id: "stamp".into() }),
        ("view", File, 0, ButtonTarget::Panel { id: "view".into() }),
        (
            "track",
            Windows,
            0,
            ButtonTarget::Track { id: "track".into() },
        ),
    ]
    .into_iter()
    .map(|(id, location, order, target)| EditorButton {
        id: id.into(),
        title: format!("btn-{id}"),
        location,
        order,
        target,
    })
    .collect();
    let mut app = fixture_with_buttons(false, Some(buttons));
    let ctx = egui::Context::default();
    let size = egui::vec2(1250., 720.);
    let mut at = |label| control_at_size(&mut app, &ctx, label, size);
    assert!(at("btn-above").y < at("btn-first").y);
    assert!(at("btn-first").y < at("btn-second").y);
    assert!(at("btn-left").x < at("Tools").x);
    assert!(at("Tools").x < at("btn-right").x);
    click_at_size(&mut app, &ctx, "btn-second", size);
    settle(&mut app);
    assert!(
        matches!(&app.plugins.panels[&("test.menu".into(),"view".into())].widgets[0],Widget::Label{text} if text=="Updated payload")
    );
    app.open_panel(crate::workbench::Panel::Properties);
    assert!(visible(&frame(&mut app, &ctx, vec![]), "btn-inspect"));
    app.open_panel(crate::workbench::Panel::Tools);
    click(&mut app, &ctx, "btn-stamp");
    assert!(app.plugin_tool_active());
    click(&mut app, &ctx, "btn-stamp");
    assert!(!app.plugin_tool_active());
    click(&mut app, &ctx, "File");
    let out = frame(&mut app, &ctx, vec![]);
    assert!(!visible(&out, "Menu fixture panel · More…"));
    assert!(!visible(&out, "btn-track"));
    click(&mut app, &ctx, "btn-view");
    assert!(app.plugins.panels[&("test.menu".into(), "view".into())].open);
    click(&mut app, &ctx, "Windows");
    let out = frame(&mut app, &ctx, vec![]);
    assert!(!visible(&out, "Menu fixture track"));
    assert!(!visible(&out, "btn-view"));
    click(&mut app, &ctx, "btn-track");
    assert!(app.plugins.rendering.tracks[&("test.menu".into(), "track".into())].open);
    app.plugins.shutdown().unwrap();
}

#[test]
#[ignore = "build examples/plugins/sidebar-tools/plugin.wasm first"]
fn installed_sidebar_tools_opens_native_tools_by_touch_and_leaves_no_menu_entry() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Workbench::new(ChartDocument::empty("Sidebar", 120.).unwrap(), None);
    app.workspace.root = Some(root.path().into());
    app.start_plugins(Some(root.path().into()));
    settle(&mut app);
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/plugins/sidebar-tools");
    app.plugin_action(Action::Install(Box::new(source)));
    settle(&mut app);
    let id = "example.sidebar-tools";
    app.enable_test_plugin(id.into());
    settle(&mut app);
    assert!(matches!(
        app.plugins.registry.plugins[0].editor_buttons(),
        Some([EditorButton {
            location: ButtonLocation::SidebarAfterPreview,
            ..
        }])
    ));
    let ctx = egui::Context::default();
    let size = egui::vec2(873., 393.);
    for menu in ["File", "Windows"] {
        click_at_size(&mut app, &ctx, menu, size);
        let out = frame_at_size(&mut app, &ctx, vec![], size);
        assert!(!visible(&out, "Sidebar Tools · More…"));
        assert!(!visible(&out, "Sidebar Tools"));
        click_at_size(&mut app, &ctx, menu, size);
    }
    let mut router = crate::touch::TouchRouter::default();
    let sidebar_button = |app: &mut Workbench| {
        let output = frame_at_size(app, &ctx, vec![], size);
        output.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t)
                if t.galley.job.text == "Tools"
                    && t.pos.x > size.x * 0.65
                    && t.pos.y < size.y - 64. =>
            {
                let pos = t.pos + t.galley.rect.center().to_vec2();
                s.clip_rect.contains(pos).then_some(pos)
            }
            _ => None,
        })
    };
    let point = sidebar_button(&mut app).expect("Sidebar Tools must fit below Preview");
    for (phase, time) in [(egui::TouchPhase::Start, 0.1), (egui::TouchPhase::End, 0.2)] {
        let events = router.event_with_context(&ctx, phase, 1, point, time).0;
        frame_at_size(&mut app, &ctx, events, size);
    }
    settle(&mut app);
    assert!(app.tools_visible(), "{}", app.status);
    assert!(!app.editor.is_dirty() && app.plugins.layout.is_none());
    app.back();
    assert!(sidebar_button(&mut app).is_some());
    app.plugin_action(Action::Disable(id.into()));
    settle(&mut app);
    assert!(sidebar_button(&mut app).is_none());
    app.plugins.shutdown().unwrap();
}

#[test]
fn patches_compose_restore_and_keep_native_handlers() {
    struct Patch(UiPatch);
    impl Plugin for Patch {
        fn call(&mut self, r: &Request) -> Result<Response, String> {
            let mut response = Response::default();
            if matches!(r, Request::Activate { .. }) {
                response.effects.push(Effect::UiPatch {
                    version: None,
                    patch: self.0.clone(),
                });
            }
            Ok(response)
        }
    }
    let builtin = |id: &str, priority, edits| {
        let manifest=serde_json::from_value(json!({"api":1,"id":id,"name":id,"version":"1.0.0","backend":{"kind":"builtin"},"capabilities":["ui","layout"]})).unwrap();
        let patch = UiPatch { priority, edits };
        Builtin {
            manifest,
            enabled: true,
            create: Arc::new(move || Box::new(Patch(patch.clone()))),
        }
    };
    let id = "editor.toolbar.tools";
    let move_tools = builtin(
        "test.move",
        5,
        vec![
            UiEdit::Move {
                id: id.into(),
                at: UiPlacement::After("editor.sidebar.preview".into()),
            },
            UiEdit::Style {
                id: id.into(),
                style: UiStyle {
                    title: Some("First mod".into()),
                    ..Default::default()
                },
            },
        ],
    );
    let style = builtin(
        "test.appearance",
        10,
        vec![
            UiEdit::Style {
                id: id.into(),
                style: UiStyle {
                    title: Some("Second mod".into()),
                    ..Default::default()
                },
            },
            UiEdit::Style {
                id: "editor.toolbar.erase".into(),
                style: UiStyle {
                    hidden: Some(true),
                    ..Default::default()
                },
            },
            UiEdit::Move {
                id: "editor.file.multiplayer".into(),
                at: UiPlacement::First("editor.windows".into()),
            },
        ],
    );
    let mut app = Workbench::new(ChartDocument::empty("Patch", 120.).unwrap(), None);
    app.plugins.runtime = Some(Runtime::spawn(None, vec![style, move_tools]).unwrap());
    app.plugins.pending.insert(0, None);
    settle(&mut app);
    let ctx = egui::Context::default();
    let size = egui::vec2(873., 393.);
    let point = control_at_size(&mut app, &ctx, "Second mod", size);
    assert!(point.x > size.x * 0.65 && point.y < size.y - 64.);
    let bounds = app
        .plugins
        .composition
        .frame
        .nodes
        .iter()
        .find(|n| n.id == id)
        .unwrap();
    assert!(
        bounds.rect[2] > 170. && bounds.rect[3] >= 36.,
        "Tools should fill the sidebar row"
    );
    let out = frame_at_size(&mut app, &ctx, vec![], size);
    assert!(!visible(&out, "Erase") && !visible(&out, "Tools"));
    click_at_size(&mut app, &ctx, "Second mod", size);
    assert!(app.tools_visible());
    app.back();
    click(&mut app, &ctx, "Windows");
    assert!(visible(&frame(&mut app, &ctx, vec![]), "Multiplayer"));
    click(&mut app, &ctx, "Windows");
    app.plugin_action(Action::Disable("test.appearance".into()));
    settle(&mut app);
    assert!(control_at_size(&mut app, &ctx, "First mod", size).y < size.y - 64.);
    assert!(visible(
        &frame_at_size(&mut app, &ctx, vec![], size),
        "Erase"
    ));
    app.back();
    assert!(!app.close_requested);
    assert!(control_at_size(&mut app, &ctx, "Tools", size).y > size.y - 64.);
    assert!(!app.editor.is_dirty());
    app.plugins.shutdown().unwrap();
}

#[test]
#[ignore = "build examples/plugins/move-tools and ui-explorer first"]
fn installed_tree_mods_share_a_control_and_release_only_their_own_changes() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Workbench::new(ChartDocument::empty("Guest tree", 120.).unwrap(), None);
    app.workspace.root = Some(root.path().into());
    app.start_plugins(Some(root.path().into()));
    settle(&mut app);
    for name in ["move-tools", "ui-explorer"] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/plugins")
            .join(name);
        app.plugin_action(Action::Install(Box::new(path)));
        settle(&mut app);
        app.enable_test_plugin(format!("example.{name}"));
        settle(&mut app);
    }
    let ctx = egui::Context::default();
    let size = egui::vec2(873., 393.);
    let mut touch = crate::touch::TouchRouter::default();
    let is_side = |app: &mut Workbench| control_at_size(app, &ctx, "Tools", size).y < size.y - 64.;
    assert!(is_side(&mut app));
    tap_at_size(&mut app, &ctx, &mut touch, "Tools", true, size);
    assert!(app.tools_visible());
    app.back();
    tap_at_size(&mut app, &ctx, &mut touch, "↓", false, size);
    settle(&mut app);
    assert!(!is_side(&mut app));
    tap_at_size(&mut app, &ctx, &mut touch, "→", false, size);
    settle(&mut app);
    assert!(is_side(&mut app));
    click(&mut app, &ctx, "Windows");
    click(&mut app, &ctx, "UI Explorer");
    click(&mut app, &ctx, "Refresh tree");
    settle(&mut app);
    assert!(visible(
        &frame(&mut app, &ctx, vec![]),
        "editor.toolbar.tools"
    ));
    for language in phistudio_core::Language::ALL {
        app.options.language = language;
        let output = frame(&mut app, &ctx, vec![]);
        let title = match language.code() {
            "ru" => "Обновить дерево",
            "es" => "Actualizar árbol",
            "ja" => "ツリーを更新",
            "ko" => "트리 새로 고침",
            "zh-CN" => "刷新树",
            "zh-TW" => "重新整理樹狀圖",
            _ => "Refresh tree",
        };
        assert!(visible(&output, title), "{language:?}");
        assert!(visible(&output, "editor.toolbar.tools"));
    }
    app.options.language = phistudio_core::Language::English;
    click(&mut app, &ctx, "Highlight");
    settle(&mut app);
    let highlighted = |app: &Workbench| {
        app.plugins
            .composition
            .tree
            .get("editor.toolbar.tools")
            .unwrap()
            .style
            .color
            .is_some()
    };
    assert!(highlighted(&app));
    app.plugin_action(Action::Disable("example.move-tools".into()));
    settle(&mut app);
    assert!(!is_side(&mut app));
    assert!(highlighted(&app));
    let event = |app: &mut Workbench, name: &str, value: Value| {
        app.plugin_ui_event(
            "example.ui-explorer".into(),
            UiEvent {
                panel: "tree".into(),
                widget: name.into(),
                value,
            },
            false,
        );
        settle(app);
    };
    event(&mut app, "refresh", Value::Null);
    event(&mut app, "float", Value::Null);
    assert_eq!(
        app.plugins.composition.tree.children["plugin:example.ui-explorer/palette"][0].id,
        "editor.toolbar.tools"
    );
    event(&mut app, "caption", json!("My Tools"));
    event(&mut app, "rename", Value::Null);
    let point = control_at_size(&mut app, &ctx, "My Tools", size);
    assert!(point.x < size.x / 2. && point.y < size.y - 64.);
    event(&mut app, "visibility", Value::Null);
    assert!(
        app.plugins
            .composition
            .tree
            .get("editor.toolbar.tools")
            .unwrap()
            .style
            .hidden
            == Some(true)
    );
    event(&mut app, "reset", Value::Null);
    assert!(!highlighted(&app));
    assert!(!is_side(&mut app));
    app.plugin_action(Action::Disable("example.ui-explorer".into()));
    settle(&mut app);
    assert_eq!(app.plugins.composition.tree.as_ref(), &UiTree::editor());
    assert!(!app.editor.is_dirty());
    app.plugins.shutdown().unwrap();
}

#[test]
fn live_tree_reports_clipped_native_control_geometry() {
    let mut app = fixture();
    let ctx = egui::Context::default();
    let center = control_at_size(&mut app, &ctx, "Tools", egui::vec2(1000., 720.));
    let frame = &app.plugins.composition.frame;
    assert_eq!(frame.viewport, [1000., 720.]);
    let node = frame
        .nodes
        .iter()
        .find(|n| n.id == "editor.toolbar.tools")
        .unwrap();
    assert!(
        crate::plugins::tree::bounds(node).contains(center),
        "{node:?} {center:?}"
    );
    assert!(node.enabled);
    assert!(
        frame
            .nodes
            .iter()
            .all(|n| crate::plugins::tree::bounds(n).is_positive())
    );
    app.plugins.shutdown().unwrap();
}

#[test]
fn devtools_pick_consumes_touch_and_preview_is_reversible() {
    let mut app = fixture();
    let ctx = egui::Context::default();
    let size = egui::vec2(1000., 720.);
    let pos = control_at_size(&mut app, &ctx, "Tools", size);
    click(&mut app, &ctx, "Windows");
    click(&mut app, &ctx, "DevTools");
    click(&mut app, &ctx, "Pick element");
    assert!(app.plugins.devtools.picking);
    for pressed in [true, false] {
        frame(
            &mut app,
            &ctx,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    assert!(!app.tools_visible());
    assert!(visible(
        &frame(&mut app, &ctx, vec![]),
        "editor.toolbar.tools"
    ));
    click(&mut app, &ctx, "Hide");
    frame(&mut app, &ctx, vec![]);
    assert_eq!(
        app.plugins
            .composition
            .tree
            .get("editor.toolbar.tools")
            .unwrap()
            .style
            .hidden,
        Some(true)
    );
    click(&mut app, &ctx, "Reset");
    frame(&mut app, &ctx, vec![]);
    assert_eq!(
        app.plugins
            .composition
            .tree
            .get("editor.toolbar.tools")
            .unwrap()
            .style
            .hidden,
        None
    );
    click(&mut app, &ctx, "Pick element");
    let empty = app.timeline.area.center();
    assert!(
        app.plugins
            .composition
            .frame
            .nodes
            .iter()
            .all(|node| !tree::bounds(node).contains(empty))
    );
    pick_at(&mut app, &ctx, empty);
    assert!(app.plugins.devtools.selected.is_empty());
    assert!(!visible(&frame(&mut app, &ctx, vec![]), "Copy ID"));
    app.back();
    assert!(!app.plugins.devtools.open);
    app.plugins.shutdown().unwrap();
}

#[test]
#[ignore = "build examples/plugins/move-tools first"]
fn devtools_preview_keeps_installed_files_and_reloads_the_original() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Workbench::new(ChartDocument::empty("Preview", 120.).unwrap(), None);
    app.workspace.root = Some(root.path().into());
    app.start_plugins(Some(root.path().into()));
    settle(&mut app);
    let source = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/plugins/move-tools");
    app.plugin_action(Action::Install(Box::new(source.clone())));
    settle(&mut app);
    let plugin = "example.move-tools".to_owned();
    app.enable_test_plugin(plugin.clone());
    settle(&mut app);
    let origin = app.plugins.registry.plugins[0].origin.clone().unwrap();
    app.plugin_action(Action::PreviewPackage {
        plugin,
        source: Box::new(source),
    });
    settle(&mut app);
    let preview = app.plugins.registry.plugins[0].origin.clone().unwrap();
    assert_ne!(origin, preview);
    app.plugin_action(Action::Reload);
    settle(&mut app);
    assert_ne!(
        app.plugins.registry.plugins[0].origin.as_ref(),
        Some(&preview)
    );
    assert!(
        !app.plugins.composition.tree.children["editor.toolbar"]
            .iter()
            .any(|n| n.id == "editor.toolbar.tools")
    );
    app.plugins.shutdown().unwrap();
}

#[test]
#[ignore = "build examples/plugins/note-hooks first"]
fn installed_note_hooks_replace_cancel_and_reject_stale_gestures() {
    use phistudio_core::{Beat, Command, NoteId, NoteKind};
    let root = tempfile::tempdir().unwrap();
    let mut app = Workbench::new(ChartDocument::empty("Hooks", 120.).unwrap(), None);
    app.workspace.root = Some(root.path().into());
    app.start_plugins(Some(root.path().into()));
    settle(&mut app);
    let source = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/plugins/note-hooks");
    app.plugin_action(Action::Install(Box::new(source)));
    settle(&mut app);
    app.enable_test_plugin("example.note-hooks".into());
    settle(&mut app);
    let ctx = egui::Context::default();
    frame(&mut app, &ctx, vec![]);
    settle(&mut app);
    assert_eq!(app.status, "Note hooks ready");
    let place = |app: &mut Workbench| {
        app.place_note_with_defaults(0, NoteKind::Tap, Beat::ONE, Beat::ONE, 51.)
    };
    place(&mut app);
    assert!(app.plugin_editor_action_modal());
    settle(&mut app);
    let id = NoteId { line: 0, index: 0 };
    let mut note = app.editor.document().note(0, 0).unwrap();
    assert_eq!(note.x, 45.);
    note.x = 83.;
    app.execute(Command::UpdateNote { id, note });
    settle(&mut app);
    assert_eq!(app.editor.document().note(0, 0).unwrap().x, 90.);
    app.select(Some(id));
    app.delete_selected();
    settle(&mut app);
    assert!(app.editor.document().note(0, 0).is_ok());
    let revision = app.editor.revision();
    place(&mut app);
    app.cancel_plugin_editor_action();
    settle(&mut app);
    assert_eq!(app.editor.revision(), revision);
    place(&mut app);
    app.select(None);
    settle(&mut app);
    assert_eq!(app.editor.revision(), revision);
    app.history_step(false);
    settle(&mut app);
    assert_eq!(app.editor.document().note(0, 0).unwrap().x, 45.);
    app.plugins.shutdown().unwrap();
}

#[test]
fn json_mod_round_trip_moves_tools_and_unloads_without_wasm() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Workbench::new(ChartDocument::empty("Data mod", 120.).unwrap(), None);
    app.workspace.root = Some(root.path().into());
    app.start_plugins(Some(root.path().into()));
    settle(&mut app);
    let patch: UiPatch = serde_json::from_str(include_str!(
        "../../../../../examples/plugins/json-tools/ui.json"
    ))
    .unwrap();
    let bytes = phistudio_plugins::json_mod_zip("local.tools", &patch).unwrap();
    let path = root.path().join("tools.zip");
    std::fs::write(&path, bytes).unwrap();
    let inspection = phistudio_plugins::inspect_external_package(&path).unwrap();
    assert_eq!(inspection["manifest"]["backend"]["kind"], "json");
    app.plugin_action(Action::Install(Box::new(path)));
    settle(&mut app);
    app.enable_test_plugin("local.tools".into());
    settle(&mut app);
    let ctx = egui::Context::default();
    let size = egui::vec2(873., 393.);
    assert!(control_at_size(&mut app, &ctx, "Tools", size).y < size.y - 64.);
    click_at_size(&mut app, &ctx, "Tools", size);
    assert!(app.tools_visible());
    app.back();
    app.plugin_action(Action::Disable("local.tools".into()));
    settle(&mut app);
    assert!(control_at_size(&mut app, &ctx, "Tools", size).y > size.y - 64.);
    app.plugins.shutdown().unwrap();
}

#[test]
#[ignore = "build examples/plugins/step-editor first"]
fn installed_step_editor_paints_undoes_rotates_and_releases_owned_tool() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Workbench::new(ChartDocument::empty("Steps", 120.).unwrap(), None);
    app.workspace.root = Some(root.path().into());
    app.start_plugins(Some(root.path().into()));
    settle(&mut app);
    let source = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/plugins/step-editor");
    app.plugin_action(Action::Install(Box::new(source)));
    settle(&mut app);
    app.enable_test_plugin("example.step-editor".into());
    settle(&mut app);
    let ctx = egui::Context::default();
    let size = egui::vec2(873., 393.);
    click_at_size(&mut app, &ctx, "Windows", size);
    click_at_size(&mut app, &ctx, "Step editor", size);
    settle(&mut app);
    assert!(app.shell_allows_portrait());
    let mut touch = crate::touch::TouchRouter::default();
    for _ in 0..3 {
        frame_at_size(&mut app, &ctx, vec![], size);
        settle(&mut app);
    }
    let point = egui::pos2(32., 91.);
    let press = |app: &mut Workbench, touch: &mut crate::touch::TouchRouter| {
        for (phase, t) in [(egui::TouchPhase::Start, 0.1), (egui::TouchPhase::End, 0.2)] {
            let events = touch.event_with_context(&ctx, phase, 1, point, t).0;
            frame_at_size(app, &ctx, events, size);
            settle(app);
        }
    };
    press(&mut app, &mut touch);
    assert_eq!(app.editor.document().note(0, 0).unwrap().x, -630.);
    tap_at_size(&mut app, &ctx, &mut touch, "Undo", false, size);
    settle(&mut app);
    assert!(app.editor.document().notes(0).is_empty());
    click_at_size(&mut app, &ctx, "Redo", size);
    settle(&mut app);
    assert_eq!(app.editor.document().notes(0).len(), 1);
    press(&mut app, &mut touch);
    assert!(app.editor.document().notes(0).is_empty());
    let portrait = egui::vec2(393., 873.);
    let output = frame_at_size(&mut app, &ctx, vec![], portrait);
    assert!(visible(&output, "Undo"));
    frame_at_size(&mut app, &ctx, vec![], size);
    click_at_size(&mut app, &ctx, "Timeline", size);
    click_at_size(&mut app, &ctx, "Pairs", size);
    assert!(app.plugin_tool_active());
    let grid = crate::grid_input::geometry(app.timeline.area, &app);
    let point = egui::pos2(grid.x(270.), grid.y(1.));
    for phase in [egui::TouchPhase::Start, egui::TouchPhase::End] {
        let (events, _) = touch.event(phase, 1, point);
        frame_at_size(&mut app, &ctx, events, size);
    }
    settle(&mut app);
    let notes = app.editor.document().notes(0);
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[0].1.x, -notes[1].1.x);
    assert_eq!(notes[0].1.start_time, notes[1].1.start_time);
    click_at_size(&mut app, &ctx, "Undo", size);
    settle(&mut app);
    assert!(app.editor.document().notes(0).is_empty());
    click_at_size(&mut app, &ctx, "Exit", size);
    settle(&mut app);
    assert!(app.plugins.layout.is_none());
    assert!(!app.plugin_tool_active());
    app.plugins.shutdown().unwrap();
}

fn pick_at(app: &mut Workbench, ctx: &egui::Context, pos: egui::Pos2) {
    assert!(app.plugins.devtools.picking);
    for pressed in [true, false] {
        frame(
            app,
            ctx,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    assert!(!app.plugins.devtools.picking);
}

#[test]
fn dedicated_navigation_pick_targets_each_control_without_activating_it() {
    use crate::advanced_ui::RightMode;
    let mut app = fixture();
    app.windows.sidebar = false;
    let ctx = egui::Context::default();
    ctx.set_global_style(crate::theme::style());
    for (mode, prefix, controls) in [
        (
            RightMode::Shaders,
            "shaders",
            &[
                ("left.previous", "<"),
                ("left.x", "X"),
                ("left.next", ">"),
                ("left.preset", "New: chromatic"),
                ("right.mode", "Shaders"),
                ("right.effect", "Select effect"),
            ][..],
        ),
        (
            RightMode::NoiseFields,
            "noise",
            &[
                ("left.previous", "<"),
                ("left.x", "X"),
                ("left.next", ">"),
                ("left.format", "rpe-next"),
                ("left.subtract", "Subtract"),
                ("right.mode", "Noise Fields"),
                ("right.field", "Select field"),
            ][..],
        ),
    ] {
        app.change_grid_mode(mode);
        frame(&mut app, &ctx, vec![]);
        for &(suffix, text) in controls {
            app.plugins.devtools.open = true;
            app.plugins.devtools.picking = true;
            let size = egui::vec2(1000., 720.);
            // DragValue precision depends on pixel density and input settings.
            let pos = if suffix == "left.x" {
                let left = control_at_size(&mut app, &ctx, "<", size);
                let right = control_at_size(&mut app, &ctx, ">", size);
                left + (right - left) * 0.5
            } else {
                // "Select field" also appears as a hint painted on the empty grid.
                let out = frame(&mut app, &ctx, vec![]);
                out.shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.job.text == text => {
                            let center = t.pos + t.galley.rect.center().to_vec2();
                            s.clip_rect.contains(center).then_some(center)
                        }
                        _ => None,
                    })
                    .min_by(|a, b| a.y.total_cmp(&b.y))
                    .unwrap_or_else(|| panic!("Missing {text}"))
            };
            pick_at(&mut app, &ctx, pos);
            assert_eq!(
                app.plugins.devtools.selected,
                format!("editor.timeline.{prefix}.{suffix}"),
                "{text} at {pos:?}"
            );
            assert!(!egui::Popup::is_any_open(&ctx));
            assert!(app.advanced.right_mode == mode);
        }
    }
    app.plugins.shutdown().unwrap();
}

#[test]
fn toolbar_uses_semantic_colors_under_the_editor_theme_and_respects_explicit_tints() {
    use crate::{advanced_ui::RightMode, theme};
    let mut app = fixture();
    let ctx = egui::Context::default();
    ctx.set_global_style(theme::style());
    let check = |app: &mut Workbench, label: &str, expected: egui::Color32| {
        let out = frame(app, &ctx, vec![]);
        let color = out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.job.text == label && t.pos.y > 650. => {
                Some(t.galley.job.sections[0].format.color)
            }
            _ => None,
        });
        assert_eq!(color, Some(expected), "{label}");
    };
    frame(&mut app, &ctx, vec![]);
    for (label, color) in [
        ("Tap", theme::tap()),
        ("Hold", theme::hold()),
        ("Flick", theme::flick()),
        ("Drag", theme::drag()),
        ("+ Event", theme::accent()),
        ("Erase", theme::flick()),
    ] {
        check(&mut app, label, color);
    }
    app.plugins.composition.set_draft(UiPatch {
        edits: vec![UiEdit::Style {
            id: "editor.toolbar.tap".into(),
            style: UiStyle {
                color: Some([123, 45, 67, 255]),
                ..Default::default()
            },
        }],
        ..Default::default()
    });
    frame(&mut app, &ctx, vec![]);
    check(&mut app, "Tap", egui::Color32::from_rgb(123, 45, 67));
    app.change_grid_mode(RightMode::Shaders);
    check(&mut app, "+ Shader", theme::accent());
    app.change_grid_mode(RightMode::NoiseFields);
    check(&mut app, "+ Field", theme::accent());
    app.plugins.shutdown().unwrap();
}

#[test]
fn macro_runs_in_order_and_failed_save_stops_next_step() {
    let ctx = egui::Context::default();
    let mut app = Workbench::new(ChartDocument::empty("Macro", 120.).unwrap(), None);
    let button = |steps: Vec<UiStep>| UiPatch {
        priority: 0,
        edits: vec![UiEdit::Insert {
            id: "example".into(),
            at: UiPlacement::First("editor.toolbar".into()),
            content: UiContent::Macro {
                title: "Try macro".into(),
                gestures: Box::new(Gestures {
                    tap: steps,
                    ..Default::default()
                }),
            },
        }],
    };
    let run = |app: &mut Workbench, steps| {
        app.plugins.composition.set_draft(button(steps));
        frame(app, &ctx, vec![]);
        click(app, &ctx, "Try macro");
        for _ in 0..4 {
            frame(app, &ctx, vec![]);
        }
    };
    run(
        &mut app,
        vec![
            UiStep::Sidebar(false),
            UiStep::Editor(EditorAction::SetTool {
                tool: EditorTool::Drag,
            }),
        ],
    );
    assert!(!app.windows.sidebar);
    assert!(matches!(
        app.timeline.tool,
        crate::workbench::Tool::Place(phistudio_core::NoteKind::Drag)
    ));
    let dir = tempfile::tempdir().unwrap();
    app.file = Some(dir.path().into());
    run(&mut app, vec![UiStep::Save, UiStep::Sidebar(true)]);
    assert!(app.error.is_some());
    assert!(!app.windows.sidebar);
}

#[test]
fn designer_grid_keeps_clipped_clickable_columns_on_resize() {
    let ctx = egui::Context::default();
    let mut app = Workbench::new(ChartDocument::empty("Grid", 120.).unwrap(), None);
    let p:UiPatch=serde_json::from_value(json!({"edits":[
        {"op":"insert","id":"row","content":{"kind":"group","axis":"vertical"},"at":{"first":"editor.sidebar"}},
        {"op":"style","id":"@row","style":{"layout":{"grid":2}}},
        {"op":"copy","id":"left","source":"editor.toolbar.tools","at":{"first":"@row"}},
        {"op":"copy","id":"right","source":"editor.toolbar.edit","at":{"last":"@row"}}
    ]})).unwrap();
    app.plugins.composition.set_draft(p);
    for size in [egui::vec2(873., 393.), egui::vec2(1200., 585.)] {
        frame_at_size(&mut app, &ctx, vec![], size);
        frame_at_size(&mut app, &ctx, vec![], size);
        let children: Vec<_> = app
            .plugins
            .composition
            .frame
            .nodes
            .iter()
            .filter(|n| n.parent == "plugin:devtools/row")
            .collect();
        assert_eq!(children.len(), 2);
        let [x, y, w, h] = children[0].rect;
        assert!(h >= 35. && w > 40.);
        assert!((children[1].rect[1] - y).abs() < 1. && x + w <= children[1].rect[0]);
    }
}

#[test]
fn rearrange_consumes_a_complete_drag_and_relocates_tools() {
    let mut app = fixture();
    let ctx = egui::Context::default();
    let size = egui::vec2(1000., 720.);
    let from = control_at_size(&mut app, &ctx, "Tools", size);
    let to = control_at_size(&mut app, &ctx, "Line monitor", size);
    app.plugins.devtools.open = true;
    click(&mut app, &ctx, "Rearrange");
    for (pos, pressed) in [(from, true), (to, false)] {
        frame(
            &mut app,
            &ctx,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    frame(&mut app, &ctx, vec![]);
    assert!(!app.tools_visible());
    assert!(
        app.plugins.composition.tree.children["editor.sidebar"]
            .iter()
            .any(|n| n.id == "editor.toolbar.tools")
    );
}

#[test]
fn macro_hold_and_double_tap_do_not_fire_the_single_tap() {
    for hold in [false, true] {
        let ctx = egui::Context::default();
        let mut app = Workbench::new(ChartDocument::empty("Gestures", 120.).unwrap(), None);
        let gestures = Gestures {
            tap: vec![UiStep::Toolbar(false)],
            hold: vec![UiStep::Sidebar(false)],
            double: vec![UiStep::Sidebar(false)],
        };
        app.plugins.composition.set_draft(UiPatch {
            priority: 0,
            edits: vec![UiEdit::Insert {
                id: "example".into(),
                at: UiPlacement::First("editor.toolbar".into()),
                content: UiContent::Macro {
                    title: "Gesture".into(),
                    gestures: Box::new(gestures),
                },
            }],
        });
        let pos = control_at_size(&mut app, &ctx, "Gesture", egui::vec2(1000., 720.));
        let press = |pressed| {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ]
        };
        frame(&mut app, &ctx, press(true));
        if hold {
            for _ in 0..36 {
                frame(&mut app, &ctx, vec![]);
            }
        } else {
            frame(&mut app, &ctx, press(false));
            frame(&mut app, &ctx, press(true));
        }
        frame(&mut app, &ctx, press(false));
        for _ in 0..24 {
            frame(&mut app, &ctx, vec![]);
        }
        assert!(!app.windows.sidebar, "hold = {hold}");
        assert!(!app.plugins.macros.hide_toolbar);
    }
}

#[test]
fn devtools_expansion_and_restore_stay_inside_viewport() {
    let ctx = egui::Context::default();
    ctx.set_global_style(crate::theme::style());
    let mut app = Workbench::new(ChartDocument::empty("Window", 120.).unwrap(), None);
    app.plugins.devtools.open = true;
    app.plugins.devtools.select("editor.toolbar.tap".into());
    let id = egui::Id::unique("DevTools");
    let full = id.with("expanded");
    let landscape = egui::vec2(873., 393.);
    let portrait = egui::vec2(390., 820.);
    let bounds = |id| crate::window::visible_rect(&ctx, id).unwrap();
    let toggle = |app: &mut Workbench, id, size| {
        let pos = bounds(id).right_top() + egui::vec2(-59., 22.);
        for pressed in [true, false] {
            frame_at_size(
                app,
                &ctx,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
                size,
            );
        }
        assert_eq!(ctx.data_mut(|d| d.get_temp::<bool>(full)), Some(id != full));
    };
    for (size, rotated) in [(landscape, portrait), (portrait, landscape)] {
        for _ in 0..4 {
            frame_at_size(&mut app, &ctx, vec![], size);
        }
        let normal = bounds(id);
        toggle(&mut app, id, size);
        for viewport in [size, rotated, size] {
            // egui 0.21 reports the previous measurement on the first frame.
            frame_at_size(&mut app, &ctx, vec![], viewport);
            for _ in 0..3 {
                let output = frame_at_size(&mut app, &ctx, vec![], viewport);
                let rect = bounds(full);
                assert!(visible(&output, "DevTools"));
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, viewport);
                assert!(
                    screen.expand(1.).contains_rect(rect),
                    "{rect:?} outside {screen:?}"
                );
                assert!(
                    rect.width() > viewport.x - 24. && rect.height() > viewport.y - 30.,
                    "{rect:?}"
                );
            }
        }
        toggle(&mut app, full, size);
        for _ in 0..3 {
            frame_at_size(&mut app, &ctx, vec![], size);
        }
        assert!((bounds(id).min - normal.min).length() < 2.);
        assert!((bounds(id).size() - normal.size()).length() < 2.);
    }
}
