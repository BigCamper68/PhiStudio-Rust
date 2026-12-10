use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Deserialize)]
pub struct Clip {
    #[serde(rename = "m_Name")]
    pub name: String,
    #[serde(rename = "m_MuscleClip")]
    muscle: Muscle,
    #[serde(rename = "m_ClipBindingConstant")]
    binding: BindingTable,
    #[serde(rename = "m_FloatCurves", default)]
    float_curves: Vec<Value>,
    #[serde(rename = "m_PPtrCurves", default)]
    pointer_curves: Vec<Value>,
    #[serde(rename = "m_RotationCurves", default)]
    rotation_curves: Vec<Value>,
    #[serde(rename = "m_CompressedRotationCurves", default)]
    compressed_rotation_curves: Vec<Value>,
    #[serde(rename = "m_PositionCurves", default)]
    position_curves: Vec<Value>,
    #[serde(rename = "m_EulerCurves", default)]
    euler_curves: Vec<Value>,
    #[serde(rename = "m_ScaleCurves", default)]
    scale_curves: Vec<Value>,
    #[serde(rename = "m_Events", default)]
    events: Vec<Value>,
}

#[derive(Debug, Deserialize)]
struct Muscle {
    #[serde(rename = "m_StartTime")]
    start: f64,
    #[serde(rename = "m_StopTime")]
    end: f64,
    #[serde(rename = "m_LoopTime")]
    repeat: bool,
    #[serde(rename = "m_Clip")]
    clip: ClipBody,
}

#[derive(Debug, Deserialize)]
struct ClipBody {
    data: Curves,
}

#[derive(Debug, Deserialize)]
struct Curves {
    #[serde(rename = "m_StreamedClip")]
    stream: Stream,
    #[serde(rename = "m_DenseClip")]
    dense: Dense,
    #[serde(rename = "m_ConstantClip")]
    constants: Constants,
}

#[derive(Debug, Deserialize)]
struct Stream {
    data: Vec<u32>,
    #[serde(rename = "curveCount")]
    count: usize,
    #[serde(rename = "discreteCurveCount", default)]
    discrete: usize,
}

#[derive(Debug, Deserialize)]
struct Dense {
    #[serde(rename = "m_CurveCount")]
    count: usize,
    #[serde(rename = "m_SampleArray")]
    samples: Vec<f64>,
}

#[derive(Debug, Deserialize)]
struct Constants {
    data: Vec<f64>,
}

#[derive(Debug, Deserialize)]
struct BindingTable {
    #[serde(rename = "genericBindings")]
    bindings: Vec<Binding>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Binding {
    pub path: u32,
    pub attribute: u32,
    #[serde(rename = "typeID")]
    pub type_id: u32,
    #[serde(rename = "customType")]
    pub custom_type: u32,
    pub script: Value,
    #[serde(rename = "isPPtrCurve")]
    pub pointer: u8,
    #[serde(rename = "isIntCurve", default)]
    pub integer: u8,
}

#[derive(Debug, Deserialize)]
pub struct Animator {
    pub scene_data: String,
    pub game_object: crate::layout::ObjectId,
    pub clips: Vec<ClipMetadata>,
}

#[derive(Debug, Deserialize)]
pub struct ClipMetadata {
    pub file: String,
    pub id: i64,
    pub name: String,
    pub start_seconds: f64,
    pub stop_seconds: f64,
    pub sample_rate: f64,
    pub bindings: Vec<BindingMetadata>,
}

#[derive(Debug, Deserialize)]
pub struct BindingMetadata {
    pub path: u32,
    pub attribute: u32,
    #[serde(rename = "typeID")]
    pub type_id: u32,
    #[serde(default)]
    pub object_paths: Vec<String>,
    pub property: Option<String>,
}

#[derive(Debug, Clone, Copy)]
struct Key {
    time: f64,
    coefficients: [f64; 4],
}

#[derive(Debug)]
pub struct Timeline<'a> {
    clip: &'a Clip,
    tracks: Vec<Vec<Key>>,
    constants: &'a [f64],
}

#[derive(Debug, Serialize)]
pub struct Sample<'a> {
    pub clip: &'a str,
    pub time: f64,
    pub channels: Vec<Channel<'a>>,
}

#[derive(Debug, Serialize)]
pub struct Channel<'a> {
    pub binding: &'a Binding,
    pub object_paths: &'a [String],
    pub property: Option<&'a str>,
    pub values: Vec<f64>,
}

impl Clip {
    pub fn decode(&self) -> Result<Timeline<'_>> {
        let c = &self.muscle.clip.data;
        if !self.muscle.start.is_finite()
            || !self.muscle.end.is_finite()
            || self.muscle.end < self.muscle.start
        {
            return Err(Error::new("invalid clip interval"));
        }
        let has_other = [
            &self.float_curves,
            &self.pointer_curves,
            &self.rotation_curves,
            &self.compressed_rotation_curves,
            &self.position_curves,
            &self.euler_curves,
            &self.scale_curves,
            &self.events,
        ]
        .iter()
        .any(|a| !a.is_empty());
        if c.dense.count != 0
            || !c.dense.samples.is_empty()
            || c.stream.discrete != 0
            || has_other
            || self
                .binding
                .bindings
                .iter()
                .any(|b| b.pointer != 0 || b.integer != 0)
        {
            return Err(Error::new("clip uses unsupported channels or events"));
        }
        let declared = self
            .binding
            .bindings
            .iter()
            .map(width)
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .sum::<usize>();
        if c.stream.count.checked_add(c.constants.data.len()) != Some(declared) {
            return Err(Error::new("component count does not match bindings"));
        }
        let mut tracks = vec![vec![]; c.stream.count];
        let mut words = c.stream.data.as_slice();
        let mut last_time = f64::NEG_INFINITY;
        while !words.is_empty() {
            let Some((&time, rest)) = words.split_first() else {
                unreachable!()
            };
            let Some((&count, rest)) = rest.split_first() else {
                return Err(Error::new("short frame header"));
            };
            let len = (count as usize)
                .checked_mul(5)
                .ok_or_else(|| Error::new("frame overflow"))?;
            let frame = rest
                .get(..len)
                .ok_or_else(|| Error::new("short frame payload"))?;
            words = &rest[len..];
            let time = f64::from(f32::from_bits(time));
            if time == f64::INFINITY && count == 0 && words.is_empty() {
                break;
            }
            if !time.is_finite() || time < last_time {
                return Err(Error::new("invalid frame time"));
            }
            last_time = time;
            for k in frame.as_chunks::<5>().0 {
                let track = tracks
                    .get_mut(k[0] as usize)
                    .ok_or_else(|| Error::new("invalid channel index"))?;
                let coefficients = std::array::from_fn(|i| f64::from(f32::from_bits(k[i + 1])));
                if coefficients.iter().any(|c| !c.is_finite()) {
                    return Err(Error::new("unsupported non-finite curve coefficient"));
                }
                track.push(Key { time, coefficients });
            }
        }
        if tracks.iter().any(Vec::is_empty) {
            return Err(Error::new("empty streamed channel"));
        }
        Ok(Timeline {
            clip: self,
            tracks,
            constants: &c.constants.data,
        })
    }
}

fn width(b: &Binding) -> Result<usize> {
    if !matches!(b.type_id, 4 | 224) || (b.type_id == 224 && b.custom_type != 0) {
        return Ok(1);
    }
    match b.attribute {
        1 | 3 | 4 => Ok(3),
        2 => Ok(4),
        _ if b.type_id == 224 => Ok(1),
        _ => Err(Error::new(format!(
            "unsupported transform attribute {}",
            b.attribute
        ))),
    }
}

impl<'a> Timeline<'a> {
    pub fn sample(
        &self,
        time: f64,
        wrap: bool,
        metadata: Option<&'a ClipMetadata>,
    ) -> Result<Sample<'a>> {
        if !time.is_finite() {
            return Err(Error::new("sample time must be finite"));
        }
        let Muscle {
            start, end, repeat, ..
        } = &self.clip.muscle;
        let time = if wrap && *repeat && end > start {
            start + (time - start).rem_euclid(end - start)
        } else {
            time.clamp(*start, *end)
        };
        let mut values = self
            .tracks
            .iter()
            .map(|track| {
                let i = track.partition_point(|k| k.time <= time).saturating_sub(1);
                let k = track[i];
                let [a, b, c, d] = k.coefficients;
                let x = (time - k.time).max(0.);
                let value = ((a * x + b) * x + c) * x + d;
                if value.is_finite() {
                    Ok(value)
                } else {
                    Err(Error::new("non-finite sample"))
                }
            })
            .chain(self.constants.iter().copied().map(Ok));
        let bindings = &self.clip.binding.bindings;
        if let Some(m) = metadata
            && (m.name != self.clip.name
                || (m.start_seconds - start).abs() > 1e-5
                || (m.stop_seconds - end).abs() > 1e-5
                || m.bindings.len() != bindings.len()
                || m.bindings.iter().zip(bindings).any(|(m, b)| {
                    (m.path, m.attribute, m.type_id) != (b.path, b.attribute, b.type_id)
                }))
        {
            return Err(Error::new("metadata does not match the clip bindings"));
        }
        let channels = bindings
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let count = width(b)?;
                let chunk = values.by_ref().take(count).collect::<Result<Vec<_>>>()?;
                let m = metadata.and_then(|m| m.bindings.get(i));
                Ok(Channel {
                    binding: b,
                    object_paths: m.map_or(&[], |m| &m.object_paths),
                    property: m.and_then(|m| m.property.as_deref()),
                    values: chunk,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Sample {
            clip: &self.clip.name,
            time,
            channels,
        })
    }
}
