//! Native half of tools/web-preview/native.py. Fixed 16:9 demo, one GL context.
mod web_probe;
use anyhow::{Result, ensure};
use macroquad::prelude::*;
use phistudio_core::{ProjectOptions, load_chart};
use phistudio_prpr::Preview;
use phistudio_sdk::{Effect, UiEvent, Widget};
use serde::Deserialize;
use serde_json::json;
use std::{
    io::{self, BufRead},
    path::Path,
    sync::mpsc::{self, TryRecvError},
    time::{Duration, Instant},
};

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Request {
    Layout { generation: u64, viewport: [i32; 4] },
    Pick { generation: u64, pick: [f32; 2] },
    Panel(UiEvent),
    Measure { seconds: u32, clock: bool },
}

// Exercise the SDK wire format without starting the Wasm runtime.
fn panel(text: String) -> Effect {
    Effect::Panel {
        id: "statistics".into(),
        widgets: vec![
            Widget::Button {
                id: "count".into(),
                text: "Count notes on active line".into(),
                enabled: true,
            },
            Widget::Label { text },
        ],
    }
}

fn main() {
    macroquad::Window::from_config(
        Conf {
            window_title: "PhiStudio native probe".into(),
            window_width: 960,
            window_height: 540,
            window_resizable: false,
            sample_count: 1,
            ..Default::default()
        },
        async {
            if let Err(error) = run().await {
                eprintln!("Web preview failed: {error:#}");
                std::process::exit(1);
            }
        },
    );
}

async fn present(preview: &mut Preview, time: f64) {
    preview.render(time, preview.target_viewport());
    // The pinned Macroquad resets the camera matrix but retains the offscreen viewport.
    // This runs on the render thread after prpr has flushed the target.
    unsafe { get_internal_gl() }.quad_gl.viewport(None);
    clear_background(BLACK);
    draw_texture_ex(
        preview.render_texture(),
        0.,
        0.,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(screen_width(), screen_height())),
            flip_y: true,
            ..Default::default()
        },
    );
    next_frame().await;
}

async fn run() -> Result<()> {
    let rt = tokio::runtime::Runtime::new()?;
    let _guard = rt.enter();
    if std::env::args().nth(1).as_deref() == Some("--dense-check") {
        let (chart, timeline) = web_probe::dense_chart()?;
        ensure!(chart.line_count() == 4 && timeline.len() == 2400);
        for (i, &packed) in timeline.iter().enumerate() {
            ensure!(packed >> 2 == i as i32 * 25 && packed & 3 == i as i32 % 4);
        }
        let mut preview =
            pollster::block_on(Preview::new(&chart, None, &ProjectOptions::default()))?;
        ensure!(preview.note_count() == 2400);
        preview.set_audio_levels(0., 0.)?;
        let mut last = None;
        for t in [0., 12.5, 37.25, 59.975, 1.25] {
            preview.set_playback(t, false, true)?;
            present(&mut preview, t).await;
            let pixels = preview.snapshot().bytes;
            ensure!(last.as_ref() != Some(&pixels), "Stale preview at {t}");
            last = Some(pixels);
        }
        // Replay the actual panel's (milliseconds, playing) commands in order.
        if let Some(input) = std::env::args().nth(2) {
            let controls: Vec<(u32, bool)> = serde_json::from_str(&input)?;
            for (ms, playing) in controls {
                ensure!(ms < 60_000);
                let seconds = f64::from(ms) / 1000.;
                preview.set_playback(seconds, playing, true)?;
                present(&mut preview, seconds).await;
                let next = if playing { seconds + 0.05 } else { seconds };
                let original = preview.snapshot().bytes;
                preview.set_playback(next, playing, false)?;
                present(&mut preview, next).await;
                ensure!(
                    (original != preview.snapshot().bytes) == playing,
                    "Unexpected playback at {ms} ms"
                );
            }
        }
        println!("{}", json!({"timeline": timeline}));
        return Ok(());
    }
    let chart = load_chart(Path::new("assets/charts/phistudio-demo.rpe.json"))?;
    let mut preview = pollster::block_on(Preview::new(&chart, None, &ProjectOptions::default()))?;
    ensure!(
        (screen_width(), screen_height()) == (960., 540.),
        "Expected 960x540"
    );
    let (tx, rx) = mpsc::sync_channel(4);
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut generation = 0;
    preview.set_playback(0.3, false, true)?;
    present(&mut preview, 0.3).await;
    println!(
        "{}",
        json!({"ready":preview.render_size(), "panel":panel("Note Statistics".into())})
    );
    loop {
        let line = match rx.try_recv() {
            Ok(line) => line,
            Err(TryRecvError::Disconnected) => return Ok(()),
            Err(TryRecvError::Empty) => {
                present(&mut preview, 0.3).await;
                continue;
            }
        };
        match serde_json::from_str(&line)? {
            Request::Layout {
                generation: id,
                viewport,
            } => {
                ensure!(
                    id > generation && viewport == [0, 0, 960, 540],
                    "Invalid layout"
                );
                generation = id;
                println!("{}", json!({"layout":generation}));
            }
            Request::Pick {
                generation: id,
                pick,
            } => {
                if generation == 0 || id != generation {
                    println!("{}", json!({"stale":id}));
                    continue;
                }
                ensure!(pick.iter().all(|v| (0.0..=1.0).contains(v)), "Invalid pick");
                let note = preview.pick_note(pick, [12. / 960., 12. / 540.])?;
                present(&mut preview, 0.3).await;
                println!("{}", json!({"picked":note.map(|n| [n.line,n.index])}));
            }
            Request::Panel(event) => {
                ensure!(
                    event.panel == "statistics" && event.widget == "count" && event.value.is_null(),
                    "Unexpected widget event"
                );
                let count = chart.iter_notes(0).count();
                println!("{}", json!({"panel":panel(format!("Notes: {count}"))}));
            }
            Request::Measure { seconds, clock } => {
                ensure!((1..=120).contains(&seconds), "Expected 1 to 120 seconds");
                measure(&mut preview, seconds, clock).await?;
                return Ok(());
            }
        }
    }
}

async fn measure(preview: &mut Preview, seconds: u32, web: bool) -> Result<()> {
    let mut intervals = Vec::new();
    let mut previous = 0.;
    let start = Instant::now();
    let mut last = start;
    let mut elapsed = Duration::ZERO;
    let mut next_update = Duration::ZERO;
    while elapsed.as_secs() < u64::from(seconds) + 2 {
        // Loop the short demo on wall time. Both paths use the same timeline.
        let time = elapsed.as_secs_f64() % 2.5;
        preview.set_playback(time, true, time < previous || elapsed.is_zero())?;
        previous = time;
        if web && elapsed >= next_update {
            println!("{}", json!({"clock":time}));
            next_update = elapsed + Duration::from_secs_f64(1. / 30.);
        }
        present(preview, time).await;
        let now = Instant::now();
        if elapsed.as_secs() >= 2 {
            intervals.push((now - last).as_secs_f64() * 1000.);
        }
        last = now;
        elapsed = now - start;
    }
    ensure!(!intervals.is_empty(), "No frames after warmup");
    intervals.sort_by(f64::total_cmp);
    let count = intervals.len();
    let percentile = |p: usize| intervals[(count * p).div_ceil(100) - 1];
    println!(
        "{}",
        json!({
            "frames":count, "fps":1000. * count as f64 / intervals.iter().sum::<f64>(),
            "p50_ms":percentile(50), "p95_ms":percentile(95), "p99_ms":percentile(99),
            "over_16_67_ms":intervals.iter().filter(|&&ms| ms > 1000. / 60.).count(),
        })
    );
    Ok(())
}
