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

use serde_json::json;
use std::{
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicI32, Ordering},
    },
};

static SESSION: Mutex<Option<Session>> = Mutex::new(None);
static NEXT: Mutex<Option<alpha::Snapshot>> = Mutex::new(None);
static MOVE: Mutex<Option<(i32, bool, f32)>> = Mutex::new(None);
static CONFIG: Mutex<Option<(phistudio_core::EditorOptions, usize)>> = Mutex::new(None);
static LEVELS: Mutex<Option<(f32, f32)>> = Mutex::new(None);
static MEDIA: Mutex<Option<String>> = Mutex::new(None);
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
    if init || state["configured"] == true {
        *CONFIG
            .lock()
            .map_err(|_| anyhow!("Preferences unavailable"))? =
            Some((session.preferences.options(), session.active));
    }
    if init || session.revision != before {
        *NEXT.lock().map_err(|_| anyhow!("Preview unavailable"))? = Some(session.snapshot());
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
    if !phistudio_core::PLAYBACK_RATES.contains(&f64::from(rate)) {
        return;
    }
    if let Ok(mut request) = MOVE.lock() {
        *request = Some((time, playing != 0, rate));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_phistudio_alpha_Studio_suspend(_: JNIEnv, _: JClass) {
    phistudio_prpr::suspend_audio();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_phistudio_alpha_Studio_levels(
    _: JNIEnv,
    _: JClass,
    music: f32,
    hits: f32,
) {
    if music.is_finite()
        && hits.is_finite()
        && let Ok(mut slot) = LEVELS.lock()
    {
        *slot = Some((music, hits));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_phistudio_alpha_Studio_media(env: JNIEnv, _: JClass) -> jstring {
    MEDIA
        .lock()
        .ok()
        .and_then(|mut slot| slot.take())
        .and_then(|s| env.new_string(s).ok())
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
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
        *next = Some(s.snapshot());
        if let Ok(mut config) = CONFIG.lock() {
            *config = Some((s.preferences.options(), s.active));
        }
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
            let updated = SESSION.try_lock().ok().is_some_and(|guard| {
                guard
                    .as_ref()
                    .is_some_and(|s| player.try_update(&chart, &s.editor))
            });
            let result = if updated {
                Ok(None)
            } else {
                player.replace(chart)
            };
            match result {
                Ok(media) => {
                    if let Some(media) = media
                        && let Ok(mut slot) = MEDIA.lock()
                    {
                        *slot = Some(media.to_string());
                    }
                    ERROR.store(0, Ordering::Release);
                }
                Err(_) => ERROR.store(1, Ordering::Release),
            }
        }
        if let Some((options, line)) = CONFIG.lock().ok().and_then(|mut slot| slot.take())
            && player.configure(&options, line).is_err()
        {
            ERROR.store(1, Ordering::Release);
        }
        if let Some((music, hits)) = LEVELS.lock().ok().and_then(|mut slot| slot.take()) {
            player.levels(music, hits)?;
        }
        if let Some((ms, playing, rate)) = MOVE.lock().ok().and_then(|mut slot| slot.take()) {
            player.transport(ms, playing, rate.into());
        }
        let area = AREA.lock().map(|area| *area).unwrap_or_default();
        let ms = match player.draw(area) {
            Ok(ms) => ms,
            Err(_) => {
                phistudio_prpr::suspend_audio();
                player.transport(CLOCK.load(Ordering::Acquire), false, 1.);
                ERROR.store(1, Ordering::Release);
                -2
            }
        };
        next_frame().await;
        CLOCK.store(ms, Ordering::Release);
    }
}
