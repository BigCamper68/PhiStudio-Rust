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
    /// Draw only the backdrop and HUD. The first chart frame still owns time zero.
    pub fn movie_lead_in(&mut self, plan: VideoPlan, index: u64) -> Result<()> {
        let viewport = self.target_viewport();
        self.resource.update_size(viewport);
        self.resource.camera.zoom.y = -self.resource.aspect_ratio;
        self.resource.time = plan.start;
        if let Some(motion) = &self.movie_hud {
            self.hud_pose = motion.enter(index as f64 / f64::from(plan.fps))?;
        }
        self.draw_scaled_frame(viewport, 0., false, 0.);
        self.hud_pose = Default::default();
        Ok(())
    }

    /// Keep the last chart pose without judging notes beyond the selected range.
    /// Once the field closes, the backdrop holds until the results card.
    pub fn movie_outro(&mut self, plan: VideoPlan, index: u64) -> Result<u64> {
        let elapsed = index as f64 / f64::from(plan.fps);
        if let Some(motion) = &self.movie_hud {
            self.hud_pose = motion.exit(elapsed)?;
        }
        let width = outro_width(elapsed);
        self.draw_scaled_frame(self.target_viewport(), 1. / plan.fps as f32, false, width);
        Ok(if width == 0. {
            plan.outro_frames - index
        } else {
            1
        })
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

fn outro_width(elapsed: f64) -> f32 {
    ((1.9 - elapsed) / 0.7).clamp(0., 1.) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_closes_after_hud_and_stays_closed() {
        assert_eq!(outro_width(0.), 1.);
        assert_eq!(outro_width(1.2), 1.);
        assert_eq!(outro_width(1.55), 0.5);
        assert_eq!(outro_width(1.9), 0.);
        assert_eq!(outro_width(3.69), 0.);
    }
}
