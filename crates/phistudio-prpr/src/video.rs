//! Offline frames retain the original parser, Judge, particles, Paint and FX.
use crate::Preview;
use anyhow::{Result, ensure};
use macroquad::prelude::*;
use phistudio_core::video::VideoPlan;

mod audio;
pub use audio::MovieAudio;
pub(crate) mod hud_motion;
mod presentation;
use hud_motion::HudMotion;
pub use presentation::{MovieCredits, MoviePresentation, default_movie_avatar};

impl Preview {
    /// Exact output size; display scaling and UI density never affect the movie.
    pub fn begin_movie(&mut self, plan: VideoPlan) -> Result<()> {
        ensure!(
            !self.movie_disposed,
            "Video renderer has already been disposed"
        );
        self.movie_hud = (self.editor_options.preview_hud
            && (plan.opening_frames > 0 || plan.results_frames > 0))
            .then(HudMotion::new)
            .transpose()?;
        self.hud_pose = Default::default();
        let mut maximum = 0;
        unsafe {
            macroquad::miniquad::gl::glGetIntegerv(
                macroquad::miniquad::gl::GL_MAX_TEXTURE_SIZE,
                &mut maximum,
            );
        }
        ensure!(
            maximum > 0 && plan.width <= maximum as u32 && plan.height <= maximum as u32,
            "Video resolution exceeds this GPU's texture limit"
        );
        unsafe { get_internal_gl() }.flush();
        let next = render_target(plan.width, plan.height);
        let retired = std::mem::replace(&mut self.target, next);
        retired.delete();
        self.resource.last_vp = (0, 0, 0, 0);
        self.chart.reset();
        self.judge.reset();
        self.needs_seek = false;
        self.clear_particles = true;
        self.last_time = f64::NEG_INFINITY;
        self.resource.config.volume_sfx = 0.;
        self.offline_step = Some(0.);
        Ok(())
    }
    pub fn movie_frame(&mut self, seconds: f64, step: f32) {
        self.offline_step = Some(step);
        self.render(seconds, self.target_viewport());
    }
    pub fn movie_gameplay_frame(&mut self, plan: VideoPlan, index: u64, step: f32) -> Result<()> {
        if let Some(motion) = &self.movie_hud {
            self.hud_pose = motion.pose(plan, index)?;
        }
        self.movie_frame(plan.time(index), step);
        Ok(())
    }
    pub fn dispose_movie(&mut self) {
        if std::mem::replace(&mut self.movie_disposed, true) {
            return;
        }
        unsafe { get_internal_gl() }.flush();
        set_default_camera();
        self.target.delete();
    }
}
