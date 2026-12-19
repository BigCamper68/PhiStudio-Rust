//! Exercise the real inventory, import, worker previews and compact navigation.
use super::*;
use crate::{
    files::FileManager,
    media::MediaFile,
    workspace_ui::{View, WorkspaceJob},
};

pub(super) async fn run(
    gui: &mut Gui,
    app: &mut Workbench,
    preview: &mut Preview,
    out: &std::path::Path,
) -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut raw = ChartDocument::empty("Project resources", 120.)?
        .as_json()
        .clone();
    let mut lines = Vec::new();
    for name in ["Intro", "Drop", "Outro"] {
        let mut line = raw["judgeLineList"][0].clone();
        line["Texture"] = "click.png".into();
        line["Name"] = name.into();
        lines.push(line);
    }
    raw["judgeLineList"] = lines.into();
    raw["META"]["background"] = "cover.png".into();
    let doc = ChartDocument::from_value(raw)?;
    let loc = phistudio_core::create_project(root.path(), &doc)?;
    let assets = loc.assets.clone().unwrap();
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/skins/phigros");
    for name in [
        "click.png",
        "drag.png",
        "drag.ogg",
        "flick.png",
        "flick.ogg",
        "hold.png",
        "hold.ogg",
        "hit_fx.png",
    ] {
        std::fs::copy(source.join(name), assets.join(name))?;
    }
    std::fs::copy(source.join("click.png"), assets.join("old-line.png"))?;
    app.replace_document(doc, Some(loc.chart), Some(assets));
    let mut files = FileManager::new(Some(root.path().into()));
    files.update(app);
    app.open_workspace(View::Resources);
    for stage in [
        "list",
        "zoom",
        "audio",
        "actions",
        "uses",
        "rename",
        "import",
        "scan",
        "duplicates",
        "missing",
        "confirm",
    ] {
        if stage == "scan" {
            let mut state = std::mem::take(&mut app.workspace.browser);
            app.begin_review(&mut state);
            app.workspace.browser = state;
        } else if matches!(stage, "duplicates" | "missing" | "confirm") {
            app.workspace.browser.probe_review(stage);
        } else if stage == "import" {
            app.workspace_request(WorkspaceJob::ImportResources(vec![
                MediaFile::new(source.join("click_mh.png"), "tap.png".into(), false),
                MediaFile::new(source.join("click.ogg"), "tap.ogg".into(), false),
            ]));
        } else if stage != "list" {
            app.workspace.browser.probe_page(stage);
        }
        let until = get_time() + 30.;
        let mut settled = 0;
        let mut touch = crate::touch::TouchRouter::default();
        loop {
            files.update(app);
            app.options.language = Language::Russian;
            paint(gui, app, preview, 280.)?;
            ensure!(app.error.is_none(), "Resource worker: {:?}", app.error);
            if !app.files.busy
                && !app.workspace.loading
                && app.files.request.is_none()
                && app.line_tools.probe_report()["pending"] == 0
            {
                settled += 1;
                if stage == "zoom" && (2..=4).contains(&settled) {
                    use egui::TouchPhase::{End, Move, Start};
                    let rect = app
                        .workspace
                        .browser
                        .probe_viewport()
                        .ok_or_else(|| anyhow::anyhow!("Missing image"))?;
                    let (phase, span) = match settled {
                        2 => (Start, 0.06),
                        3 => (Move, 0.30),
                        _ => (End, 0.30),
                    };
                    for (id, sign) in [(1, -1.), (2, 1.)] {
                        let pos = rect.center() + vec2(sign * rect.width() * span, 0.);
                        let (events, canceled) = touch.event(phase, id, pos);
                        gui.probe_input(events, canceled);
                    }
                }
                if stage == "audio" && (2..=3).contains(&settled) {
                    let rect = app
                        .workspace
                        .browser
                        .probe_viewport()
                        .ok_or_else(|| anyhow::anyhow!("Missing waveform"))?;
                    ensure!(rect.height() >= 30., "Clipped waveform {rect:?}");
                    let pos = pos2(rect.left() + rect.width() * 0.4, rect.center().y);
                    gui.probe_input(
                        vec![
                            egui::Event::PointerMoved(pos),
                            egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed: settled == 2,
                                modifiers: Default::default(),
                            },
                        ],
                        false,
                    );
                }
                if settled >= 5 {
                    break;
                }
            }
            ensure!(get_time() < until, "Resource worker timeout");
            next_frame().await;
        }
        ensure!(
            app.workspace.resources.len()
                == if matches!(
                    stage,
                    "list" | "zoom" | "audio" | "actions" | "uses" | "rename"
                ) {
                    9
                } else {
                    11
                },
            "Unexpected resource inventory"
        );
        read_framebuffer().export_png(
            out.join(format!("project-resources-{stage}.png"))
                .to_str()
                .unwrap(),
        );
        next_frame().await;
    }
    ensure!(
        !app.editor.is_dirty(),
        "Resource import marked the chart dirty"
    );
    Ok(())
}
