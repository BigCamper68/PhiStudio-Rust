use anyhow::Result;
use macroquad::prelude::*;
use phistudio_core::{ChartDocument, ProjectOptions};
use phistudio_prpr::Preview;
use std::sync::Arc;
use std::time::Instant;

pub struct Player {
    preview: Preview,
    origin: Instant,
    offset: f64,
    playing: bool,
    rate: f64,
    seek: bool,
    available: bool,
}

impl Player {
    pub fn new(chart: &ChartDocument) -> Result<Self> {
        let mut preview =
            pollster::block_on(Preview::new(chart, None, &ProjectOptions::default()))?;
        preview.set_audio_levels(0., 0.)?;
        Ok(Self {
            preview,
            origin: Instant::now(),
            offset: 0.,
            playing: false,
            rate: 1.,
            seek: true,
            available: true,
        })
    }

    pub fn replace(&mut self, chart: Arc<ChartDocument>) -> Result<()> {
        self.available = false;
        pollster::block_on(
            self.preview
                .replace_chart(&chart, None, &ProjectOptions::default()),
        )?;
        self.available = true;
        self.seek = true;
        Ok(())
    }

    pub fn transport(&mut self, ms: i32, playing: bool, rate: f64) {
        self.rate = rate;
        self.origin = Instant::now();
        self.offset = f64::from(ms.max(0)) / 1000.;
        self.playing = playing;
        self.seek = true;
    }

    // Web layout uses top-left coordinates normalized to the whole SurfaceView.
    pub fn draw(&mut self, area: [f32; 4]) -> Result<i32> {
        if !self.playing && !self.seek {
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
        let seconds = self.offset
            + if self.playing {
                self.origin.elapsed().as_secs_f64() * self.rate
            } else {
                0.
            };
        if self.available && (self.playing || self.seek) {
            self.preview
                .set_playback(seconds, self.playing, self.seek)?;
            self.seek = false;
            self.preview.render(seconds, self.preview.target_viewport());
            // SAFETY: this is the GL thread after prpr has flushed the offscreen pass.
            unsafe { get_internal_gl() }.quad_gl.viewport(None);
        }
        clear_background(BLACK);
        if self.available {
            let screen = vec2(screen_width(), screen_height());
            let bounds = screen * vec2(area[2], area[3]);
            let size = vec2(16., 9.) * (bounds.x / 16.).min(bounds.y / 9.);
            let pos = screen * vec2(area[0], area[1]) + (bounds - size) * 0.5;
            draw_texture_ex(
                self.preview.render_texture(),
                pos.x,
                pos.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(size),
                    flip_y: true,
                    ..Default::default()
                },
            );
        }
        Ok((seconds * 1000.) as i32)
    }
}
