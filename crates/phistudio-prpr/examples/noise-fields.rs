//! GPU regression for Preview Noise Fields. No user project is modified.
use anyhow::{Result, ensure};
use macroquad::prelude::*;
use phistudio_core::{Beat, ChartDocument, Command, Editor, EditorOptions, Note, ProjectOptions};
use phistudio_prpr::Preview;
use serde_json::json;
use std::{path::Path, time::Instant};
fn main() {
    macroquad::Window::from_config(
        Conf {
            window_title: "Noise Fields preview regression".into(),
            window_width: 1280,
            window_height: 720,
            ..Default::default()
        },
        async {
            if let Err(e) = run().await {
                eprintln!("{e:#}");
                std::process::exit(1);
            }
            std::process::exit(0);
        },
    );
}
async fn run() -> Result<()> {
    let runtime = tokio::runtime::Runtime::new()?;
    let _guard = runtime.enter();
    let out = std::path::PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "artifacts/checks/noise-fields".into()),
    );
    std::fs::create_dir_all(&out)?;
    let argument = std::env::args().nth(2);
    check_fields(
        &out,
        false,
        argument.as_deref().filter(|arg| *arg != "--benchmark"),
    )
    .await?;
    let lightweight_out = out.join("lightweight");
    std::fs::create_dir_all(&lightweight_out)?;
    check_fields(&lightweight_out, true, None).await?;
    check_hud_compositing().await?;
    if argument.as_deref() == Some("--benchmark") {
        benchmark(&out).await?;
        check_touch_trail(&out).await?;
    }
    Ok(())
}

async fn check_hud_compositing() -> Result<()> {
    let base = ChartDocument::empty("Noise Field HUD", 120.)?;
    let mut raw = base.as_json().clone();
    raw["blockAreaList"] = json!([{
        "bottomLeftPercentage":{"x":0.,"y":0.},
        "topRightPercentage":{"x":1.,"y":1.},
        "appearTime":0.,"enableTime":1.,"disableTime":4.,"disappearTime":5.
    }]);
    let fields = ChartDocument::from_value(raw)?;
    let options = ProjectOptions::default();
    let mut preview = Preview::new(&base, None, &options).await?;
    let vp = preview.target_viewport();
    let mut settings = EditorOptions {
        preview_hud: false,
        preview_particles: false,
        mark_active_line_id: false,
        highlight_current_line: false,
        ..Default::default()
    };
    preview.set_editor_options(&settings, 0)?;
    preview.render(3., vp);
    let no_hud = preview.snapshot();
    settings.preview_hud = true;
    preview.set_editor_options(&settings, 0)?;
    preview.render(3., vp);
    let hud = preview.snapshot();
    preview.replace_chart(&fields, None, &options).await?;
    for lightweight in [false, true] {
        settings.lightweight_noise_fields = lightweight;
        preview.set_editor_options(&settings, 0)?;
        preview.render(3., vp);
        let rendered = preview.snapshot();
        let (hud_pixels, _) = hud.bytes.as_chunks::<4>();
        let (no_hud_pixels, _) = no_hud.bytes.as_chunks::<4>();
        let (rendered_pixels, _) = rendered.bytes.as_chunks::<4>();
        let changed = hud_pixels
            .iter()
            .zip(no_hud_pixels)
            .zip(rendered_pixels)
            .filter(|((hud, no_hud), rendered)| {
                hud[..3].iter().all(|&c| c >= 250)
                    && no_hud[..3].iter().all(|&c| c < 100)
                    && hud[..3] != rendered[..3]
            })
            .count();
        ensure!(
            changed > 100,
            "Noise Field skipped HUD pixels (lightweight={lightweight}, changed={changed})"
        );
        println!(
            "PASS: Noise Field composited over {changed} bright HUD pixels (lightweight={lightweight})"
        );
    }
    Ok(())
}

async fn check_touch_trail(out: &Path) -> Result<()> {
    let mut raw = ChartDocument::empty("Colored touch trail", 120.)?
        .as_json()
        .clone();
    raw["blockAreaList"] = json!([{
        "bottomLeftPercentage":{"x":0.2,"y":0.2},"topRightPercentage":{"x":0.8,"y":0.8},
        "appearTime":0.,"enableTime":0.5,"disableTime":8.,"disappearTime":9.,
        "phiStudioColor":[0,255,0]
    }]);
    let mut editor = Editor::new(ChartDocument::from_value(raw)?);
    editor.execute(Command::AddNote {
        line: 0,
        note: Note {
            start_time: Beat::new(20, 0, 1)?,
            end_time: Beat::new(20, 0, 1)?,
            ..Default::default()
        },
    })?;
    let options = ProjectOptions::default();
    let mut preview = Preview::new(editor.document(), None, &options).await?;
    let viewport = preview.target_viewport();
    for (mode, lightweight) in [("default", false), ("lightweight", true)] {
        preview.set_editor_options(
            &EditorOptions {
                lightweight_noise_fields: lightweight,
                preview_hud: false,
                preview_particles: false,
                mark_active_line_id: false,
                ..Default::default()
            },
            0,
        )?;
        preview.begin_playtest(3.).await?;
        preview.set_playtest_viewport(viewport);
        preview.set_playback(3., true, true)?;
        preview.render(3., viewport);
        let baseline = preview.snapshot();
        mouse(&["mousemove", "640", "360", "mousedown", "1"])?;
        let end = get_time() + 0.20;
        while get_time() < end || !is_mouse_button_down(MouseButton::Left) {
            next_frame().await;
            preview.pump_playtest_input()?;
            preview.render(3., viewport);
            ensure!(
                get_time() < end + 2.,
                "Playtest did not receive mouse press"
            );
        }
        mouse(&["mousemove", "1160", "360"])?;
        let deadline = get_time() + 2.;
        while mouse_position().0 < 1150. {
            next_frame().await;
            ensure!(get_time() < deadline, "Playtest did not receive mouse move");
        }
        preview.pump_playtest_input()?;
        preview.render(3., viewport);
        let frame = preview.snapshot();
        mouse(&["mouseup", "1"])?;
        next_frame().await;
        preview.end_playtest();

        frame.export_png(
            out.join(format!("touch-trail-{mode}.png"))
                .to_str()
                .unwrap(),
        );
        let mut green = 0;
        let mut red = 0;
        for y in 290..430 {
            for x in 1080..1240 {
                let i = (y * frame.width as usize + x) * 4;
                let [r, g, b] = [frame.bytes[i], frame.bytes[i + 1], frame.bytes[i + 2]];
                if frame.bytes[i..i + 3] == baseline.bytes[i..i + 3] {
                    continue;
                }
                green += usize::from(g > r.saturating_add(12) && g > b.saturating_add(12));
                red += usize::from(r > g.saturating_add(12) && r > b.saturating_add(12));
            }
        }
        ensure!(
            green > 100 && green > red * 4,
            "{mode} trail outside the field had {green} green pixels and {red} red pixels"
        );
        println!(
            "PASS: {mode} Playtest trail stays green outside the field ({green} green, {red} red pixels)"
        );
    }
    Ok(())
}

fn mouse(args: &[&str]) -> Result<()> {
    let status = std::process::Command::new("xdotool").args(args).status()?;
    ensure!(status.success(), "xdotool failed: {args:?}");
    Ok(())
}

async fn check_fields(out: &Path, lightweight: bool, chart_path: Option<&str>) -> Result<()> {
    let base = ChartDocument::empty("Noise Fields", 120.)?;
    let mut raw = base.as_json().clone();
    let area = json!({"bottomLeftPercentage":{"x":0.2,"y":0.2},"topRightPercentage":{"x":0.8,"y":0.8},"appearTime":1.,"enableTime":2.,"disableTime":4.,"disappearTime":5.,"isSubtract":false,"moveEvents":[],"rotateEvents":[],"scaleEvents":[]});
    raw["blockAreaList"] = json!([area.clone()]);
    let document = ChartDocument::from_value(raw.clone())?;
    let options = ProjectOptions::default();
    let mut preview = Preview::new(&document, None, &options).await?;
    let mut editor_options = EditorOptions {
        lightweight_noise_fields: lightweight,
        preview_hud: false,
        preview_particles: false,
        mark_active_line_id: false,
        highlight_current_line: false,
        ..Default::default()
    };
    preview.set_editor_options(&editor_options, 0)?;
    let vp = preview.target_viewport();
    preview.render(0.5, vp);
    let hidden = preview.snapshot();
    for (label, t) in [
        ("disabled", 1.25),
        ("ready", 1.75),
        ("active", 3.),
        ("disabled-after", 4.5),
        ("hidden-after", 5.5),
    ] {
        preview.render(t, vp);
        let frame = preview.snapshot();
        frame.export_png(out.join(format!("{label}.png")).to_str().unwrap());
        if t < 5. {
            ensure!(frame.bytes != hidden.bytes, "{label} is invisible");
            let red_pixels = colored_pixels(&frame, &hidden, 0);
            ensure!(
                red_pixels > 1_000,
                "{label} lost its red base: {red_pixels} red pixels"
            );
        } else {
            ensure!(
                frame.bytes == hidden.bytes,
                "Hidden field left stale pixels"
            );
        }
    }
    preview.render(3., vp);
    let active = preview.snapshot();
    preview.render(1.25, vp);
    preview.render(3., vp);
    ensure!(
        active.bytes == preview.snapshot().bytes,
        "Scrubbing changed active field"
    );
    editor_options.preview_shaders = false;
    preview.set_editor_options(&editor_options, 0)?;
    preview.render(3., vp);
    ensure!(
        active.bytes == preview.snapshot().bytes,
        "Shader authoring switch disabled a gameplay mechanic"
    );
    let mut subtract = area.clone();
    subtract["isSubtract"] = json!(true);
    raw["blockAreaList"] = json!([area.clone(), subtract.clone()]);
    let subtract_document = ChartDocument::from_value(raw.clone())?;
    preview
        .replace_chart(&subtract_document, None, &options)
        .await?;
    preview.render(3., vp);
    ensure!(
        preview.snapshot().bytes == hidden.bytes,
        "Matching subtract area did not cancel normal area"
    );
    raw["blockAreaList"] = json!([area.clone(), subtract.clone(), subtract]);
    preview
        .replace_chart(&ChartDocument::from_value(raw.clone())?, None, &options)
        .await?;
    preview.render(3., vp);
    ensure!(
        active.bytes == preview.snapshot().bytes,
        "Subtract parity did not restore the normal field"
    );
    let mut animated = area.clone();
    animated["moveEvents"] = json!([
        {"time":1.,"endPosition":{"x":0.5,"y":0.5},"easeTypeX":1,"easeTypeY":2},
        {"time":3.,"endPosition":{"x":0.65,"y":0.65}}
    ]);
    animated["scaleEvents"] = json!([
        {"time":1.,"anchor":{"x":0.5,"y":0.5},"scale":{"x":1.,"y":1.}},
        {"time":3.,"anchor":{"x":0.5,"y":0.5},"scale":{"x":0.5,"y":0.4}}
    ]);
    animated["rotateEvents"] = json!([
        {"time":1.,"anchor":{"x":0.5,"y":0.5},"rotation":0.},
        {"time":3.,"anchor":{"x":0.5,"y":0.5},"rotation":40.}
    ]);
    raw["blockAreaList"] = json!([animated]);
    preview
        .replace_chart(&ChartDocument::from_value(raw.clone())?, None, &options)
        .await?;
    preview.render(3., vp);
    let transformed = preview.snapshot();
    ensure!(
        transformed.bytes != active.bytes,
        "Field event geometry did not reach the GPU"
    );
    transformed.export_png(out.join("animated.png").to_str().unwrap());
    preview.render(1.75, vp);
    preview.render(3., vp);
    ensure!(
        transformed.bytes == preview.snapshot().bytes,
        "Animated field changed after scrubbing"
    );
    preview.replace_chart(&document, None, &options).await?;
    preview.render(3., vp);
    ensure!(
        active.bytes == preview.snapshot().bytes,
        "Replacing chart changed same frame"
    );
    check_editor_fields(&mut preview, &base, &options, &area, &hidden, out).await?;
    preview.replace_chart(&document, None, &options).await?;
    if !lightweight {
        editor_options.lightweight_noise_fields = true;
        preview.set_editor_options(&editor_options, 0)?;
        preview.render(3., vp);
        ensure!(
            preview.snapshot().bytes != active.bytes,
            "Switch did not change render quality"
        );
        editor_options.lightweight_noise_fields = false;
        preview.set_editor_options(&editor_options, 0)?;
        preview.render(3., vp);
        ensure!(
            preview.snapshot().bytes == active.bytes,
            "Switch left stale render targets"
        );
    }
    for (name, aspect) in [("square", 1.), ("portrait", 0.75), ("wide", 2.4)] {
        let mut options = options.clone();
        options.aspect_ratio = Some(aspect);
        preview.replace_chart(&document, None, &options).await?;
        preview.render(3., vp);
        preview
            .snapshot()
            .export_png(out.join(format!("{name}.png")).to_str().unwrap());
    }
    preview.fit_display([1600., 900.], 16. / 9.);
    preview.render(3., preview.target_viewport());
    ensure!(preview.snapshot().bytes.iter().any(|v| *v > 20));
    preview.replace_chart(&base, None, &options).await?;
    preview.render(3., preview.target_viewport());
    ensure!(preview.note_count() == 0);
    ensure!(
        document.as_json() == &raw_with_area(base.as_json(), area),
        "Preview mutated chart source"
    );
    std::fs::write(
        out.join("result.txt"),
        "PASS: five phases, exact repeated seek, subtract cancellation, replacement/removal, shader toggle, aspect and resize\n",
    )?;
    if let Some(chart_path) = chart_path {
        let path = Path::new(chart_path);
        let document = ChartDocument::from_value(serde_json::from_slice(&std::fs::read(path)?)?)?;
        let before = document.as_json().clone();
        let options = ProjectOptions::default();
        preview
            .replace_chart(&document, path.parent(), &options)
            .await?;
        preview.fit_display([1280., 720.], 16. / 9.);
        for beat in [322., 331.5, 332., 333., 333.49, 333.5, 334.] {
            let time = beat * 60. / 202.;
            preview.render(time, preview.target_viewport());
            preview.snapshot().export_png(
                out.join(format!("desultory-beat-{beat}.png"))
                    .to_str()
                    .unwrap(),
            );
        }
        ensure!(document.as_json() == &before, "User chart changed");
    }
    println!("PASS: Noise Fields Preview GPU regression (lightweight={lightweight})");
    Ok(())
}

async fn benchmark(out: &Path) -> Result<()> {
    let base = ChartDocument::empty("Noise Field benchmark", 120.)?;
    let mut raw = base.as_json().clone();
    raw["blockAreaList"] = json!([
        {
            "bottomLeftPercentage":{"x":0.08,"y":0.12},"topRightPercentage":{"x":0.76,"y":0.90},
            "appearTime":0.,"enableTime":0.5,"disableTime":8.,"disappearTime":9.,
            "rotateEvents":[
                {"time":2.,"anchor":{"x":0.5,"y":0.5},"rotation":-12.},
                {"time":4.,"anchor":{"x":0.5,"y":0.5},"rotation":12.}
            ]
        },{
            "bottomLeftPercentage":{"x":0.59,"y":0.14},"topRightPercentage":{"x":0.95,"y":0.74},
            "appearTime":1.,"enableTime":1.8,"disableTime":8.,"disappearTime":9.
        },{
            "bottomLeftPercentage":{"x":0.37,"y":0.34},"topRightPercentage":{"x":0.54,"y":0.63},
            "appearTime":0.,"enableTime":0.5,"disableTime":8.,"disappearTime":9.,"isSubtract":true
        },{
            "bottomLeftPercentage":{"x":0.70,"y":0.71},"topRightPercentage":{"x":0.94,"y":0.94},
            "appearTime":1.,"enableTime":3.35,"disableTime":8.,"disappearTime":9.
        }
    ]);
    let fields = ChartDocument::from_value(raw)?;
    let options = ProjectOptions::default();
    let mut preview = Preview::new(&base, None, &options).await?;
    let mut editor = EditorOptions {
        preview_hud: false,
        preview_particles: false,
        mark_active_line_id: false,
        highlight_current_line: false,
        ..Default::default()
    };
    let size = preview.render_size();
    let viewport = preview.target_viewport();
    let mut timings = [Vec::new(), Vec::new(), Vec::new()];
    for order in [[0, 1, 2], [2, 1, 0], [1, 0, 2]] {
        for mode in order {
            let chart = if mode == 0 { &base } else { &fields };
            preview.replace_chart(chart, None, &options).await?;
            editor.lightweight_noise_fields = mode == 2;
            preview.set_editor_options(&editor, 0)?;
            let mut draw = |t| {
                preview.render(t, viewport);
                unsafe {
                    get_internal_gl().flush();
                    macroquad::miniquad::gl::glFinish();
                }
            };
            for i in 0..4 {
                draw(2. + f64::from(i) / 30.);
            }
            let start = Instant::now();
            for i in 0..12 {
                draw(2.7 + f64::from(i) / 30.);
            }
            timings[mode].push(start.elapsed().as_secs_f64() * 1000. / 12.);
        }
    }
    let [base, full, light] = timings.map(|mut runs| {
        runs.sort_by(f64::total_cmp);
        runs[1]
    });
    let report = format!(
        "Noise Field benchmark {}x{} (ms/frame, median of three batches): no fields {base:.2}, default {full:.2}, lightweight {light:.2}, {:.2}x total speedup",
        size[0],
        size[1],
        full / light
    );
    std::fs::write(out.join("performance.txt"), &report)?;
    println!("{report}");
    ensure!(
        light < full * 0.7,
        "Lightweight rendering reduced frame time by less than 30%"
    );
    Ok(())
}
fn raw_with_area(base: &serde_json::Value, area: serde_json::Value) -> serde_json::Value {
    let mut raw = base.clone();
    raw["blockAreaList"] = json!([area]);
    raw
}

fn colored_pixels(image: &Image, background: &Image, axis: usize) -> usize {
    image
        .bytes
        .as_chunks::<4>()
        .0
        .iter()
        .zip(background.bytes.as_chunks::<4>().0)
        .filter(|(p, base)| {
            let gain = |i: usize| i16::from(p[i]) - i16::from(base[i]);
            gain(axis) > 12 && (0..3).all(|i| i == axis || gain(axis) > gain(i) + 10)
        })
        .count()
}

async fn check_editor_fields(
    preview: &mut Preview,
    base: &ChartDocument,
    options: &ProjectOptions,
    area: &serde_json::Value,
    hidden: &Image,
    out: &std::path::Path,
) -> Result<()> {
    let vp = preview.target_viewport();
    let count = |image: &Image, axis: usize| colored_pixels(image, hidden, axis);
    let mut raw = base.as_json().clone();
    for (name, rgb, axis) in [("green", [0, 255, 0], 1), ("blue", [20, 40, 255], 2)] {
        let mut field = area.clone();
        field["phiStudioColor"] = json!(rgb);
        raw["blockAreaList"] = json!([field]);
        let doc = ChartDocument::from_value(raw.clone())?;
        preview.replace_chart(&doc, None, options).await?;
        for (phase, t) in [("disabled", 1.25), ("ready", 1.75), ("active", 3.)] {
            preview.render(t, vp);
            let frame = preview.snapshot();
            frame.export_png(out.join(format!("{name}-{phase}.png")).to_str().unwrap());
            ensure!(
                count(&frame, axis) > 1000,
                "Colored {name} {phase} lost its palette ({} pixels)",
                count(&frame, axis)
            );
            preview.render(0., vp);
            preview.render(t, vp);
            ensure!(
                frame.bytes == preview.snapshot().bytes,
                "Colored field changed after seek"
            );
        }
        let mut subtract = raw["blockAreaList"][0].clone();
        subtract["isSubtract"] = json!(true);
        raw["blockAreaList"].as_array_mut().unwrap().push(subtract);
        preview
            .replace_chart(&ChartDocument::from_value(raw.clone())?, None, options)
            .await?;
        preview.render(3., vp);
        ensure!(
            preview.snapshot().bytes == hidden.bytes,
            "Colored subtract masks left stale pixels"
        );
    }
    let mut field = area.clone();
    field["phiStudioColorEvents"] = json!([{"startTime":[2,0,1],"endTime":[6,0,1],"start":[0,255,0],"end":[20,40,255],"easingType":1}]);
    raw["blockAreaList"] = json!([field]);
    preview
        .replace_chart(&ChartDocument::from_value(raw.clone())?, None, options)
        .await?;
    preview.render(2., vp);
    let first = preview.snapshot();
    preview.render(3., vp);
    ensure!(
        first.bytes != preview.snapshot().bytes,
        "Color animation did not reach GPU"
    );
    // Exercise the emitted JSON through the real parser, without the editor's
    // authoring backup restoration. This also validates strict RGB byte types.
    let colored_doc = ChartDocument::from_value(raw.clone())?;
    let (mut exported, resources) =
        phistudio_core::noise_fields::export::prepare(&colored_doc, &[])?;
    exported
        .as_object_mut()
        .unwrap()
        .shift_remove(phistudio_core::noise_fields::export::SOURCE);
    let root = tempfile::tempdir()?;
    for (name, bytes) in resources {
        let path = root.path().join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, bytes)?;
    }
    let exported = ChartDocument::from_value(exported)?;
    preview
        .replace_chart(&exported, Some(root.path()), options)
        .await?;
    preview.render(3., vp);
    ensure!(
        preview.note_count() == 0,
        "Generated field guides introduced notes"
    );
    let next = json!({"Name":"Next GPU","bottomLeft":{"x":-405.,"y":-270.},"topRight":{"x":405.,"y":270.},"appearTime":[2,0,1],"disappearTime":[10,0,1],"activeIntervals":[{"startTime":[4,0,1],"endTime":[8,0,1]}],"isInvert":false});
    raw["blockAreaList"] = json!([next.clone()]);
    preview
        .replace_chart(&ChartDocument::from_value(raw.clone())?, None, options)
        .await?;
    preview.render(3., vp);
    let next_active = preview.snapshot();
    ensure!(count(&next_active, 0) > 1000, "Next field is invisible");
    next_active.export_png(out.join("next-active.png").to_str().unwrap());
    preview.render(1.75, vp);
    preview
        .snapshot()
        .export_png(out.join("next-ready.png").to_str().unwrap());
    preview.render(3., vp);
    ensure!(
        next_active.bytes == preview.snapshot().bytes,
        "Next seek was stateful"
    );
    let mut sub = next.clone();
    sub["isInvert"] = json!(true);
    raw["blockAreaList"] = json!([sub.clone(), sub.clone(), sub.clone()]);
    preview
        .replace_chart(&ChartDocument::from_value(raw.clone())?, None, options)
        .await?;
    preview.render(3., vp);
    ensure!(
        count(&preview.snapshot(), 0) > 1000,
        "Three Next inversions lost XOR coverage"
    );
    raw["noiseAreaOptions"] = json!({"ignoreTripleInversion":true});
    preview
        .replace_chart(&ChartDocument::from_value(raw.clone())?, None, options)
        .await?;
    preview.render(3., vp);
    ensure!(
        preview.snapshot().bytes == hidden.bytes,
        "Single inversion option did not cancel three overlaps"
    );
    raw["noiseAreaOptions"] = json!({"ignoreTripleInversion":false});
    raw["blockAreaList"] = json!([next, sub.clone(), sub.clone(), sub]);
    preview
        .replace_chart(&ChartDocument::from_value(raw)?, None, options)
        .await?;
    preview.render(3., vp);
    ensure!(
        preview.snapshot().bytes == hidden.bytes,
        "Next normal union XOR subtract coverage did not cancel"
    );
    Ok(())
}
