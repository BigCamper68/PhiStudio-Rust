//! Prepared snapshots shared by authoring overlays, export and Preview.
use super::*;
use serde::Deserialize;
#[derive(Clone, Debug)]
struct ColorKey {
    start: f64,
    end: f64,
    from: [u8; 3],
    to: [u8; 3],
    easing: KeyEasing,
    instant: bool,
}
#[derive(Clone, Debug)]
pub struct Field {
    pub native: Option<native::BlockArea>,
    pub next: Option<NextArea>,
    color: [u8; 3],
    colors: Vec<ColorKey>,
}
impl Field {
    pub fn new(raw: &Value, tempo: &TempoMap) -> Result<Self, ChartError> {
        let (native, next) = match format(raw)? {
            Format::Native => {
                validate(raw)?;
                let mut a = native::BlockArea::deserialize(raw)?;
                a.normalize()?;
                (Some(a), None)
            }
            Format::Next => (None, Some(NextArea::new(raw, tempo)?)),
        };
        let mut colors = keys(raw, Track::Color)?
            .iter()
            .map(|value| {
                Ok(ColorKey {
                    start: time(value, "startTime", Format::Next, tempo)?,
                    end: time(value, "endTime", Format::Next, tempo)?,
                    from: rgb(&value["start"]).ok_or_else(|| invalid("Invalid color key"))?,
                    to: rgb(&value["end"]).ok_or_else(|| invalid("Invalid color key"))?,
                    easing: KeyEasing::read(value)?,
                    instant: flag(&value["inst"]),
                })
            })
            .collect::<Result<Vec<_>, ChartError>>()?;
        colors.sort_by(|a, b| a.start.total_cmp(&b.start));
        Ok(Self {
            native,
            next,
            color: color(raw),
            colors,
        })
    }
    pub fn sample(&self, time: f64, aspect: f32) -> Option<Sample> {
        let mut s = if let Some(a) = &self.native {
            let t = time as f32;
            if !a.visible(t) {
                return None;
            }
            Sample {
                pose: a.pose(t, aspect),
                y_scale: 1.,
                phase: if a.active(t) {
                    2
                } else if a.ready(t) {
                    1
                } else {
                    0
                },
                opacity: a.fade(t),
                subtract: a.is_subtract,
                color: self.color,
            }
        } else {
            self.next.as_ref()?.sample(time, aspect)?
        };
        s.color = self.color_at(time);
        Some(s)
    }
    pub fn color_at(&self, time: f64) -> [u8; 3] {
        self.color_values(time)
            .map(|v| v.round().clamp(0., 255.) as u8)
    }
    pub(super) fn color_values(&self, time: f64) -> [f64; 3] {
        let mut color = self.color.map(f64::from);
        let i = self.colors.partition_point(|k| k.start <= time);
        if i > 0 {
            let k = &self.colors[i - 1];
            let p = if k.end <= k.start || k.instant {
                1.
            } else {
                ((time - k.start) / (k.end - k.start)).clamp(0., 1.)
            };
            let f = k.easing.sample(p);
            color = std::array::from_fn(|i| {
                (k.from[i] as f64 + (k.to[i] as f64 - k.from[i] as f64) * f).clamp(0., 255.)
            });
        }
        color
    }
}
