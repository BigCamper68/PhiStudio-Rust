use anyhow::Result;
use phistudio_core::video::VideoPlan;
use scene_ph_rust::animation::{Clip, ClipMetadata, Timeline};
use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Deserialize)]
struct Source {
    animations: [Animation; 2],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hud_transitions_use_the_scene_clips_on_the_gameplay_clock() {
        let motion = HudMotion::new().unwrap();
        let plan = VideoPlan {
            width: 640,
            height: 360,
            fps: 60,
            frames: 300,
            start: 5.,
            opening_frames: 30,
            results_frames: 30,
        };
        let end = plan.gameplay_frames();
        assert_eq!(motion.pose(plan, 0).unwrap().scale_y, 1.1875);
        assert_eq!(motion.pose(plan, 41).unwrap(), HudPose::default());
        assert_eq!(motion.pose(plan, end - 41).unwrap(), HudPose::default());
        let last = motion.pose(plan, end - 1).unwrap();
        assert!(last.scale_y > 1.1);
        assert_eq!(last.combo_alpha, 0.);
        let gameplay_only = VideoPlan {
            opening_frames: 0,
            results_frames: 0,
            frames: end,
            ..plan
        };
        assert_eq!(motion.pose(gameplay_only, 0).unwrap(), HudPose::default());
        assert_eq!(
            motion.pose(gameplay_only, end - 1).unwrap(),
            HudPose::default()
        );
    }
}

#[derive(Deserialize)]
struct Animation {
    metadata: ClipMetadata,
    clip: Clip,
}

pub(crate) struct HudMotion {
    enter: Timeline<'static>,
    exit: Timeline<'static>,
    source: &'static Source,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HudPose {
    pub scale_y: f32,
    pub combo_alpha: f32,
}

impl Default for HudPose {
    fn default() -> Self {
        Self {
            scale_y: 1.,
            combo_alpha: 1.,
        }
    }
}

impl HudMotion {
    pub fn new() -> Result<Self> {
        static SOURCE: OnceLock<Result<Source, serde_json::Error>> = OnceLock::new();
        let source = SOURCE
            .get_or_init(|| {
                serde_json::from_slice(include_bytes!("../../../../assets/video/scenes/hud.json"))
            })
            .as_ref()
            .map_err(|error| anyhow::anyhow!("Could not load the bundled HUD clips: {error}"))?;
        Ok(Self {
            enter: source.animations[0].clip.decode()?,
            exit: source.animations[1].clip.decode()?,
            source,
        })
    }

    pub fn pose(&self, plan: VideoPlan, index: u64) -> Result<HudPose> {
        let mut pose = HudPose::default();
        let fps = f64::from(plan.fps);
        let elapsed = index as f64 / fps;
        let remaining = (plan.gameplay_frames() - index) as f64 / fps;
        let [enter, exit] = &self.source.animations;
        if plan.opening_frames > 0 && elapsed < enter.metadata.stop_seconds {
            let sample = self.enter.sample(elapsed, false, Some(&enter.metadata))?;
            pose.apply(sample);
        }
        let exit_time = exit.metadata.stop_seconds - remaining;
        if plan.results_frames > 0 && exit_time >= 0. {
            let sample = self.exit.sample(exit_time, false, Some(&exit.metadata))?;
            pose.apply(sample);
        }
        Ok(pose)
    }
}

impl HudPose {
    fn apply(&mut self, sample: scene_ph_rust::animation::Sample<'_>) {
        for channel in sample.channels {
            match (
                channel.object_paths.first().map(String::as_str),
                channel.property,
                channel.values.as_slice(),
            ) {
                (Some("."), Some("localScale"), [_, y, _]) => {
                    // The two clips can overlap on a short gameplay range.
                    self.scale_y = self.scale_y.max(*y as f32);
                }
                (Some("Canvas (1)/ComboText"), Some("m_Color.a"), [alpha]) => {
                    self.combo_alpha = (*alpha as f32).clamp(0., 1.);
                }
                _ => {}
            }
        }
    }
}
