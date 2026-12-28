//! Linux test host for the same editor protocol as the Android activity.
mod alpha;
#[path = "alpha/render.rs"]
mod render;
mod web_probe;
use anyhow::{Result, ensure};
use macroquad::prelude::*;
use serde_json::json;
use std::io::{self, BufRead};

fn main() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = std::env::args_os()
        .nth(1)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| temp.path().into());
    let mut session = alpha::Session::new(&root)?;
    if std::env::args().nth(2).as_deref() == Some("--render") {
        macroquad::Window::from_config(
            Conf {
                window_width: 960,
                window_height: 540,
                ..Default::default()
            },
            async move {
                if let Err(e) = replay(&mut session).await {
                    eprintln!("{e:#}");
                    std::process::exit(1);
                }
            },
        );
    } else {
        for line in io::stdin().lock().lines() {
            let response = session
                .request(&line?)
                .unwrap_or_else(|e| json!({"error":e.to_string()}));
            println!("{response}");
        }
    }
    Ok(())
}

async fn replay(session: &mut alpha::Session) -> Result<()> {
    let rt = tokio::runtime::Runtime::new()?;
    let _guard = rt.enter();
    let mut player = render::Player::new(session.editor.document())?;
    player.levels(0., 0.)?;
    player.configure(&session.preferences.options(), session.active)?;
    let area: [f32; 4] = std::env::args()
        .nth(3)
        .map(|s| serde_json::from_str(&s))
        .transpose()?
        .unwrap_or([0., 0., 1., 1.]);
    let mut checked_frame = false;
    for line in io::stdin().lock().lines() {
        let state = session.request(&line?)?;
        if state["configured"] == true {
            player.configure(&session.preferences.options(), session.active)?;
            continue;
        }
        let snapshot = session.snapshot();
        let incremental = player.try_update(&snapshot, &session.editor);
        let media = if incremental {
            None
        } else {
            player.replace(snapshot)?
        };
        if media
            .as_ref()
            .is_some_and(|report| report["duration"].as_f64().unwrap_or_default() > 0.)
        {
            player.transport(300, true, 0.75);
            ensure!(player.draw(area)? >= 300);
        }
        player.transport(
            if state["title"] == "Meridian" {
                18000
            } else {
                300
            },
            false,
            1.,
        );
        player.draw(area)?;
        if !checked_frame && state["title"] == "Meridian" {
            let frame = macroquad::prelude::get_screen_data();
            ensure!(
                frame.bytes.chunks_exact(4).filter(|p| p[0] > 80).count() > 300,
                "blank preview"
            );
            checked_frame = true;
        }
        next_frame().await;
        ensure!(state["revision"] == session.revision);
        let duration = media
            .as_ref()
            .and_then(|report| report["duration"].as_f64());
        let bins = media
            .as_ref()
            .and_then(|report| report["peaks"].as_array())
            .map(Vec::len);
        println!(
            "{}",
            json!({"ok":session.revision,"incremental":incremental,"duration":duration,"bins":bins})
        );
    }
    Ok(())
}
