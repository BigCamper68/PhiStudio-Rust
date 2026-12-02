use super::*;

struct Signal {
    rate: u32,
    frames: usize,
}
impl StereoSource for Signal {
    fn sample_rate(&self) -> u32 {
        self.rate
    }
    fn frame_count(&self) -> usize {
        self.frames
    }
    fn frame(&self, index: usize) -> [f32; 2] {
        let t = index as f32 / self.rate as f32;
        let phase = std::f32::consts::TAU * t;
        let lead = 0.3 * (phase * 196.).sin() + 0.11 * (phase * 588.).sin();
        let click = 0.3 * (-32. * (t * 2.).fract()).exp() * (phase * 115.).sin();
        [lead + click, 0.7 * lead - click]
    }
}

#[test]
fn pinned_weights_reject_truncation_overrun_and_digest_mismatch() {
    let spec = Checkpoint {
        file: "fixture.pth",
        url: "",
        bytes: 3,
        sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        scale: [0; 4],
        dense: [[0; 5]; 3],
        lstm: [[[0; 4]; 2]; 3],
    };
    assert_eq!(spec.read(&b"abc"[..]).unwrap(), b"abc");
    assert!(spec.read(&b"ab"[..]).is_err());
    assert!(spec.read(&b"abcd"[..]).is_err());
    assert!(spec.read(&b"abd"[..]).is_err());
}

#[test]
fn centered_stft_and_resampling_preserve_length_and_both_channels() {
    let source = Signal {
        rate: 48000,
        frames: 18003,
    };
    let control = Control::default();
    let frames = output_frames(&source).unwrap();
    assert_eq!(frames, 16540);
    let mut fft = Stft::new();
    let pcm = Resampler::new(&source).read(0..frames, &control).unwrap();
    let spectrum = fft.analyze(&pcm, &control).unwrap();
    let gain = vec![1.; spectrum.len()];
    let reconstructed = fft
        .synthesize(pcm.len(), &spectrum, &gain, &control)
        .unwrap();
    for (a, b) in pcm.iter().zip(reconstructed) {
        assert!((a[0] - b[0]).abs() < 1e-6);
        assert!((a[1] - b[1]).abs() < 1e-6);
    }
    control.cancel();
    assert!(Resampler::new(&source).read(0..frames, &control).is_err());
}

#[test]
#[ignore = "requires the official pinned Open-Unmix checkpoint files"]
fn both_released_models_run_and_reconstruct_the_source() {
    let folder = std::env::var_os("PHISTUDIO_STEM_MODEL_DIR").unwrap();
    let source = Signal {
        rate: SAMPLE_RATE,
        frames: BLOCK + FADE / 2,
    };
    for profile in [Profile::Vocals, Profile::FourStems] {
        let start = std::time::Instant::now();
        let mut frames = 0;
        let mut energy = vec![0.; profile.stems().len()];
        let control = Control::default();
        separate(&source, profile, Path::new(&folder), &control, |block| {
            assert_eq!(block.len(), profile.stems().len());
            for i in 0..block[0].len() {
                let expected = source.frame(frames + i);
                for (c, sample) in expected.into_iter().enumerate() {
                    let mut sum = 0.;
                    for (stem, energy) in block.iter().zip(&mut energy) {
                        assert!(stem[i][c].is_finite());
                        *energy += f64::from(stem[i][c]).powi(2);
                        sum += stem[i][c];
                    }
                    assert!((sum - sample).abs() < 2e-6);
                }
            }
            frames += block[0].len();
            Ok(())
        })
        .unwrap();
        assert_eq!(frames, source.frames);
        assert!(energy.iter().filter(|&&e| e > 0.01).count() >= 2);
        assert_eq!(
            control.progress.load(std::sync::atomic::Ordering::Relaxed),
            1000
        );
        println!(
            "{profile:?}: {frames} frames in {:?}; stem energies {energy:?}",
            start.elapsed()
        );
    }
}
