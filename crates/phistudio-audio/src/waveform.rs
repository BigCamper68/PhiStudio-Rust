use crate::{Control, Error, StereoSource};

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) struct Bin {
    pub min: f32,
    pub max: f32,
    pub energy: f32,
    pub count: u32,
}
impl Bin {
    fn add(self, other: Self) -> Self {
        if self.count == 0 {
            return other;
        }
        if other.count == 0 {
            return self;
        }
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
            energy: self.energy + other.energy,
            count: self.count + other.count,
        }
    }
}
#[derive(Clone, Copy, Default, Debug)]
pub struct WaveRange {
    pub min: f32,
    pub max: f32,
    pub rms: f32,
}
pub struct Waveform {
    pub(crate) sample_rate: u32,
    pub(crate) frames: usize,
    pub(crate) block: usize,
    pub(crate) levels: Vec<Vec<Bin>>,
}
impl Waveform {
    pub fn duration(&self) -> f64 {
        self.frames as f64 / f64::from(self.sample_rate)
    }
    pub fn resolution(&self) -> f64 {
        self.block as f64 / f64::from(self.sample_rate)
    }
    pub fn memory_bytes(&self) -> usize {
        self.levels
            .iter()
            .map(|v| v.len() * std::mem::size_of::<Bin>())
            .sum()
    }
    pub(crate) fn from_bins(sample_rate: u32, frames: usize, block: usize, bins: Vec<Bin>) -> Self {
        let mut levels = vec![bins];
        while levels.last().unwrap().len() > 1 {
            let next = levels
                .last()
                .unwrap()
                .chunks(2)
                .map(|v| v[0].add(v.get(1).copied().unwrap_or_default()))
                .collect();
            levels.push(next);
        }
        Self {
            sample_rate,
            frames,
            block,
            levels,
        }
    }
    /// Range maxima preserve short transients while zooming out. Cost O(log N),
    /// independent of the number of audio samples covered by a pixel.
    pub fn range(&self, start: f64, end: f64) -> WaveRange {
        if !start.is_finite()
            || !end.is_finite()
            || end <= start
            || end <= 0.
            || start >= self.duration()
        {
            return WaveRange::default();
        }
        let scale = f64::from(self.sample_rate) / self.block as f64;
        let mut first = (start.max(0.) * scale).floor() as usize;
        let last = ((end.min(self.duration()) * scale).ceil() as usize).min(self.levels[0].len());
        let mut result = Bin::default();
        while first < last {
            let fit = (usize::BITS - 1 - (last - first).leading_zeros()) as usize;
            let aligned = if first == 0 {
                fit
            } else {
                first.trailing_zeros() as usize
            };
            let level = fit.min(aligned).min(self.levels.len() - 1);
            result = result.add(self.levels[level][first >> level]);
            first += 1 << level;
        }
        WaveRange {
            min: result.min,
            max: result.max,
            rms: if result.count == 0 {
                0.
            } else {
                (result.energy / result.count as f32).max(0.).sqrt()
            },
        }
    }
}
pub(crate) fn build(
    source: &impl StereoSource,
    control: &Control,
) -> Result<(Waveform, Vec<f32>, [f32; 2]), Error> {
    let sr = source.sample_rate() as usize;
    let frames = source.frame_count();
    let block = sr.div_ceil(500).next_power_of_two();
    let mut bins = Vec::with_capacity(frames.div_ceil(block));
    let energy_frames = (frames as u64 * 1000).div_ceil(sr as u64);
    let mut energy = Vec::with_capacity(energy_frames as usize);
    let empty = Bin {
        min: f32::INFINITY,
        max: f32::NEG_INFINITY,
        ..Bin::default()
    };
    let mut bin = empty;
    let mut dc = [0_f64; 2];
    let mut first = 0;
    // Samples in millisecond m have floor(index * 1000 / sr) == m.
    // Round each boundary independently to avoid drift at rates like 44.1 kHz.
    for ms in 1..=energy_frames {
        let end = ((ms * sr as u64).div_ceil(1000) as usize).min(frames);
        let mut sum = 0_f32;
        for index in first..end {
            if index % 8192 == 0 {
                control.progress(100 + (index as u64 * 100 / frames as u64) as u32)?;
            }
            let [l, r] = source.frame(index);
            if !l.is_finite() || !r.is_finite() || l.abs() > 16. || r.abs() > 16. {
                return Err(Error::InvalidAudio);
            }
            dc[0] += f64::from(l);
            dc[1] += f64::from(r);
            let e = (l * l + r * r) * 0.5;
            bin.min = bin.min.min(l.min(r));
            bin.max = bin.max.max(l.max(r));
            bin.energy += e;
            bin.count += 1;
            sum += e;
            if bin.count as usize == block {
                bins.push(bin);
                bin = empty;
            }
        }
        energy.push((sum / (end - first).max(1) as f32).sqrt());
        first = end;
    }
    if bin.count != 0 {
        bins.push(bin);
    }
    Ok((
        Waveform::from_bins(sr as u32, frames, block, bins),
        energy,
        [
            (dc[0] / frames as f64) as f32,
            (dc[1] / frames as f64) as f32,
        ],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Source(u32, usize);
    impl StereoSource for Source {
        fn sample_rate(&self) -> u32 {
            self.0
        }
        fn frame_count(&self) -> usize {
            self.1
        }
        fn frame(&self, index: usize) -> [f32; 2] {
            [(index % 53) as f32 / 53., -(index as f32 % 31.) / 31.]
        }
    }

    #[test]
    fn streaming_milliseconds_match_per_sample_buckets_including_partial_tails() {
        for rate in [8000, 11025, 22050, 44100, 48000, 96000, 192000] {
            for frames in [1, 8, 44, 45, 46, 511, 512, 513, rate as usize + 11] {
                let source = Source(rate, frames);
                let mut expected = vec![0_f32; (frames * 1000).div_ceil(rate as usize)];
                let mut counts = vec![0_u32; expected.len()];
                for i in 0..frames {
                    let [l, r] = source.frame(i);
                    let bucket = i * 1000 / rate as usize;
                    expected[bucket] += (l * l + r * r) * 0.5;
                    counts[bucket] += 1;
                }
                for (e, n) in expected.iter_mut().zip(counts) {
                    *e = (*e / n.max(1) as f32).sqrt();
                }
                let (wave, actual, _) = build(&source, &Control::default()).unwrap();
                assert_eq!(actual, expected, "rate {rate}, frames {frames}");
                assert_eq!(wave.levels.last().unwrap()[0].count as usize, frames);
            }
        }
    }
}
