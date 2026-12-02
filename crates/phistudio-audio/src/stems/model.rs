//! Open-Unmix CPU inference over a bounded block of stereo magnitudes.
use super::{BINS, Checkpoint};
use crate::Control;
use anyhow::{Result, ensure};

const INPUT_BINS: usize = 1487;
const HIDDEN: usize = 512;
const DIRECTION: usize = HIDDEN / 2;
const GATES: usize = DIRECTION * 4;

struct Matrix {
    values: Vec<f32>,
    rows: usize,
    cols: usize,
}

impl Matrix {
    fn read(bytes: &[u8], offset: usize, rows: usize, cols: usize) -> Result<Self> {
        Ok(Self {
            values: Checkpoint::tensor(bytes, offset, rows * cols)?,
            rows,
            cols,
        })
    }

    fn apply(&self, input: &[f32]) -> Vec<f32> {
        let frames = input.len() / self.cols;
        let mut result = vec![0.; frames * self.rows];
        self.multiply(input, &mut result, 0.);
        result
    }

    fn multiply(&self, input: &[f32], output: &mut [f32], beta: f32) {
        let frames = input.len() / self.cols;
        assert_eq!(input.len(), frames * self.cols);
        assert_eq!(output.len(), frames * self.rows);
        // Contiguous input/output rows and a transposed view of the complete
        // weight buffer. Length checks above bound all strides passed to SGEMM.
        unsafe {
            matrixmultiply::sgemm(
                frames,
                self.cols,
                self.rows,
                1.,
                input.as_ptr(),
                self.cols as isize,
                1,
                self.values.as_ptr(),
                1,
                self.cols as isize,
                beta,
                output.as_mut_ptr(),
                self.rows as isize,
                1,
            );
        }
    }
}

struct Dense {
    weights: Matrix,
    scale: Vec<f32>,
    bias: Vec<f32>,
}

impl Dense {
    fn read(bytes: &[u8], offsets: [usize; 5], rows: usize, cols: usize) -> Result<Self> {
        let [weight, scale, bias, mean, variance] = offsets;
        let mut scale = Checkpoint::tensor(bytes, scale, rows)?;
        let mut bias = Checkpoint::tensor(bytes, bias, rows)?;
        let mean = Checkpoint::tensor(bytes, mean, rows)?;
        let variance = Checkpoint::tensor(bytes, variance, rows)?;
        for i in 0..rows {
            scale[i] /= (variance[i] + 1e-5).sqrt();
            bias[i] -= mean[i] * scale[i];
        }
        Ok(Self {
            weights: Matrix::read(bytes, weight, rows, cols)?,
            scale,
            bias,
        })
    }

    fn apply(&self, input: &[f32], activate: impl Fn(f32) -> f32) -> Vec<f32> {
        let mut output = self.weights.apply(input);
        for row in output.chunks_exact_mut(self.weights.rows) {
            for ((value, scale), bias) in row.iter_mut().zip(&self.scale).zip(&self.bias) {
                *value = activate(*value * scale + bias);
            }
        }
        output
    }
}

struct Lstm {
    input: Matrix,
    recurrent: Matrix,
    bias: Vec<f32>,
}

impl Lstm {
    fn read(bytes: &[u8], offsets: [usize; 4]) -> Result<Self> {
        let [input, recurrent, input_bias, recurrent_bias] = offsets;
        let mut bias = Checkpoint::tensor(bytes, input_bias, GATES)?;
        for (sum, extra) in bias
            .iter_mut()
            .zip(Checkpoint::tensor(bytes, recurrent_bias, GATES)?)
        {
            *sum += extra;
        }
        Ok(Self {
            input: Matrix::read(bytes, input, GATES, HIDDEN)?,
            recurrent: Matrix::read(bytes, recurrent, GATES, DIRECTION)?,
            bias,
        })
    }

    fn apply(
        &self,
        input: &[f32],
        output: &mut [f32],
        reverse: bool,
        control: &Control,
    ) -> Result<()> {
        control.check()?;
        let mut gates = self.input.apply(input);
        let frames = input.len() / HIDDEN;
        let mut hidden = [0.; DIRECTION];
        let mut memory = [0.; DIRECTION];
        let destination = if reverse { DIRECTION } else { 0 };
        let logistic = |x: f32| 1. / (1. + (-x).exp());
        for step in 0..frames {
            control.check()?;
            let frame = if reverse { frames - step - 1 } else { step };
            let row = &mut gates[frame * GATES..(frame + 1) * GATES];
            self.recurrent.multiply(&hidden, row, 1.);
            for (value, bias) in row.iter_mut().zip(&self.bias) {
                *value += bias;
            }
            // The checkpoints use PyTorch's input/forget/cell/output gate order.
            for i in 0..DIRECTION {
                let enter = logistic(row[i]);
                let forget = logistic(row[i + DIRECTION]);
                let content = row[i + 2 * DIRECTION].tanh();
                let expose = logistic(row[i + 3 * DIRECTION]);
                memory[i] = forget * memory[i] + enter * content;
                hidden[i] = expose * memory[i].tanh();
            }
            let start = frame * HIDDEN + destination;
            output[start..start + DIRECTION].copy_from_slice(&hidden);
        }
        Ok(())
    }
}

pub(super) struct Model {
    input_mean: Vec<f32>,
    input_scale: Vec<f32>,
    output_scale: Vec<f32>,
    output_mean: Vec<f32>,
    encoder: Dense,
    projection: Dense,
    decoder: Dense,
    layers: Vec<[Lstm; 2]>,
}

impl Model {
    pub fn from_verified(checkpoint: &Checkpoint, bytes: &[u8]) -> Result<Self> {
        let [input_mean, input_scale, output_scale, output_mean] = checkpoint.scale;
        let [encoder, projection, decoder] = checkpoint.dense;
        let layers = checkpoint
            .lstm
            .iter()
            .map(|&[forward, reverse]| {
                Ok([Lstm::read(bytes, forward)?, Lstm::read(bytes, reverse)?])
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            input_mean: Checkpoint::tensor(bytes, input_mean, INPUT_BINS)?,
            input_scale: Checkpoint::tensor(bytes, input_scale, INPUT_BINS)?,
            output_scale: Checkpoint::tensor(bytes, output_scale, BINS)?,
            output_mean: Checkpoint::tensor(bytes, output_mean, BINS)?,
            encoder: Dense::read(bytes, encoder, HIDDEN, 2 * INPUT_BINS)?,
            projection: Dense::read(bytes, projection, HIDDEN, 2 * HIDDEN)?,
            decoder: Dense::read(bytes, decoder, 2 * BINS, HIDDEN)?,
            layers,
        })
    }

    pub fn gains(&self, mixture: &[f32], control: &Control) -> Result<Vec<f32>> {
        let mut input = Vec::with_capacity(mixture.len() / BINS * INPUT_BINS);
        for channel in mixture.as_chunks::<BINS>().0 {
            input.extend(
                channel
                    .iter()
                    .zip(&self.input_mean)
                    .zip(&self.input_scale)
                    .map(|((bin, mean), scale)| (bin + mean) * scale),
            );
        }
        control.check()?;
        let encoded = self.encoder.apply(&input, f32::tanh);
        drop(input);
        let mut recurrent = encoded.clone();
        let mut output = vec![0.; recurrent.len()];
        for [forward, reverse] in &self.layers {
            forward.apply(&recurrent, &mut output, false, control)?;
            reverse.apply(&recurrent, &mut output, true, control)?;
            std::mem::swap(&mut recurrent, &mut output);
        }
        let mut skip = Vec::with_capacity(encoded.len() * 2);
        for (encoded, recurrent) in encoded
            .as_chunks::<HIDDEN>()
            .0
            .iter()
            .zip(recurrent.as_chunks::<HIDDEN>().0)
        {
            skip.extend_from_slice(encoded);
            skip.extend_from_slice(recurrent);
        }
        control.check()?;
        let projected = self.projection.apply(&skip, |x| x.max(0.));
        let mut gains = self.decoder.apply(&projected, |x| x);
        for channel in gains.as_chunks_mut::<BINS>().0 {
            for ((bin, scale), mean) in channel
                .iter_mut()
                .zip(&self.output_scale)
                .zip(&self.output_mean)
            {
                let gain = *bin * scale + mean;
                ensure!(gain.is_finite(), "Invalid Open-Unmix output");
                *bin = gain.max(0.);
            }
        }
        Ok(gains)
    }
}
