use super::{BINS, SAMPLE_RATE};
use crate::{Control, StereoSource};
use anyhow::{Result, ensure};
use rustfft::{Fft, FftPlanner, num_complex::Complex32};
use std::{f64::consts::PI, ops::Range, sync::Arc};

const FFT_SIZE: usize = 4096;
const HOP: usize = 1024;
const TAPS: usize = 24;
const PHASES: usize = 128;

fn reflect(index: isize, length: usize) -> usize {
    if length <= 1 {
        return 0;
    }
    let period = 2 * (length - 1) as isize;
    let index = index.rem_euclid(period) as usize;
    index.min(period as usize - index)
}

pub(super) struct Resampler<'a, S> {
    source: &'a S,
    phases: Vec<[f32; TAPS]>,
}

impl<'a, S: StereoSource> Resampler<'a, S> {
    pub fn new(source: &'a S) -> Self {
        let mut phases = Vec::new();
        if source.sample_rate() != SAMPLE_RATE {
            let cutoff = (f64::from(SAMPLE_RATE) / f64::from(source.sample_rate())).min(1.);
            for phase in 0..PHASES {
                let center = phase as f64 / PHASES as f64;
                let mut coefficients = std::array::from_fn(|tap| {
                    let distance = tap as f64 - (TAPS / 2 - 1) as f64 - center;
                    let angle = PI * distance * cutoff;
                    let sinc = if angle == 0. { 1. } else { angle.sin() / angle };
                    let window = 0.5 + 0.5 * (PI * distance / (TAPS / 2) as f64).cos();
                    (sinc * window * cutoff) as f32
                });
                let sum: f32 = coefficients.iter().sum();
                coefficients.iter_mut().for_each(|c| *c /= sum);
                phases.push(coefficients);
            }
        }
        Self { source, phases }
    }

    pub fn read(&self, frames: Range<usize>, control: &Control) -> Result<Vec<[f32; 2]>> {
        let length = self.source.frame_count();
        let mut output = Vec::with_capacity(frames.len());
        for i in frames {
            if i % 4096 == 0 {
                control.check()?;
            }
            let value = if self.phases.is_empty() {
                self.source.frame(i)
            } else {
                let position = i as u64 * u64::from(self.source.sample_rate());
                let whole = (position / u64::from(SAMPLE_RATE)) as isize;
                let phase =
                    (position % u64::from(SAMPLE_RATE)) as usize * PHASES / SAMPLE_RATE as usize;
                let start = whole - (TAPS / 2 - 1) as isize;
                let mut value = [0.; 2];
                for (j, weight) in self.phases[phase].iter().enumerate() {
                    let frame = self.source.frame(reflect(start + j as isize, length));
                    value[0] += frame[0] * weight;
                    value[1] += frame[1] * weight;
                }
                value
            };
            ensure!(
                value.into_iter().all(f32::is_finite),
                "Non-finite music sample"
            );
            output.push(value);
        }
        Ok(output)
    }
}

pub(super) struct Stft {
    forward: Arc<dyn Fft<f32>>,
    inverse: Arc<dyn Fft<f32>>,
    window: [f32; FFT_SIZE],
    buffer: [Complex32; FFT_SIZE],
    scratch: Vec<Complex32>,
}

impl Stft {
    pub fn new() -> Self {
        let mut planner = FftPlanner::new();
        let forward = planner.plan_fft_forward(FFT_SIZE);
        let inverse = planner.plan_fft_inverse(FFT_SIZE);
        let scratch_len = forward
            .get_inplace_scratch_len()
            .max(inverse.get_inplace_scratch_len());
        Self {
            forward,
            inverse,
            window: std::array::from_fn(|i| {
                (0.5 - 0.5 * (2. * PI * i as f64 / FFT_SIZE as f64).cos()) as f32
            }),
            buffer: [Complex32::default(); FFT_SIZE],
            scratch: vec![Complex32::default(); scratch_len],
        }
    }

    pub fn analyze(&mut self, pcm: &[[f32; 2]], control: &Control) -> Result<Vec<Complex32>> {
        let frames = pcm.len() / HOP + 1;
        let mut spectrum = Vec::with_capacity(frames * 2 * BINS);
        for step in 0..frames {
            control.check()?;
            let start = (step * HOP) as isize - (FFT_SIZE / 2) as isize;
            for channel in 0..2 {
                for (i, bin) in self.buffer.iter_mut().enumerate() {
                    let index = reflect(start + i as isize, pcm.len());
                    *bin = Complex32::new(pcm[index][channel] * self.window[i], 0.);
                }
                self.forward
                    .process_with_scratch(&mut self.buffer, &mut self.scratch);
                spectrum.extend_from_slice(&self.buffer[..BINS]);
            }
        }
        Ok(spectrum)
    }

    pub fn synthesize(
        &mut self,
        len: usize,
        spectrum: &[Complex32],
        gain: &[f32],
        control: &Control,
    ) -> Result<Vec<[f32; 2]>> {
        let mut pcm = vec![[0.; 2]; len];
        let mut energy = vec![0.; len];
        for (step, (spectrum, gain)) in spectrum
            .as_chunks::<{ 2 * BINS }>()
            .0
            .iter()
            .zip(gain.as_chunks::<{ 2 * BINS }>().0)
            .enumerate()
        {
            control.check()?;
            let center = (step * HOP) as isize;
            let start = center - (FFT_SIZE / 2) as isize;
            let low = start.max(0);
            let high = (start + FFT_SIZE as isize).min(len as isize);
            let first = (low - start) as usize;
            for channel in 0..2 {
                let bins = channel * BINS;
                for bin in 0..BINS {
                    self.buffer[bin] = spectrum[bins + bin] * gain[bins + bin];
                }
                for bin in 1..BINS - 1 {
                    self.buffer[FFT_SIZE - bin] = self.buffer[bin].conj();
                }
                self.inverse
                    .process_with_scratch(&mut self.buffer, &mut self.scratch);
                for (offset, sample) in pcm[low as usize..high as usize].iter_mut().enumerate() {
                    let at = first + offset;
                    sample[channel] += self.buffer[at].re * self.window[at] / FFT_SIZE as f32;
                }
            }
            for i in low..high {
                let w = self.window[(i - start) as usize];
                energy[i as usize] += w * w;
            }
        }
        for (sample, weight) in pcm.iter_mut().zip(energy) {
            sample[0] /= weight;
            sample[1] /= weight;
        }
        Ok(pcm)
    }
}
