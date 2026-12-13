use anyhow::Result;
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
    fn hud_is_settled_before_gameplay_and_stays_hidden_after_exit() {
        let motion = HudMotion::new().unwrap();
        assert_eq!(motion.enter(0.).unwrap().scale_y, 1.1875);
        assert!(motion.enter(0.3).unwrap().scale_y > 1.);
        assert_eq!(motion.enter(0.7).unwrap(), HudPose::default());
        assert_eq!(motion.exit(0.19).unwrap(), HudPose::default());
        assert!(motion.exit(0.5).unwrap().scale_y > 1.);
        assert!(motion.exit(0.87).unwrap().hidden);
        assert!(motion.exit(3.6).unwrap().hidden);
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
    pub hidden: bool,
}

impl Default for HudPose {
    fn default() -> Self {
        Self {
            scale_y: 1.,
            combo_alpha: 1.,
            hidden: false,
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

    pub fn enter(&self, elapsed: f64) -> Result<HudPose> {
        let mut pose = HudPose::default();
        let metadata = &self.source.animations[0].metadata;
        if elapsed < metadata.stop_seconds {
            pose.apply(self.enter.sample(elapsed, false, Some(metadata))?);
        }
        Ok(pose)
    }

    pub fn exit(&self, elapsed: f64) -> Result<HudPose> {
        let mut pose = HudPose::default();
        let metadata = &self.source.animations[1].metadata;
        let time = elapsed - 0.2;
        if time >= metadata.stop_seconds {
            pose.hidden = true;
        } else if time >= 0. {
            pose.apply(self.exit.sample(time, false, Some(metadata))?);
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
                    self.scale_y = *y as f32;
                }
                (Some("Canvas (1)/ComboText"), Some("m_Color.a"), [alpha]) => {
                    self.combo_alpha = (*alpha as f32).clamp(0., 1.);
                }
                _ => {}
            }
        }
    }
}
