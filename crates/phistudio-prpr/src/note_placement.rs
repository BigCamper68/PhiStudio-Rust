//! Editable distance along the native judge line's floor animation.
use crate::Preview;
use prpr::core::AnimFloat;

const STOPPED_SPEED: f64 = 120. / 450.;

#[derive(Clone, Copy)]
pub struct PlacementLine {
    pub id: usize,
    pub center: [f32; 2],
    pub rotation: f32,
    pub mirrored: bool,
    pub half_width: f32,
    pub alpha: f32,
}

pub struct PlacementFlow {
    samples: Vec<(f64, f64)>,
    tail_speed: f64,
}
impl Default for PlacementFlow {
    fn default() -> Self {
        Self {
            samples: vec![(0., 0.)],
            tail_speed: STOPPED_SPEED,
        }
    }
}

impl PlacementFlow {
    fn new(height: &AnimFloat) -> Self {
        let mut cuts = vec![0.];
        let mut animation = Some(height);
        while let Some(anim) = animation {
            cuts.extend(
                anim.keyframes
                    .iter()
                    .map(|key| key.time)
                    .filter(|time| time.is_finite() && *time > 0.),
            );
            animation = anim.next.as_deref();
        }
        cuts.sort_unstable_by(f64::total_cmp);
        cuts.dedup();
        let mut height = height.clone();
        let mut sample = |seconds| {
            height.set_time(seconds);
            f64::from(height.now())
        };
        let mut samples = Vec::with_capacity(cuts.len());
        samples.push((0., 0.));
        let sample_limit = (262_144 / cuts.len()).clamp(4, 64);
        let mut distance = 0.;
        let mut tail_speed = STOPPED_SPEED;
        let mut start = sample(0.);
        for times in cuts.windows(2) {
            let [from, to] = [times[0], times[1]];
            let end = sample(to);
            let middle = sample((from + to) / 2.);
            let first = sample(from + (to - from) / 4.);
            let last = sample(from + (to - from) * 0.75);
            let linear = [first, middle, last]
                .into_iter()
                .zip([0.25, 0.5, 0.75])
                .all(|(value, weight)| (value - (start + (end - start) * weight)).abs() < 0.00015);
            let steps = if linear { 1 } else { sample_limit };
            let mut last_height = start;
            let mut last_time = from;
            for step in 1..=steps {
                let time = if step == steps {
                    to
                } else {
                    from + (to - from) * step as f64 / steps as f64
                };
                let floor = if step == steps { end } else { sample(time) };
                let step_distance = (floor - last_height).abs();
                let elapsed = time - last_time;
                let delta = if step_distance.is_finite() && step_distance > 1e-8 {
                    step_distance
                } else {
                    elapsed * STOPPED_SPEED
                };
                distance += delta;
                tail_speed = (delta / elapsed).max(1e-6);
                samples.push((time, distance));
                last_height = floor;
                last_time = time;
            }
            start = end;
        }
        Self {
            samples,
            tail_speed,
        }
    }

    fn project(&self, value: f64, inverse: bool) -> f64 {
        let coordinates = |(time, distance)| {
            if inverse {
                (distance, time)
            } else {
                (time, distance)
            }
        };
        let i = self
            .samples
            .partition_point(|&point| coordinates(point).0 <= value);
        if i == 0 {
            return value
                * if inverse {
                    STOPPED_SPEED.recip()
                } else {
                    STOPPED_SPEED
                };
        }
        let (a, x) = coordinates(self.samples[i - 1]);
        if let Some(&next) = self.samples.get(i) {
            let (b, y) = coordinates(next);
            x + (value - a) / (b - a) * (y - x)
        } else {
            x + (value - a)
                * if inverse {
                    self.tail_speed.recip()
                } else {
                    self.tail_speed
                }
        }
    }

    pub fn distance(&self, seconds: f64) -> f64 {
        self.project(seconds, false)
    }

    pub fn seconds(&self, distance: f64) -> f64 {
        self.project(distance, true)
    }
}

impl Preview {
    pub fn placement_lines(&self) -> impl Iterator<Item = PlacementLine> + '_ {
        self.chart
            .order
            .iter()
            .copied()
            .filter_map(|id| self.placement_line(id))
    }

    pub fn placement_line(&self, id: usize) -> Option<PlacementLine> {
        let line = self.chart.lines.get(id)?;
        if id >= self.anchors.source_lines || line.attach_ui.is_some() {
            return None;
        }
        let position = line.fetch_pos(&self.resource, &self.chart.lines);
        let mirrored = self.resource.config.flip_x();
        let flip = if mirrored { -1. } else { 1. };
        Some(PlacementLine {
            id,
            center: [
                0.5 + position.x * flip * 0.5,
                0.5 - position.y * self.resource.aspect_ratio * 0.5,
            ],
            rotation: -flip * line.fetch_rot(&self.chart.lines),
            mirrored,
            half_width: self.resource.info.line_length * line.object.scale.0.now().abs() * 0.5,
            alpha: line.object.alpha.now_opt().unwrap_or(1.),
        })
    }

    pub fn placement_flow(&self, line: usize) -> Option<PlacementFlow> {
        (line < self.anchors.source_lines)
            .then(|| PlacementFlow::new(&self.chart.lines[line].height))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prpr::core::Keyframe;

    #[test]
    fn placement_axis_inverts_forward_reverse_and_stopped_floor_intervals() {
        let clock = PlacementFlow::new(&AnimFloat::new(vec![
            Keyframe::new(0., 0., 2),
            Keyframe::new(1., 1., 2),
            Keyframe::new(2., 0., 2),
            Keyframe::new(3., 0., 2),
        ]));
        assert_eq!(clock.distance(0.5), 0.5);
        assert_eq!(clock.distance(1.5), 1.5);
        assert!(clock.distance(2.5) > clock.distance(2.));
        for time in [0., 0.75, 1.25, 2.5, 3.75] {
            assert!((clock.seconds(clock.distance(time)) - time).abs() < 1e-9);
        }
    }
}
