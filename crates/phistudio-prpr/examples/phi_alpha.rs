//! Test-only Android entry point. The Java executor serializes editor commands.
#![cfg(target_os = "android")]
mod alpha;
#[path = "alpha/render.rs"]
mod render;
mod web_probe;

use alpha::Session;
use anyhow::{Result, anyhow};
use jni::{
    JNIEnv,
    objects::{JClass, JString},
    sys::jstring,
};
use macroquad::prelude::*;
use phistudio_core::ChartDocument;
use serde_json::json;
use std::{
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicI32, Ordering},
    },
};

static SESSION: Mutex<Option<Session>> = Mutex::new(None);
static NEXT: Mutex<Option<Arc<ChartDocument>>> = Mutex::new(None);
static MOVE: Mutex<Option<(i32, bool, f32)>> = Mutex::new(None);
static AREA: Mutex<[f32; 4]> = Mutex::new([0.; 4]);
static CLOCK: AtomicI32 = AtomicI32::new(-1);
static ERROR: AtomicI32 = AtomicI32::new(0);

fn handle(root: &str, input: &str) -> Result<String> {
    let mut slot = SESSION.lock().map_err(|_| anyhow!("Editor unavailable"))?;
    let init = slot.is_none();
    if init {
        *slot = Some(Session::new(Path::new(root))?);
    }
    let session = slot.as_mut().ok_or_else(|| anyhow!("Cannot open editor"))?;
    let before = session.revision;
    let state = session.request(input)?;
    if init || session.revision != before || state["revision"] == 0 {
        *NEXT.lock().map_err(|_| anyhow!("Preview unavailable"))? =
            Some(session.editor.document_snapshot());
    }
    Ok(state.to_string())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_phistudio_alpha_Studio_command(
    mut env: JNIEnv,
    _: JClass,
    root: JString,
    input: JString,
) -> jstring {
    let result = (|| -> Result<String> {
        let root: String = env.get_string(&root)?.into();
        let input: String = env.get_string(&input)?.into();
        handle(&root, &input)
    })()
    .unwrap_or_else(|e| json!({"error":e.to_string()}).to_string());
    env.new_string(result)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_phistudio_alpha_Studio_layout(
    _: JNIEnv,
    _: JClass,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) {
    if [x, y, w, h].iter().all(|n| (0.0..=1.0).contains(n))
        && let Ok(mut area) = AREA.lock()
    {
        *area = [x, y, w, h];
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_phistudio_alpha_Studio_transport(
    _: JNIEnv,
    _: JClass,
    time: i32,
    playing: u8,
    rate: f32,
) {
    if !(0.25..=2.).contains(&rate) {
        return;
    }
    if let Ok(mut request) = MOVE.lock() {
        *request = Some((time, playing != 0, rate));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_phistudio_alpha_Studio_clock(_: JNIEnv, _: JClass) -> i32 {
    if ERROR.load(Ordering::Acquire) != 0 {
        return -2;
    }
    CLOCK.load(Ordering::Acquire)
}

#[unsafe(no_mangle)]
pub extern "C" fn quad_main() {
    CLOCK.store(-1, Ordering::Release);
    ERROR.store(0, Ordering::Release);
    if let Ok(mut state) = SESSION.lock()
        && let Some(s) = state.as_mut()
        && let Ok(mut next) = NEXT.lock()
    {
        *next = Some(s.editor.document_snapshot());
    }
    macroquad::Window::from_config(
        Conf {
            window_title: "PhiStudio Alpha".into(),
            ..Default::default()
        },
        async {
            if run().await.is_err() {
                ERROR.store(1, Ordering::Release);
                loop {
                    next_frame().await;
                }
            }
        },
    );
}

async fn run() -> Result<()> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let _guard = rt.enter();
    let mut player = render::Player::new(&alpha::demo()?)?;
    loop {
        let next = NEXT.lock().ok().and_then(|mut slot| slot.take());
        if let Some(chart) = next {
            ERROR.store(i32::from(player.replace(chart).is_err()), Ordering::Release);
        }
        if let Some((ms, playing, rate)) = MOVE.lock().ok().and_then(|mut slot| slot.take()) {
            player.transport(ms, playing, rate.into());
        }
        let area = AREA.lock().map(|area| *area).unwrap_or_default();
        let ms = player.draw(area)?;
        next_frame().await;
        CLOCK.store(ms, Ordering::Release);
    }
}
