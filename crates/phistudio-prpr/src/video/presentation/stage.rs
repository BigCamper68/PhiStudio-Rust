use anyhow::{Context, Result};
use macroquad::prelude::*;
use scene_ph_rust::{
    animation::{Clip, ClipMetadata, Timeline},
    frame::{self, Frame},
    layout::{Node, ObjectId, Record},
};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::OnceLock};

const CANVAS: [f64; 2] = [1920., 1080.];

#[derive(Deserialize)]
struct Source {
    records: Vec<Record>,
    styles: BTreeMap<i64, Style>,
    animations: Vec<Animation>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(default)]
pub(super) struct Style {
    pub color: [f32; 4],
    pub font_size: f32,
    pub alignment: u8,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            color: [1.; 4],
            font_size: 32.,
            alignment: 3,
        }
    }
}

#[derive(Deserialize)]
struct Animation {
    animator: ObjectId,
    metadata: ClipMetadata,
    clip: Clip,
}

pub(super) struct Stage {
    source: &'static Source,
    motion: Timeline<'static>,
    exit: Option<Timeline<'static>>,
    loading: Option<Timeline<'static>>,
    frames: u64,
    fps: u32,
    settled: Option<Pose>,
    pub scale: f32,
}

pub(super) struct Pose {
    frame: Frame,
    properties: BTreeMap<(i64, String), f32>,
    styles: &'static BTreeMap<i64, Style>,
    file: &'static str,
    pub scale: f32,
    offset: f32,
    pub loading_fill: f32,
}

type SourceCache = OnceLock<std::result::Result<Source, String>>;
static OPENING: SourceCache = OnceLock::new();
static RESULTS: SourceCache = OnceLock::new();

impl Stage {
    pub fn new(opening: bool, height: f32, frames: u64, fps: u32) -> Result<Self> {
        let (cache, data) = if opening {
            (
                &OPENING,
                include_bytes!("../../../../../assets/video/scenes/opening.json").as_slice(),
            )
        } else {
            (
                &RESULTS,
                include_bytes!("../../../../../assets/video/scenes/results.json").as_slice(),
            )
        };
        let source = cache
            .get_or_init(|| serde_json::from_slice(data).map_err(|error| error.to_string()))
            .as_ref()
            .map_err(|error| anyhow::anyhow!("Could not load the bundled video scene: {error}"))?;
        let [first, remaining @ ..] = source.animations.as_slice() else {
            anyhow::bail!("Video scene has no animation");
        };
        let (exit, loading) = if opening {
            let [exit, loading] = remaining else {
                anyhow::bail!("Opening animation bindings are incomplete");
            };
            (Some(exit.clip.decode()?), Some(loading.clip.decode()?))
        } else {
            (None, None)
        };
        let mut stage = Self {
            source,
            motion: first.clip.decode()?,
            exit,
            loading,
            frames,
            fps,
            scale: (2. / CANVAS[0] as f32).min(height / CANVAS[1] as f32),
            settled: None,
        };
        if !opening {
            stage.settled = Some(stage.evaluate(first.metadata.stop_seconds, 0.)?);
        }
        Ok(stage)
    }

    pub fn draw_pose<T>(&self, index: u64, draw: impl FnOnce(&Pose) -> T) -> Result<T> {
        let last = self.frames - 1;
        let elapsed = index as f64 / f64::from(self.fps);
        let duration = last as f64 / f64::from(self.fps);
        let clip = &self.source.animations[0].metadata;
        if self.exit.is_some() {
            // The source starts the exit after four seconds and reserves one second for it.
            let position = if last == 0 {
                4.
            } else {
                (index as f64 / self.frames as f64) * 5.
            };
            let pose = self.evaluate(position.min(4.), (position - 4.).max(0.))?;
            return Ok(draw(&pose));
        }
        let end = duration.min(clip.stop_seconds);
        if elapsed >= end {
            return Ok(draw(
                self.settled
                    .as_ref()
                    .context("Missing final results pose")?,
            ));
        }
        let pose = self.evaluate(elapsed / end * clip.stop_seconds, 0.)?;
        Ok(draw(&pose))
    }

    fn evaluate(&self, time: f64, exit_time: f64) -> Result<Pose> {
        let animation = &self.source.animations[0];
        let sample = self.motion.sample(time, false, Some(&animation.metadata))?;
        let frame = frame::evaluate(&self.source.records, CANVAS, &animation.animator, &sample)?;
        let mut properties = BTreeMap::new();
        for channel in &frame.properties {
            if let (Some(object), Some(property), [value]) = (
                &channel.object,
                &channel.property,
                channel.values.as_slice(),
            ) {
                properties.insert((object.id, property.clone()), *value as f32);
            }
        }
        let offset = if exit_time > 0. {
            let exit = self.exit.as_ref().context("Missing opening exit")?;
            let metadata = &self.source.animations[1].metadata;
            exit.sample(exit_time, false, Some(metadata))?.channels[0].values[0] as f32 * self.scale
        } else {
            0.
        };
        let mut loading_fill = 0.;
        if let Some(loading) = &self.loading {
            let metadata = &self.source.animations[2].metadata;
            let position = time % metadata.stop_seconds;
            let sample = loading.sample(position, false, Some(metadata))?;
            for channel in sample.channels {
                let id = match channel.object_paths.first().map(String::as_str) {
                    Some("Canvas/Image") => 84,
                    Some("Canvas/Image/Text") => 63,
                    Some("Canvas/Text") => 174,
                    _ => continue,
                };
                match (channel.property, channel.values.as_slice()) {
                    (Some("m_FillAmount"), [value]) if id == 84 => loading_fill = *value as f32,
                    (Some("m_Color.a"), [value]) => {
                        properties.insert((id, "m_Color.a".into()), *value as f32);
                    }
                    _ => {}
                }
            }
        }
        Ok(Pose {
            frame,
            properties,
            styles: &self.source.styles,
            file: animation.animator.file.as_str(),
            scale: self.scale,
            offset,
            loading_fill,
        })
    }
}

impl Pose {
    fn node(&self, id: i64) -> &Node {
        self.frame
            .layout
            .nodes
            .iter()
            .find(|node| node.object.file == self.file && node.object.id == id)
            .expect("object exists in the imported scene")
    }

    fn world(&self, [x, y]: [f64; 2]) -> Vec2 {
        vec2(
            (x - CANVAS[0] / 2.) as f32 * self.scale + self.offset,
            (y - CANVAS[1] / 2.) as f32 * self.scale,
        )
    }

    pub fn rect(&self, id: i64) -> Rect {
        let points = self.node(id).corners.map(|point| self.world(point));
        let min = points
            .iter()
            .fold(Vec2::splat(f32::INFINITY), |min, p| min.min(*p));
        let max = points
            .iter()
            .fold(Vec2::splat(f32::NEG_INFINITY), |max, p| max.max(*p));
        Rect::new(min.x, min.y, max.x - min.x, max.y - min.y)
    }

    pub fn polygon(&self, id: i64) -> &[[f64; 2]] {
        self.node(id)
            .polygons
            .first()
            .map_or_else(|| self.node(id).corners.as_slice(), Vec::as_slice)
    }

    pub fn points(&self, id: i64) -> impl Iterator<Item = Vec2> + '_ {
        self.polygon(id).iter().map(|point| self.world(*point))
    }

    pub fn style(&self, id: i64) -> Style {
        self.styles.get(&id).copied().unwrap_or_default()
    }

    pub fn opacity(&self, id: i64) -> f32 {
        self.value(id, "m_Alpha").unwrap_or(1.).clamp(0., 1.)
    }

    pub fn fill_alpha(&self, id: i64) -> f32 {
        self.value(id, "m_Color.a")
            .unwrap_or(self.style(id).color[3])
            .clamp(0., 1.)
    }

    fn value(&self, id: i64, name: &str) -> Option<f32> {
        self.properties
            .iter()
            .find_map(|((object, property), value)| {
                (*object == id && property == name).then_some(*value)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_scenes_resolve_the_donor_coordinates_and_clips() {
        let opening = Stage::new(true, 1.125, 150, 30).unwrap();
        let initial = opening.evaluate(0., 0.).unwrap();
        let settled = opening.evaluate(4., 0.).unwrap();
        let exit = opening.evaluate(4., 0.5).unwrap();
        assert!((settled.rect(157).x - (838.6 - 960.) / 960.).abs() < 0.001);
        assert!(initial.rect(33).x < settled.rect(33).x);
        assert_ne!(exit.rect(157).x, settled.rect(157).x);
        assert_eq!(settled.frame.applied_geometry_channels, 3);

        let results = Stage::new(false, 1.125, 105, 30).unwrap();
        let initial = results.evaluate(0., 0.).unwrap();
        let settled = results.settled.as_ref().unwrap();
        assert_eq!(settled.frame.applied_geometry_channels, 12);
        assert_ne!(initial.rect(60).x, settled.rect(60).x);
        assert!((settled.rect(52).x - (103. - 960.) / 960.).abs() < 0.001);
        assert_eq!(settled.opacity(64), 1.);
    }
}
