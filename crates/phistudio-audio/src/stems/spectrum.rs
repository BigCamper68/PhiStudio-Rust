use rustfft::{Fft, FftPlanner, num_complex::Complex32};
use std::sync::Arc;

pub const WINDOW: usize = 1024;
pub const BANDS: usize = 24;
pub const MAX_ROWS: usize = 2048;
pub type Row = [u8; BANDS];

/// Compact log-frequency magnitude rows for the stem guide.
pub struct SpectrumSampler {
    fft: Arc<dyn Fft<f32>>,
    scratch: Vec<Complex32>,
    buffer: [Complex32; WINDOW],
    window: [f32; WINDOW],
    bands: [usize; WINDOW / 2],
}

impl Default for SpectrumSampler {
    fn default() -> Self {
        let fft = FftPlanner::new().plan_fft_forward(WINDOW);
        Self {
            scratch: vec![Complex32::default(); fft.get_inplace_scratch_len()],
            fft,
            buffer: [Complex32::default(); WINDOW],
            window: std::array::from_fn(|i| {
                0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / WINDOW as f32).cos()
            }),
            bands: std::array::from_fn(|i| {
                (i.max(1) as f32).log2().mul_add(BANDS as f32 / 9., 0.) as usize
            }),
        }
    }
}

impl SpectrumSampler {
    pub fn row(&mut self, pcm: &[[f32; 2]]) -> Row {
        for (i, bin) in self.buffer.iter_mut().enumerate() {
            let [left, right] = pcm.get(i).copied().unwrap_or_default();
            *bin = Complex32::new(left, right) * self.window[i];
        }
        self.fft
            .process_with_scratch(&mut self.buffer, &mut self.scratch);
        let mut peaks = [0_f32; BANDS];
        for i in 1..WINDOW / 2 {
            // Conjugate pairs recover stereo power even for opposite-phase stems.
            let magnitude = (self.buffer[i].norm_sqr() + self.buffer[WINDOW - i].norm_sqr()).sqrt()
                / (WINDOW as f32 / 4.);
            let band = self.bands[i].min(BANDS - 1);
            peaks[band] = peaks[band].max(magnitude);
        }
        peaks.map(|peak| ((20. * peak.log10() + 66.) / 66. * 255.).clamp(0., 255.) as u8)
    }
}
