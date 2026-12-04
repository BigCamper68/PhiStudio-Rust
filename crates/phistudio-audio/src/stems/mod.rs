//! Local two- or four-stem separation using official Open-Unmix checkpoints.
mod model;
mod signal;
pub mod spectrum;
#[cfg(test)]
mod tests;
mod weights;

use crate::{Control, StereoSource};
use anyhow::{Context, Result, ensure};
use model::Model;
use signal::{Resampler, Stft};
use std::{fs::File, path::Path};
pub use weights::Checkpoint;

pub const SAMPLE_RATE: u32 = 44_100;
pub const MAX_SECONDS: usize = 10 * 60;
const BINS: usize = 2049;
const BLOCK: usize = SAMPLE_RATE as usize * 4;
const CONTEXT: usize = SAMPLE_RATE as usize;
const FADE: usize = SAMPLE_RATE as usize / 10;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Profile {
    Vocals,
    FourStems,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stem {
    Vocals,
    Accompaniment,
    Drums,
    Bass,
    Other,
}

impl Profile {
    pub fn checkpoints(self) -> &'static [Checkpoint] {
        match self {
            Self::Vocals => &[weights::UMX_VOCALS],
            Self::FourStems => &[
                weights::HQ_VOCALS,
                weights::HQ_DRUMS,
                weights::HQ_BASS,
                weights::HQ_OTHER,
            ],
        }
    }

    pub fn stems(self) -> &'static [Stem] {
        match self {
            Self::Vocals => &[Stem::Vocals, Stem::Accompaniment],
            Self::FourStems => &[Stem::Vocals, Stem::Drums, Stem::Bass, Stem::Other],
        }
    }
}

pub fn output_frames(source: &impl StereoSource) -> Result<usize> {
    crate::validate(source)?;
    let rate = u64::from(source.sample_rate());
    let frames = source.frame_count() as u64;
    ensure!(
        frames <= rate * MAX_SECONDS as u64,
        "Stem separation supports music up to 10 minutes"
    );
    Ok(((frames * u64::from(SAMPLE_RATE) + rate / 2) / rate).max(1) as usize)
}

/// Emit consecutive PCM blocks in the profile's stem order. CPU inference,
/// the signal context and crossfade scratch are bounded independently of length.
pub fn separate(
    source: &impl StereoSource,
    profile: Profile,
    directory: &Path,
    control: &Control,
    mut emit: impl FnMut(&[Vec<[f32; 2]>]) -> Result<()>,
) -> Result<()> {
    let frames = output_frames(source)?;
    let mut models = Vec::new();
    for spec in profile.checkpoints() {
        control.check()?;
        let weights = spec.read(
            File::open(directory.join(spec.file)).context("Separation model not downloaded")?,
        )?;
        models.push(Model::from_verified(spec, &weights)?);
    }
    let resampler = Resampler::new(source);
    let mut stft = Stft::new();
    let mut pending = vec![Vec::<[f32; 2]>::new(); profile.stems().len()];
    for start in (0..frames).step_by(BLOCK) {
        control.check()?;
        let core_end = (start + BLOCK).min(frames);
        let fade_end = (core_end + FADE).min(frames);
        let left = start.saturating_sub(CONTEXT);
        let right = (fade_end + CONTEXT).min(frames);
        let mixture = resampler.read(left..right, control)?;
        let spectrum = stft.analyze(&mixture, control)?;
        let magnitudes = spectrum.iter().map(|bin| bin.norm()).collect::<Vec<_>>();
        let mut gains = Vec::new();
        for (i, model) in models.iter().enumerate() {
            let done = start + (core_end - start) * i / models.len();
            control.progress((done as u64 * 1000 / frames as u64) as u32)?;
            gains.push(model.gains(&magnitudes, control)?);
        }
        if profile == Profile::Vocals {
            for bin in &mut gains[0] {
                *bin = bin.min(1.);
            }
        } else {
            normalize_masks(&mut gains);
        }
        let keep = start - left..fade_end - left;
        let mut output = Vec::new();
        for gain in gains {
            let pcm = stft.synthesize(mixture.len(), &spectrum, &gain, control)?;
            output.push(pcm[keep.clone()].to_vec());
        }
        if profile == Profile::Vocals {
            let residual = mixture[keep]
                .iter()
                .zip(&output[0])
                .map(|(mix, voice)| [mix[0] - voice[0], mix[1] - voice[1]])
                .collect();
            output.push(residual);
        }
        for (channel, previous) in output.iter_mut().zip(&mut pending) {
            let weight = 1. / (previous.len() + 1) as f32;
            for (i, (next, last)) in channel.iter_mut().zip(previous.iter()).enumerate() {
                let mix = (i + 1) as f32 * weight;
                for c in 0..2 {
                    next[c] = last[c] + (next[c] - last[c]) * mix;
                }
            }
            *previous = channel.split_off(core_end - start);
        }
        control.check()?;
        emit(&output)?;
    }
    control.progress(1000)?;
    Ok(())
}

fn normalize_masks(gains: &mut [Vec<f32>]) {
    for bin in 0..gains[0].len() {
        let power = gains
            .iter()
            .map(|gain| f64::from(gain[bin]).powi(2))
            .sum::<f64>();
        if power > 0. {
            for gain in &mut *gains {
                gain[bin] = (f64::from(gain[bin]).powi(2) / power) as f32;
            }
        } else {
            gains.last_mut().unwrap()[bin] = 1.;
        }
    }
}
