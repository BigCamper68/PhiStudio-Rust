use crate::alpha::Snapshot;
use anyhow::Result;
use macroquad::prelude::*;
use phistudio_core::{ChartDocument, ProjectOptions};
use phistudio_prpr::Preview;
use serde_json::{Value, json};

pub struct Player {
    preview: Preview,
    generation: Option<u64>,
    revision: u64,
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
        preview.set_audio_levels(0.8, 0.6)?;
        Ok(Self {
            preview,
            generation: None,
            revision: 0,
            offset: 0.,
            playing: false,
            rate: 1.,
            seek: true,
            available: true,
        })
    }

    // The GL thread can borrow the change history if the worker has
    // finished. Never wait for the worker or apply changes across projects.
    pub fn try_update(&mut self, snapshot: &Snapshot, editor: &phistudio_core::Editor) -> bool {
        if self.available
            && self.generation == Some(snapshot.generation)
            && self.revision.checked_add(1) == Some(snapshot.revision)
            && editor.revision() == snapshot.revision
            && std::sync::Arc::ptr_eq(&snapshot.doc, &editor.document_snapshot())
            && pollster::block_on(self.preview.try_apply_edit(
                editor,
                self.revision,
                &snapshot.options,
            ))
            .is_some()
        {
            self.revision = snapshot.revision;
            self.seek = true;
            return true;
        }
        false
    }

    pub fn replace(&mut self, snapshot: Snapshot) -> Result<Option<Value>> {
        self.available = false;
        self.preview.set_playback(self.offset, false, true)?;
        pollster::block_on(self.preview.replace_chart(
            &snapshot.doc,
            snapshot.assets.as_deref(),
            &snapshot.options,
        ))?;
        self.revision = snapshot.revision;
        self.available = true;
        self.seek = true;
        if self.generation == Some(snapshot.generation) {
            return Ok(None);
        }
        self.generation = Some(snapshot.generation);
        // Share native decoded PCM. At most 48k peak samples cross the bridge,
        // once per loaded project, independent of subsequent chart edits.
        let mut peaks = Vec::new();
        let mut duration = 0.;
        if let Some(clip) = self.preview.analysis_music() {
            duration = clip.length();
            let step = clip
                .frames()
                .len()
                .div_ceil(48000)
                .max(clip.sample_rate() as usize / 100)
                .max(1);
            peaks = clip
                .frames()
                .chunks(step)
                .map(|slice| {
                    let peak = slice
                        .iter()
                        .map(|f| f.0.abs().max(f.1.abs()))
                        .fold(0f32, f32::max);
                    (peak * 255.) as u8
                })
                .collect()
        }
        Ok(Some(
            json!({"generation":snapshot.generation,"peaks":peaks,"duration":duration,"warning":self.preview.resource_warning()}),
        ))
    }

    pub fn configure(
        &mut self,
        options: &phistudio_core::EditorOptions,
        line: usize,
    ) -> Result<()> {
        self.preview.set_editor_options(options, line)?;
        self.seek = true;
        Ok(())
    }

    pub fn levels(&mut self, music: f32, hits: f32) -> Result<()> {
        self.preview.set_audio_levels(music, hits)
    }

    pub fn transport(&mut self, ms: i32, playing: bool, rate: f64) {
        self.rate = rate;

        self.offset = f64::from(ms.max(0)) / 1000.;
        self.playing = playing;
        self.seek = true;
    }

    // Web layout uses top-left coordinates normalized to the whole SurfaceView.
    pub fn draw(&mut self, area: [f32; 4]) -> Result<i32> {
        if !self.playing && !self.seek {
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
        let mut seconds = self.offset;
        if self.available && (self.playing || self.seek) {
            if self.seek {
                self.preview.set_playback_rate(self.rate)?;
                self.preview.set_playback(self.offset, self.playing, true)?;
                self.seek = false;
            }
            if self.playing {
                seconds = self.preview.advance_transport()?;
                self.offset = seconds;
            }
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
