//! Exercise the typed shader inspector and the original shader parser.
use super::*;
use crate::{custom_easing_ui::probe::through_inspector, gui::Gui};
use anyhow::{Result, ensure};
use phistudio_core::{ChartDocument, custom_easing::CURVE_KEY};
use phistudio_prpr::Preview;
use std::path::Path;

pub(crate) async fn run(
    gui: &mut Gui,
    app: &mut Workbench,
    preview: &mut Preview,
    out: &Path,
) -> Result<()> {
    let mut raw = app.editor.document().as_json().clone();
    raw[EXTRA_KEY] = json!({
        "bpm":[{"time":[0,0,1],"bpm":120},{"time":[2,0,1],"bpm":84}],
        "effects":[{
            "start":[0,0,1],"end":[8,0,1],"shader":"vignette","vars":{
                "color":[{
                    "startTime":[0,0,1],"endTime":[8,0,1],
                    "start":[25,10,5,255],"end":[110,60,25,196],
                    "easingType":1,"vendor":{"keep":true}
                }]
            }
        }]
    });
    app.replace_document(ChartDocument::from_value(raw)?, None, None);
    app.advanced.right_mode = RightMode::Shaders;
    app.select_shader(0);
    app.shader_navigate(ShaderPage::Animation, Some("color".into()));
    let before = app.editor.document().as_json().clone();
    let (curve, scale) = through_inspector(
        gui,
        app,
        preview,
        ["shader-custom-easing-open", "shader-custom-easing-apply"],
        &out.join("shader-curve-ru.png"),
    )
    .await?;
    let edited = app.editor.document().as_json().clone();
    let key = &edited[EXTRA_KEY]["effects"][0]["vars"]["color"][0];
    ensure!(key[CURVE_KEY]["curve"] == serde_json::to_value(curve)?);
    ensure!(key["start"] == json!([25, 10, 5, 255]) && key["end"] == json!([110, 60, 25, 196]));
    ensure!(key["vendor"] == json!({"keep":true}));
    preview
        .replace_chart(app.editor.document(), None, &app.project_options)
        .await?;
    let report = preview.shader_report();
    ensure!(
        report["warning"].is_null() && report["local"] == 1,
        "Native shader load: {report}"
    );
    ensure!(app.editor.undo() && app.editor.document().as_json() == &before);
    ensure!(app.editor.redo() && app.editor.document().as_json() == &edited);
    std::fs::write(
        out.join("shader-curve-result.json"),
        serde_json::to_vec_pretty(&json!({
            "pass":true, "typed_rgba":true, "real_gui_touch":true, "native_load":true,
            "exact_undo_redo":true, "locales":7, "scale":scale, "native_shader":report
        }))?,
    )?;
    Ok(())
}
