//! The NAM ConvNet architecture, which `nam-rs` does not play.
//!
//! A stack of dilated convolutions with two taps, each followed by an affine
//! step (batch normalisation at inference) and an activation, and a linear
//! output layer. The weight layout follows `NAM/convnet.cpp` and
//! `NAM/conv1d.cpp` in NeuralAmpModelerCore (Steven Atkinson, MIT).

use serde::Deserialize;

use crate::Error;

/// Samples computed at once.
const BLOCK: usize = 64;
/// Bounds memory for a file that asks for absurd delays.
const MAX_HISTORY: usize = 1 << 23;

#[derive(Deserialize)]
struct File {
    config: Config,
    weights: Vec<f32>,
    sample_rate: Option<f64>,
    metadata: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct Config {
    channels: usize,
    dilations: Vec<usize>,
    batchnorm: bool,
    activation: serde_json::Value,
    #[serde(default = "one")]
    groups: usize,
    #[serde(default = "one")]
    in_channels: usize,
    #[serde(default = "one")]
    out_channels: usize,
}

fn one() -> usize {
    1
}

#[derive(Clone, Copy)]
enum Activation {
    Tanh,
    Relu,
}

type Row = [f32; BLOCK];

struct Layer {
    /// Older and newer tap for every input of every output, by output.
    weights: Vec<[f32; 2]>,
    bias: Vec<f32>,
    dilation: usize,
    /// One ring of past input per channel.
    history: Vec<f32>,
    /// Length of each ring.
    ring: usize,
    write: usize,
    /// What each input settles to in silence.
    rest: Vec<f32>,
}

pub struct ConvNet {
    layers: Vec<Layer>,
    activation: Activation,
    head: Vec<f32>,
    head_bias: f32,
    /// Input to the current layer, its delayed copy, and its output.
    current: Vec<Row>,
    delayed: Vec<Row>,
    next: Vec<Row>,
    pub sample_rate: Option<f64>,
    pub loudness: Option<f32>,
}

impl ConvNet {
    /// Parses a `.nam` file that declares the ConvNet architecture.
    pub fn parse(json: &[u8]) -> Result<Self, Error> {
        let file: File = serde_json::from_slice(json).map_err(nam_rs::Error::from)?;
        let config = file.config;
        let activation = match config
            .activation
            .as_str()
            .or(config.activation["type"].as_str())
        {
            Some("Tanh") => Activation::Tanh,
            Some("ReLU") => Activation::Relu,
            _ => return Err(Error::Invalid("unsupported ConvNet activation")),
        };
        if config.groups != 1 || config.in_channels != 1 || config.out_channels != 1 {
            return Err(Error::Invalid(
                "grouped and multi-channel ConvNets are not supported",
            ));
        }
        let channels = config.channels;
        let history = config.dilations.iter().try_fold(0_usize, |total, &d| {
            total.checked_add(d.checked_add(BLOCK)?.checked_mul(channels)?)
        });
        if channels == 0
            || config.dilations.is_empty()
            || config.dilations.contains(&0)
            || !history.is_some_and(|h| h <= MAX_HISTORY)
        {
            return Err(Error::Invalid("the ConvNet has an impossible size"));
        }

        let mut weights = Weights(file.weights.into_iter());
        let mut layers = Vec::with_capacity(config.dilations.len());
        let mut rest = vec![0.0];
        for &dilation in &config.dilations {
            let layer = Layer::read(&mut weights, rest, channels, dilation, config.batchnorm)?;
            rest = layer.settled(activation);
            layers.push(layer);
        }
        let head = weights.take(channels)?;
        let head_bias = weights.next()?;
        if weights.0.next().is_some() {
            return Err(Error::Invalid("the ConvNet has too many weights"));
        }

        let rows = vec![[0.0; BLOCK]; channels];
        let mut net = Self {
            layers,
            activation,
            head,
            head_bias,
            current: rows.clone(),
            delayed: rows.clone(),
            next: rows,
            sample_rate: file.sample_rate,
            loudness: file
                .metadata
                .and_then(|m| m["loudness"].as_f64())
                .map(|l| l as f32),
        };
        net.reset();
        Ok(net)
    }

    /// Returns to the state reached after a long silence.
    pub fn reset(&mut self) {
        for layer in &mut self.layers {
            layer.write = 0;
            for (ring, rest) in layer.history.chunks_exact_mut(layer.ring).zip(&layer.rest) {
                ring.fill(*rest);
            }
        }
    }

    pub fn process(&mut self, io: &mut [f32]) {
        for io in io.chunks_mut(BLOCK) {
            self.current[0][..io.len()].copy_from_slice(io);
            for layer in &mut self.layers {
                layer.process(
                    &self.current,
                    &mut self.delayed,
                    &mut self.next,
                    io.len(),
                    self.activation,
                );
                std::mem::swap(&mut self.current, &mut self.next);
            }
            io.fill(self.head_bias);
            for (row, weight) in self.current.iter().zip(&self.head) {
                for (y, x) in io.iter_mut().zip(row) {
                    *y += weight * x;
                }
            }
        }
    }
}

impl Layer {
    fn read(
        source: &mut Weights,
        rest: Vec<f32>,
        outputs: usize,
        dilation: usize,
        batchnorm: bool,
    ) -> Result<Self, Error> {
        let inputs = rest.len();
        let count = inputs
            .checked_mul(outputs)
            .and_then(|n| n.checked_mul(2))
            .ok_or(MISSING_WEIGHTS)?;
        let mut weights = source.take(count)?.as_chunks::<2>().0.to_vec();
        let bias = if batchnorm {
            // y = (x - mean) / sqrt(variance + epsilon) * scale + offset
            let mean = source.take(outputs)?;
            let variance = source.take(outputs)?;
            let scale = source.take(outputs)?;
            let mut bias = source.take(outputs)?;
            let epsilon = source.next()?;
            for (o, row) in weights.chunks_exact_mut(inputs).enumerate() {
                let gain = scale[o] / (variance[o] + epsilon).sqrt();
                row.iter_mut().flatten().for_each(|w| *w *= gain);
                bias[o] -= gain * mean[o];
            }
            bias
        } else {
            source.take(outputs)?
        };
        let ring = dilation + BLOCK;
        Ok(Self {
            weights,
            bias,
            dilation,
            history: vec![0.0; inputs * ring],
            ring,
            write: 0,
            rest,
        })
    }

    /// Output once the input has been at rest for a long time.
    fn settled(&self, activation: Activation) -> Vec<f32> {
        self.weights
            .chunks_exact(self.rest.len())
            .zip(&self.bias)
            .map(|(row, bias)| {
                let sum: f32 = row
                    .iter()
                    .zip(&self.rest)
                    .map(|(w, x)| (w[0] + w[1]) * x)
                    .sum();
                let mut y = [sum + bias];
                activation.apply(&mut y);
                y[0]
            })
            .collect()
    }

    fn process(
        &mut self,
        input: &[Row],
        delayed: &mut [Row],
        output: &mut [Row],
        frames: usize,
        activation: Activation,
    ) {
        let read = (self.write + self.ring - self.dilation) % self.ring;
        let rings = self.history.chunks_exact_mut(self.ring);
        for ((ring, input), delayed) in rings.zip(input).zip(&mut *delayed) {
            let split = frames.min(self.ring - self.write);
            ring[self.write..][..split].copy_from_slice(&input[..split]);
            ring[..frames - split].copy_from_slice(&input[split..frames]);
            let split = frames.min(self.ring - read);
            delayed[..split].copy_from_slice(&ring[read..][..split]);
            delayed[split..frames].copy_from_slice(&ring[..frames - split]);
        }
        self.write = (self.write + frames) % self.ring;

        // Rounded up, because whole vectors are faster than a remainder.
        let len = frames.next_multiple_of(16);
        let inputs = self.rest.len();
        for ((row, bias), output) in self
            .weights
            .chunks_exact(inputs)
            .zip(&self.bias)
            .zip(output)
        {
            let output = &mut output[..len];
            output.fill(*bias);
            for (([w0, w1], x0), x1) in row.iter().zip(&*delayed).zip(input) {
                for ((y, x0), x1) in output.iter_mut().zip(&x0[..len]).zip(&x1[..len]) {
                    *y += w0 * x0 + w1 * x1;
                }
            }
            activation.apply(output);
        }
    }
}

impl Activation {
    fn apply(self, row: &mut [f32]) {
        match self {
            Self::Tanh => row.iter_mut().for_each(|x| *x = tanh(*x)),
            Self::Relu => row.iter_mut().for_each(|x| *x = x.max(0.0)),
        }
    }
}

/// `tanh` within 3e-7, written so that the compiler can vectorise it.
///
/// Uses `(e - 1) / (e + 1)` for `e = exp(2x)`, reducing the exponent to a power
/// of two and a Taylor polynomial.
#[inline]
fn tanh(x: f32) -> f32 {
    const LN_2_HIGH: f32 = 0.693_359_4;
    const LN_2_LOW: f32 = -2.121_944_4e-4;
    /// Adding this rounds a small number to an integer held in the low bits.
    const ROUND: f32 = 12_582_912.0;
    let x = 2.0 * x.clamp(-9.0, 9.0);
    let shifted = x * std::f32::consts::LOG2_E + ROUND;
    let k = shifted - ROUND;
    let r = x - k * LN_2_HIGH - k * LN_2_LOW;
    let p = 1.0 / 720.0;
    let p = p * r + 1.0 / 120.0;
    let p = p * r + 1.0 / 24.0;
    let p = p * r + 1.0 / 6.0;
    let p = p * r + 0.5;
    let p = p * r + 1.0;
    let p = p * r + 1.0;
    let power = f32::from_bits(shifted.to_bits().wrapping_add(127) << 23);
    let e = p * power;
    (e - 1.0) / (e + 1.0)
}

struct Weights(std::vec::IntoIter<f32>);

const MISSING_WEIGHTS: Error = Error::Invalid("the ConvNet has too few weights");

impl Weights {
    fn take(&mut self, count: usize) -> Result<Vec<f32>, Error> {
        if self.0.len() < count {
            return Err(MISSING_WEIGHTS);
        }
        Ok(self.0.by_ref().take(count).collect())
    }

    fn next(&mut self) -> Result<f32, Error> {
        self.0.next().ok_or(MISSING_WEIGHTS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tanh_is_accurate() {
        for i in -200_000..=200_000 {
            let x = i as f32 * 1e-4;
            assert!((tanh(x) - x.tanh()).abs() < 3e-7, "{x}");
        }
    }
}
