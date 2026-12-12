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
    pub font_id: u8,
    pub best_fit_min_size: Option<f32>,
    pub alignment: u8,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            color: [1.; 4],
            font_size: 32.,
            font_id: 50,
            best_fit_min_size: None,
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
    loading_fill: f32,
    loading_from_right: bool,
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
            stage.settled = Some(stage.evaluate(first.metadata.stop_seconds, 0., 0.)?);
        }
        Ok(stage)
    }

    fn clip_time(&self, index: u64) -> f64 {
        let duration = self.frames as f64 / f64::from(self.fps);
        index as f64 / f64::from(self.fps)
            + (self.source.animations[0].metadata.stop_seconds - duration).max(0.)
    }

    pub fn settled_at(&self, index: u64) -> bool {
        self.settled.is_some()
            && self.clip_time(index) >= self.source.animations[0].metadata.stop_seconds
    }

    pub fn draw_pose<T>(&self, index: u64, draw: impl FnOnce(&Pose) -> T) -> Result<T> {
        let duration = self.frames as f64 / f64::from(self.fps);
        let clip = &self.source.animations[0].metadata;
        let time = self.clip_time(index);
        if self.exit.is_some() {
            let exit_start = clip.stop_seconds - self.source.animations[1].metadata.stop_seconds;
            let exit_time = (time - exit_start - (duration - clip.stop_seconds).max(0.)).max(0.);
            // Hold the opening pose before the exit, with the loading loop still running.
            let pose = self.evaluate(time.min(exit_start) + exit_time, exit_time, time)?;
            return Ok(draw(&pose));
        }
        if time >= clip.stop_seconds {
            return Ok(draw(
                self.settled
                    .as_ref()
                    .context("Missing final results pose")?,
            ));
        }
        let pose = self.evaluate(time, 0., 0.)?;
        Ok(draw(&pose))
    }

    fn evaluate(&self, time: f64, exit_time: f64, loading_time: f64) -> Result<Pose> {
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
        let mut loading_from_right = false;
        if let Some(loading) = &self.loading {
            let metadata = &self.source.animations[2].metadata;
            let sample = loading.sample(loading_time, true, Some(metadata))?;
            for channel in sample.channels {
                let id = match channel.object_paths.first().map(String::as_str) {
                    Some("Canvas/Image") => 84,
                    Some("Canvas/Image/Text") => 63,
                    Some("Canvas/Text") => 174,
                    _ => continue,
                };
                match (channel.property, channel.values.as_slice()) {
                    (Some("m_FillAmount"), [value]) if id == 84 => loading_fill = *value as f32,
                    (Some("m_FillOrigin"), [value]) if id == 84 => {
                        loading_from_right = *value >= 0.5
                    }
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
            loading_from_right,
        })
    }
}

impl Pose {
    /// ShowTips (level7, object 72) stretches along the bottom of the screen.
    /// CanvasScaler 831 mixes width and height in log space with a weight of 0.6.
    /// Keep the rest of the artwork in its existing centered 16:9 frame.
    pub fn tip_slot(&self, height: f32) -> (Rect, f32) {
        let [width, reference_height] = CANVAS.map(|v| v as f32);
        let scale = (2. / width).powf(0.4) * (height / reference_height).powf(0.6);
        let [top_left, top_right, _, bottom_left] = self.node(72).corners;
        let x = -1. + top_left[0] as f32 * scale + self.offset;
        let y = height / 2. - (reference_height - top_left[1] as f32) * scale;
        let w = 2. - (width - (top_right[0] - top_left[0]) as f32) * scale;
        let h = (bottom_left[1] - top_left[1]) as f32 * scale;
        // On wide screens the loading indicator sits inside the right margin.
        let available = self.rect(153).x - x;
        (Rect::new(x, y, w.min(available), h), scale)
    }

    pub fn loading_rect(&self) -> Rect {
        let mut fill = self.rect(84);
        let right = fill.right();
        fill.w *= self.loading_fill.clamp(0., 1.);
        if self.loading_from_right {
            fill.x = right - fill.w;
        }
        fill
    }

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
        let initial = opening.evaluate(0., 0., 0.).unwrap();
        let settled = opening.evaluate(4., 0., 4.).unwrap();
        let exit = opening.evaluate(4.5, 0.5, 4.5).unwrap();
        assert!((settled.rect(157).x - (838.6 - 960.) / 960.).abs() < 0.001);
        assert!(initial.rect(33).x < settled.rect(33).x);
        assert_ne!(exit.rect(157).x, settled.rect(157).x);
        assert_eq!(settled.frame.applied_geometry_channels, 3);

        let results = Stage::new(false, 1.125, 105, 30).unwrap();
        let initial = results.evaluate(0., 0., 0.).unwrap();
        let settled = results.settled.as_ref().unwrap();
        assert_eq!(settled.frame.applied_geometry_channels, 12);
        assert_ne!(initial.rect(60).x, settled.rect(60).x);
        assert!((settled.rect(52).x - (103. - 960.) / 960.).abs() < 0.001);
        assert_eq!(settled.opacity(64), 1.);
    }

    #[test]
    fn opening_tip_uses_the_scene_text_and_follows_the_loading_group() {
        let stage = Stage::new(true, 1.125, 150, 30).unwrap();
        let initial = stage.evaluate(0., 0., 0.).unwrap();
        let settled = stage.evaluate(3., 0., 3.).unwrap();
        let exit = stage.evaluate(4.5, 0.5, 4.5).unwrap();
        let (slot, scale) = settled.tip_slot(1.125);
        let style = settled.style(72);
        assert_eq!(
            (style.font_id, style.font_size, style.alignment),
            (50, 36., 6)
        );
        assert_eq!(style.best_fit_min_size, Some(2.));
        assert!((scale * 960. - 1.).abs() < 0.001);
        assert!(((slot.x + 1.) * 960. - 100.).abs() < 0.01);
        assert!(((0.5625 - slot.bottom()) * 960. - 60.).abs() < 0.01);
        assert!((slot.w * 960. - 1405.).abs() < 0.01);
        assert!((slot.h * 960. - 50.).abs() < 0.01);
        assert!(initial.opacity(201) < settled.opacity(201));
        assert_eq!(settled.opacity(201), 1.);
        let dx = exit.tip_slot(1.125).0.x - slot.x;
        assert!(dx.abs() > 0.01);
        assert!((dx - (exit.rect(153).x - settled.rect(153).x)).abs() < 0.001);
    }

    #[test]
    fn opening_tip_tracks_the_bottom_left_of_the_movie_at_other_aspects() {
        for (width, height) in [(2670., 1200.), (1080., 1920.)] {
            let unit = width / 2.;
            let stage = Stage::new(true, height / unit, 150, 30).unwrap();
            let pose = stage.evaluate(3., 0., 3.).unwrap();
            let (slot, scale) = pose.tip_slot(height / unit);
            assert!(slot.w > 0. && slot.right() <= pose.rect(153).x + 0.001);
            assert!(((slot.x + 1.) / scale - 100.).abs() < 0.01);
            assert!(((height / width - slot.bottom()) / scale - 60.).abs() < 0.01);
            if width > height {
                assert!((scale * unit - 1.215454).abs() < 0.001);
            }
        }
    }

    #[test]
    fn durations_crop_or_hold_scenes_at_native_speed() {
        let opening = Stage::new(true, 1.125, 150, 30).unwrap();
        let short = Stage::new(true, 1.125, 30, 30).unwrap();
        let long = Stage::new(true, 1.125, 210, 30).unwrap();
        let title = |stage: &Stage, index| stage.draw_pose(index, |pose| pose.rect(157)).unwrap();
        let fill = |stage: &Stage, index| stage.draw_pose(index, Pose::loading_rect).unwrap();
        for i in [0, 1, 15, 29] {
            assert_eq!(title(&short, i), title(&opening, i + 120));
            assert_eq!(fill(&short, i), fill(&opening, i + 120));
            assert_eq!(title(&long, i + 180), title(&opening, i + 120));
        }
        assert_eq!(title(&long, 150), title(&opening, 120));
        assert_ne!(fill(&long, 150), fill(&long, 151));

        let results = Stage::new(false, 1.125, 105, 30).unwrap();
        let short = Stage::new(false, 1.125, 30, 30).unwrap();
        let long = Stage::new(false, 1.125, 180, 30).unwrap();
        let score = |stage: &Stage, index| stage.draw_pose(index, |pose| pose.rect(60)).unwrap();
        for i in [0, 1, 15, 29] {
            assert_eq!(score(&short, i), score(&results, i + 75));
            assert_eq!(score(&long, i), score(&results, i));
        }
        assert!(!long.settled_at(104));
        assert!(long.settled_at(105));
        assert!(!short.settled_at(29));
        assert!(!opening.settled_at(149));
        assert_eq!(score(&long, 105), score(&long, 179));
    }

    #[test]
    fn loading_reverses_the_fill_origin_at_full_width() {
        let opening = Stage::new(true, 1.125, 150, 30).unwrap();
        let rising = opening.evaluate(1.4, 0., 0.25).unwrap();
        let falling = opening.evaluate(1.4, 0., 0.75).unwrap();
        assert_eq!(rising.loading_rect().x, rising.rect(84).x);
        assert_eq!(falling.loading_rect().right(), falling.rect(84).right());
        assert!(falling.loading_rect().x > falling.rect(84).x);
        assert!(falling.loading_rect().w > 0.);
        let points: Vec<_> = rising.points(67).collect();
        assert_eq!(points.len(), 4);
        assert!(
            points
                .iter()
                .all(|point| point.x != rising.rect(67).x || point.y != rising.rect(67).y)
        );
    }
}
