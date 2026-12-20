//! A separately compiled public-SDK Wasm guest in actual egui/prpr GPU frames.
use super::*;
use phistudio_plugins::Action;
use phistudio_sdk::{PermissionDecision, PermissionRequest};
use std::path::Path;

async fn settle(gui: &mut Gui, app: &mut Workbench, preview: &mut Preview) -> Result<()> {
    let deadline = get_time() + 20.;
    loop {
        app.poll_plugins();
        ensure!(app.error.is_none(), "{:?}", app.error);
        paint(gui, app, preview, 210.)?;
        if !app.plugins.working() {
            return Ok(());
        }
        ensure!(get_time() < deadline, "SDK probe worker timed out");
        next_frame().await;
    }
}
pub(super) async fn run(
    gui: &mut Gui,
    app: &mut Workbench,
    preview: &mut Preview,
    out: &Path,
    mode: &str,
) -> Result<()> {
    let original = app.editor.document().as_json().clone();
    let root = tempfile::tempdir()?;
    app.start_plugins(Some(root.path().into()));
    settle(gui, app, preview).await?;
    let example = if mode == "sdk" { "sdk-lab" } else { mode };
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/plugins")
        .join(example);
    app.plugin_action(Action::Install(Box::new(source)));
    settle(gui, app, preview).await?;
    let manifest = app
        .plugins
        .registry
        .plugins
        .iter()
        .find(|p| p.manifest.id == format!("example.{example}"))
        .ok_or_else(|| anyhow::anyhow!("SDK example was not installed"))?
        .manifest
        .clone();
    let requested = PermissionRequest::from_manifest(&manifest);
    app.plugin_action(Action::Permissions {
        plugin: manifest.id.clone(),
        decision: Some(PermissionDecision {
            requested: requested.clone(),
            granted: requested,
        }),
    });
    app.plugin_action(Action::Enable(manifest.id.clone()));
    settle(gui, app, preview).await?;
    let origin = app
        .plugins
        .registry
        .plugins
        .iter()
        .find_map(|p| p.origin.clone())
        .ok_or_else(|| anyhow::anyhow!("SDK example did not activate"))?;
    ensure!(
        app.plugins.panels.values().all(|p| !p.open),
        "Activation opened a plugin window"
    );
    if mode == "move-tools" {
        ensure!(
            app.preview.rect.is_positive(),
            "Expected the sidebar preview above Tools"
        );
        ensure!(
            app.plugins.composition.tree.children["plugin:example.move-tools/row"][0].id
                == "editor.toolbar.tools",
            "Tools was not moved"
        );
    } else if mode == "ui-explorer" {
        app.open_plugin_panel(&origin, "tree");
        app.plugin_ui_event(
            origin.plugin.clone(),
            phistudio_sdk::UiEvent {
                panel: "tree".into(),
                widget: "refresh".into(),
                value: serde_json::Value::Null,
            },
            false,
        );
        settle(gui, app, preview).await?;
        ensure!(
            app.plugins.panels[&(origin.plugin.clone(), "tree".into())]
                .widgets
                .iter()
                .any(|w| matches!(w,phistudio_sdk::Widget::Choice {id,..} if id=="node")),
            "Missing live node selector"
        );
    } else if mode == "step-editor" {
        app.open_custom_editor(origin.clone(), "sequencer");
        settle(gui, app, preview).await?;
        ensure!(
            app.plugins.layout.is_some() && app.preview.rect.is_positive(),
            "Missing editor surface or preview"
        );
    } else if mode == "editor-shell" {
        app.plugin_command(&origin.plugin, "open", serde_json::Value::Null);
        settle(gui, app, preview).await?;
        ensure!(
            app.plugins.layout.is_some()
                && app.timeline.area.is_positive()
                && app.preview.rect.is_positive()
                && !app.timeline.area.intersects(app.preview.rect),
            "Missing or overlapping shell views"
        );
    } else {
        ensure!(
            app.plugins
                .panels
                .get(&(origin.plugin.clone(), "lab".into()))
                .is_some_and(|p| p
                    .widgets
                    .iter()
                    .any(|w| matches!(w, phistudio_sdk::Widget::Tabs { .. }))),
            "SDK Lab did not receive feature discovery or populate its rich UI"
        );
        app.open_plugin_panel(&origin, "lab");
        app.open_plugin_track(&origin, "clock");
    }
    for _ in 0..8 {
        paint(gui, app, preview, 210.)?;
        app.poll_plugins();
        next_frame().await;
    }
    paint(gui, app, preview, 210.)?;
    get_screen_data().export_png(
        out.join(format!("{example}.png"))
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("Output path is not UTF-8"))?,
    );
    if mode == "ui-explorer" {
        app.options.language = Language::Russian;
        for name in ["ui-explorer-ru", "devtools-ru"] {
            if name == "devtools-ru" {
                app.plugins
                    .panels
                    .get_mut(&(origin.plugin.clone(), "tree".into()))
                    .unwrap()
                    .open = false;
                app.plugins.devtools.open = true;
                app.plugins.devtools.select("editor.toolbar.tap".into());
            }
            for _ in 0..8 {
                paint(gui, app, preview, 210.)?;
                next_frame().await;
            }
            paint(gui, app, preview, 210.)?;
            get_screen_data().export_png(out.join(format!("{name}.png")).to_str().unwrap());
        }
        app.plugins.devtools.close();

        // Exercise the real Wasm guest against a vertically laid out menu.
        for (widget, value) in [
            ("region", serde_json::json!("editor.file")),
            ("node", serde_json::json!("editor.file.projects")),
            ("highlight", serde_json::Value::Null),
        ] {
            app.plugin_ui_event(
                origin.plugin.clone(),
                phistudio_sdk::UiEvent {
                    panel: "tree".into(),
                    widget: widget.into(),
                    value,
                },
                widget == "highlight",
            );
            settle(gui, app, preview).await?;
        }
        let menu = app
            .plugins
            .composition
            .frame
            .nodes
            .iter()
            .find(|n| n.id == "editor.menus.file")
            .ok_or_else(|| anyhow::anyhow!("Missing File menu"))?;
        let [x, y, w, h] = menu.rect;
        let pos = pos2(x + w * 0.5, y + h * 0.5);
        for pressed in [true, false] {
            gui.probe_input(
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        pressed,
                        button: egui::PointerButton::Primary,
                        modifiers: Default::default(),
                    },
                ],
                false,
            );
            paint(gui, app, preview, 210.)?;
            next_frame().await;
        }
        for _ in 0..5 {
            paint(gui, app, preview, 210.)?;
            next_frame().await;
        }
        paint(gui, app, preview, 210.)?;
        let id = "editor.file.projects";
        ensure!(
            app.plugins
                .composition
                .tree
                .get(id)
                .is_some_and(|n| n.style.color.is_some()),
            "UI Explorer did not highlight Projects"
        );
        let item = app
            .plugins
            .composition
            .frame
            .nodes
            .iter()
            .find(|n| n.id == id)
            .ok_or_else(|| anyhow::anyhow!("Missing Projects menu entry"))?;
        ensure!(
            item.rect[3] <= 42.,
            "Single highlight added an extra row: {:?}",
            item.rect
        );
        get_screen_data().export_png(out.join("highlight-projects.png").to_str().unwrap());
    }
    ensure!(
        app.editor.document().as_json() == &original && !app.editor.is_dirty(),
        "SDK example changed the chart"
    );
    app.plugin_action(Action::Disable(manifest.id));
    settle(gui, app, preview).await?;
    ensure!(
        app.plugins.panels.is_empty()
            && app.plugins.layout.is_none()
            && app.plugins.composition.tree.as_ref() == &phistudio_sdk::UiTree::editor(),
        "Disabled plugin retained a UI panel"
    );
    app.plugins.shutdown().map_err(anyhow::Error::msg)?;
    std::fs::write(
        out.join("result.txt"),
        format!(
            "PASS. The {example} Wasm drew egui/prpr frames, preserved the chart and released its UI on disable.\n"
        ),
    )?;
    println!("PASS: external SDK expansion GPU probe");
    Ok(())
}

pub(super) async fn catalog(
    gui: &mut Gui,
    app: &mut Workbench,
    preview: &mut Preview,
    out: &Path,
) -> Result<()> {
    let root = tempfile::tempdir()?;
    app.start_plugins(Some(root.path().into()));
    settle(gui, app, preview).await?;
    let packages = crate::plugins::catalog::fixtures::packages()?;
    for entry in &packages {
        let m = &entry.manifest;
        app.plugin_action(Action::Catalog {
            manifest: Box::new(m.clone()),
            module: entry.module.to_vec().into(),
            update: false,
        });
        settle(gui, app, preview).await?;
        let requested = PermissionRequest::from_manifest(m);
        app.plugin_action(Action::Permissions {
            plugin: m.id.clone(),
            decision: Some(PermissionDecision {
                requested: requested.clone(),
                granted: requested,
            }),
        });
        app.plugin_action(Action::Enable(m.id.clone()));
        settle(gui, app, preview).await?;
        ensure!(
            app.plugins.panels.keys().any(|k| k.0 == m.id),
            "Panel missing for {}",
            m.id
        );
    }
    let snapshot = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../catalog/index.json"
    ))?;
    let snapshot =
        crate::plugins::catalog::fixtures::snapshot(&packages, serde_json::from_slice(&snapshot)?)?;
    ensure!(
        app.plugins.community.load_snapshot(&snapshot),
        "Invalid community catalog"
    );
    use crate::plugins::manager::Tab;
    app.show_projects = true;
    app.plugins.open = true;
    app.options.language = Language::Russian;
    for (name, tab) in [
        ("installed", Tab::Installed),
        ("catalog", Tab::Catalog),
        ("community", Tab::Catalog),
        ("diagnostics", Tab::Diagnostics),
        ("plugin", Tab::Installed),
        ("permissions", Tab::Installed),
    ] {
        app.plugins.manager.tab = tab;
        app.plugins.manager.page = None;
        if name == "community" {
            app.plugins.manager.page = app
                .plugins
                .community
                .entries
                .first()
                .map(|e| e.manifest.id.clone());
        }
        if name == "plugin" {
            app.plugins.manager.page = Some("studio.difficulty".into());
        }
        if name == "permissions" {
            let info = app
                .plugins
                .registry
                .plugins
                .iter()
                .find(|p| p.manifest.id == "studio.difficulty")
                .unwrap()
                .clone();
            app.review_plugin_permissions(&info);
        }
        for _ in 0..4 {
            paint(gui, app, preview, 300.)?;
            next_frame().await;
        }
        paint(gui, app, preview, 300.)?;
        read_framebuffer().export_png(
            out.join(format!("manager-{name}.png"))
                .to_str()
                .ok_or_else(|| anyhow::anyhow!("Expected UTF-8 output path"))?,
        );
    }
    app.plugins.shutdown().map_err(anyhow::Error::msg)?;
    ensure!(!app.editor.is_dirty(), "Catalog changed the chart");
    Ok(())
}
