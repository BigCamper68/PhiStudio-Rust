//! Native frame source for the standalone Android WebView benchmark.
#![cfg(target_os = "android")]

mod web_probe;
use anyhow::Result;
use macroquad::prelude::*;
use phistudio_core::ProjectOptions;
use phistudio_prpr::Preview;
use std::{
    ffi::c_void,
    sync::{
        Mutex,
        atomic::{AtomicI32, Ordering},
    },
    time::Instant,
};

#[link(name = "c++_shared")]
unsafe extern "C" {}

static CLOCK_MS: AtomicI32 = AtomicI32::new(-1);
static PHASE: AtomicI32 = AtomicI32::new(0);
static TIMELINE: Mutex<Vec<i32>> = Mutex::new(Vec::new());
static TRANSPORT: AtomicI32 = AtomicI32::new(-1);
static SAMPLES: Mutex<Vec<i32>> = Mutex::new(Vec::new());

// One primitive-only JNI call for phase transitions and reading completed samples.
// Commands 0..30000 read finished samples. The following range reads
// the read-only timeline before starting the first web measurement.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_phistudio_webprobe_Benchmark_nativeStat(
    _: *mut c_void,
    _: *mut c_void,
    command: i32,
) -> i32 {
    if command == -1 {
        return CLOCK_MS.load(Ordering::Acquire);
    }
    if command == -5 || command >= 30_000 {
        let Ok(notes) = TIMELINE.lock() else {
            return -1;
        };
        return if command == -5 {
            notes.len() as i32
        } else {
            notes
                .get((command - 30_000) as usize)
                .copied()
                .unwrap_or(-1)
        };
    }
    let Ok(mut samples) = SAMPLES.lock() else {
        return -1;
    };
    match command {
        -4 => {
            PHASE.store(-1, Ordering::Release);
            0
        }
        -2 => {
            samples.clear();
            PHASE.fetch_add(1, Ordering::Release);
            0
        }
        -3 => {
            PHASE.fetch_add(1, Ordering::Release);
            samples.len() as i32
        }
        i => samples.get(i as usize).copied().unwrap_or(-1),
    }
}

// Playback controls are enabled only after all samples are frozen.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_phistudio_webprobe_Benchmark_nativeTransport(
    _: *mut c_void,
    _: *mut c_void,
    ms: i32,
    playing: u8,
) {
    if PHASE.load(Ordering::Acquire) == -1 && (0..60_000).contains(&ms) {
        TRANSPORT.store(ms * 2 + i32::from(playing != 0), Ordering::Release);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn quad_main() {
    PHASE.store(0, Ordering::Release);
    TRANSPORT.store(-1, Ordering::Release);
    CLOCK_MS.store(-1, Ordering::Release);
    macroquad::Window::from_config(
        Conf {
            window_title: "PhiStudio Web Probe".into(),
            sample_count: 1,
            ..Default::default()
        },
        async {
            if run().await.is_err() {
                CLOCK_MS.store(-2, Ordering::Release);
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
    let (chart, notes) = web_probe::dense_chart()?;
    *TIMELINE
        .lock()
        .map_err(|_| anyhow::anyhow!("Timeline unavailable"))? = notes;
    let mut preview = pollster::block_on(Preview::new(&chart, None, &ProjectOptions::default()))?;
    preview.set_audio_levels(0., 0.)?;
    let mut start = Instant::now();
    let mut previous = 60.;
    let mut playing = true;
    let mut position = 0.;
    let mut phase = 0;
    loop {
        let current = PHASE.load(Ordering::Acquire);
        let before = Instant::now();
        if current != phase {
            start = before;
            previous = 60.;
            phase = current;
            if phase == -1 {
                position = 0.;
                playing = false;
            }
        }
        let request = TRANSPORT.swap(-1, Ordering::AcqRel);
        if phase == -1 && request >= 0 {
            playing = request & 1 == 1;
            position = f64::from(request / 2) / 1000.;
            start = before;
        }
        if !playing && request < 0 {
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
        let seconds = if playing {
            (position + start.elapsed().as_secs_f64()) % 60.
        } else {
            position
        };
        preview.set_playback(seconds, playing, request >= 0 || seconds < previous)?;
        previous = seconds;
        preview.render(seconds, preview.target_viewport());
        // SAFETY: prpr has flushed on this GL thread. Drop its offscreen viewport.
        unsafe { get_internal_gl() }.quad_gl.viewport(None);
        clear_background(BLACK);
        let size = vec2(screen_width(), screen_height());
        let target = vec2(16., 9.) * (size.x / 16.).min(size.y / 9.);
        let offset = (size - target) * 0.5;
        draw_texture_ex(
            preview.render_texture(),
            offset.x,
            offset.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(target),
                flip_y: true,
                ..Default::default()
            },
        );
        next_frame().await;
        CLOCK_MS.store((seconds * 1000.) as i32, Ordering::Release);
        if phase % 2 == 1 {
            let micros = before.elapsed().as_micros().min(i32::MAX as u128) as i32;
            if let Ok(mut samples) = SAMPLES.lock()
                && PHASE.load(Ordering::Acquire) == phase
                && samples.len() < 30000
            {
                samples.push(micros);
            }
        }
    }
}
