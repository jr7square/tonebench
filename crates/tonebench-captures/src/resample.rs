//! Band-limited sample-rate conversion.
//!
//! Windowed-sinc interpolation after Julius O. Smith, "Digital Audio Resampling
//! Home Page" (CCRMA), with a Kaiser window. All timing is in integer ticks, of
//! which one input or output sample spans a whole number, so nothing drifts and
//! results do not depend on buffer sizes.

use std::f64::consts::PI;

use crate::dot;

/// Tabulated interpolation filter for one input rate.
struct Kernel {
    /// Ticks per input sample, and so the number of distinct filter phases.
    spacing: usize,
    /// Input samples each output depends on.
    taps: usize,
    /// `taps` weights per phase, oldest input first.
    table: Vec<f32>,
}

impl Kernel {
    /// `slow` is the longer of the two sample periods in ticks. The filter
    /// reaches `zeros` of those periods to each side.
    fn new(spacing: usize, slow: usize, zeros: usize, beta: f64) -> Self {
        let half = (zeros * slow) as f64;
        let taps = (2 * zeros * slow).div_ceil(spacing);
        let mut table = Vec::with_capacity(spacing * taps);
        for phase in 0..spacing {
            let start = table.len();
            table.extend((0..taps).rev().map(|i| {
                let ticks = (phase + i * spacing) as f64 - half;
                let window = (1.0 - (ticks / half).powi(2)).max(0.0).sqrt();
                (sinc(ticks / slow as f64) * bessel_i0(beta * window)) as f32
            }));
            // Exact unity at DC for every phase, or a constant would ripple.
            let sum: f32 = table[start..].iter().sum();
            table[start..].iter_mut().for_each(|w| *w /= sum);
        }
        Self {
            spacing,
            taps,
            table,
        }
    }

    /// Interpolates at `position` ticks after `history[newest]`. The position
    /// includes the filter's half width, so it is never positive when streaming.
    fn at(&self, history: &[f32], newest: usize, position: i64) -> f32 {
        let spacing = self.spacing as i64;
        let phase = position.rem_euclid(spacing) as usize;
        let end = (newest as i64 + position.div_euclid(spacing) + 1) as usize;
        let weights = &self.table[phase * self.taps..][..self.taps];
        dot(&history[end - self.taps..end], weights)
    }
}

fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

/// Modified Bessel function of the first kind, order zero, by its power series.
fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    while term > sum * 1e-12 {
        term *= (x / (2.0 * k)).powi(2);
        sum += term;
        k += 1.0;
    }
    sum
}

/// Ticks per sample of each rate.
fn periods(a: u32, b: u32) -> (usize, usize) {
    let (mut gcd, mut rest) = (a, b);
    while rest != 0 {
        (gcd, rest) = (rest, gcd % rest);
    }
    ((b / gcd) as usize, (a / gcd) as usize)
}

/// Converts a whole signal, keeping sample zero in place.
pub fn convert(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    // 100 dB stop band; flat to 45% of the lower rate.
    const ZEROS: usize = 32;
    let (spacing, step) = periods(from, to);
    let slow = spacing.max(step);
    let kernel = Kernel::new(spacing, slow, ZEROS, 10.06);
    let half = ZEROS * slow;

    let mut padded = vec![0.0; kernel.taps];
    padded.extend_from_slice(input);
    padded.resize(padded.len() + kernel.taps + 1, 0.0);
    (0..(input.len() * spacing).div_ceil(step))
        .map(|n| kernel.at(&padded, kernel.taps, (n * step + half) as i64))
        .collect()
}

/// Largest slice [`RateAdapter::process`] accepts.
pub const MAX_SLICE: usize = 256;

/// Runs a mono process at its own sample rate inside a stream at another.
pub struct RateAdapter {
    down: Kernel,
    up: Kernel,
    /// Recent samples at the outer rate, then room for one slice.
    outer: Vec<f32>,
    /// The same at the inner rate.
    inner: Vec<f32>,
    /// Ticks after the current outer sample at which the next inner sample can
    /// be computed.
    next_inner: i64,
    /// Where to read the next output, relative to the newest inner sample.
    next_outer: i64,
    start: (i64, i64),
}

impl RateAdapter {
    /// Returns `None` if the rates are equal and nothing has to be converted.
    pub fn new(outer_rate: u32, inner_rate: u32) -> Option<Self> {
        if outer_rate == inner_rate {
            return None;
        }
        // 80 dB stop band. The transition is centred on half the lower rate and
        // starts at 41% of it (18 kHz at 44.1 kHz), so aliases stay above that.
        const ZEROS: usize = 14;
        const BETA: f64 = 7.86;
        let (outer_step, inner_step) = periods(outer_rate, inner_rate);
        let slow = outer_step.max(inner_step);
        let half = ZEROS * slow;
        let latency = (2 * half).div_ceil(outer_step);
        let down = Kernel::new(outer_step, slow, ZEROS, BETA);
        let up = Kernel::new(inner_step, slow, ZEROS, BETA);

        let start = (
            half as i64,
            half as i64 - (latency * outer_step) as i64 + inner_step as i64,
        );
        let most_inner = (MAX_SLICE * outer_step).div_ceil(inner_step) + 1;
        // The output lags the newest inner sample by up to one slice, the
        // filter and the rounding of the latency.
        let outer = vec![0.0; down.taps + 2 + MAX_SLICE];
        let lag = (half + 2 * outer_step).div_ceil(inner_step) + 2;
        let inner = vec![0.0; up.taps + lag + most_inner];
        Some(Self {
            down,
            up,
            outer,
            inner,
            next_inner: start.0,
            next_outer: start.1,
            start,
        })
    }

    /// Added delay in samples at the outer rate.
    #[cfg(test)]
    pub fn latency(&self) -> usize {
        let (inner, outer) = self.start;
        ((inner - outer) as usize + self.up.spacing) / self.down.spacing
    }

    pub fn reset(&mut self) {
        self.outer.fill(0.0);
        self.inner.fill(0.0);
        (self.next_inner, self.next_outer) = self.start;
    }

    /// Processes at most [`MAX_SLICE`] samples, calling `run` once with however
    /// many inner samples became available.
    pub fn process(&mut self, io: &mut [f32], run: impl FnOnce(&mut [f32])) {
        let (outer_step, inner_step) = (self.down.spacing as i64, self.up.spacing as i64);

        let keep = self.outer.len() - MAX_SLICE;
        if io.is_empty() {
            return;
        }
        self.outer[keep..][..io.len()].copy_from_slice(io);
        // Inner samples that become computable by the end of this slice.
        let end = self.next_inner - (io.len() as i64 - 1) * outer_step;
        let count = if end <= 0 { -end / inner_step + 1 } else { 0 } as usize;
        self.inner.copy_within(count.., 0);
        let fresh = self.inner.len() - count;
        let mut written = fresh;
        for i in 0..io.len() {
            while self.next_inner <= 0 {
                self.inner[written] = self.down.at(&self.outer, keep + i, self.next_inner);
                written += 1;
                self.next_inner += inner_step;
            }
            self.next_inner -= outer_step;
        }
        self.outer.copy_within(io.len()..keep + io.len(), 0);

        run(&mut self.inner[fresh..]);
        let newest = self.inner.len() - 1;
        self.next_outer -= count as i64 * inner_step;
        for sample in io {
            *sample = self.up.at(&self.inner, newest, self.next_outer);
            self.next_outer += outer_step;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;

    const RATES: [u32; 6] = [44_100, 48_000, 88_200, 96_000, 176_400, 192_000];

    fn sine(hz: f64, rate: u32, len: usize) -> Vec<f32> {
        (0..len)
            .map(|n| (TAU * hz * n as f64 / f64::from(rate)).sin() as f32)
            .collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32).sqrt()
    }

    fn through(outer: u32, inner: u32, input: &[f32], block: usize) -> (Vec<f32>, usize) {
        let mut adapter = RateAdapter::new(outer, inner).unwrap();
        let mut out = input.to_vec();
        for chunk in out.chunks_mut(block) {
            adapter.process(chunk, |_| {});
        }
        (out, adapter.latency())
    }

    #[test]
    fn round_trip_is_a_pure_short_delay() {
        for outer in RATES {
            for inner in [44_100, 48_000, 96_000, 47_999] {
                if outer == inner {
                    continue;
                }
                let input = sine(5_000.0, outer, 8192);
                let (out, latency) = through(outer, inner, &input, 64);
                let error: Vec<f32> = (4096..8192).map(|n| out[n] - input[n - latency]).collect();
                assert!(rms(&error) < 3e-4, "{outer}/{inner}: {}", rms(&error));
                assert!((latency as f32 / outer as f32) < 0.000_7);
            }
        }
    }

    #[test]
    fn aliases_stay_out_of_the_audible_band() {
        // 30 kHz cannot exist at 48 kHz, where it would fold to 18 kHz.
        let (out, _) = through(96_000, 48_000, &sine(30_000.0, 96_000, 8192), 64);
        assert!(rms(&out[1024..]) < 1e-4);

        // A 15 kHz inner tone has its first image at 33 kHz.
        let mut adapter = RateAdapter::new(96_000, 48_000).unwrap();
        let tone = sine(15_000.0, 48_000, 8192);
        let mut n = 0;
        let mut out = vec![0.0; 16_384];
        for chunk in out.chunks_mut(256) {
            adapter.process(chunk, |inner| {
                inner.copy_from_slice(&tone[n..n + inner.len()]);
                n += inner.len();
            });
        }
        let image = 2.0 / 8192.0
            * out[8192..]
                .iter()
                .enumerate()
                .map(|(n, x)| f64::from(*x) * (TAU * 33_000.0 * n as f64 / 96_000.0).cos())
                .sum::<f64>()
                .abs();
        assert!(rms(&out[8192..]) > 0.7 && image < 2e-4, "{image}");
    }

    #[test]
    fn output_does_not_depend_on_block_size() {
        for (outer, inner) in [(44_100, 48_000), (192_000, 48_000), (48_000, 96_000)] {
            let input = sine(997.0, outer, 4096);
            let expected = through(outer, inner, &input, MAX_SLICE).0;
            for block in [1, 7, 64, 255] {
                assert_eq!(through(outer, inner, &input, block).0, expected);
            }
        }
    }

    #[test]
    fn converting_a_signal_keeps_time_and_level() {
        for (from, to) in [(44_100, 48_000), (96_000, 48_000), (48_000, 192_000)] {
            let out = convert(&sine(3_000.0, from, from as usize / 8), from, to);
            let expected = sine(3_000.0, to, to as usize / 8);
            let middle = out.len() / 4..out.len() * 3 / 4;
            assert_eq!(out.len(), expected.len());
            let error: Vec<f32> = middle.map(|n| out[n] - expected[n]).collect();
            assert!(rms(&error) < 1e-4, "{from}/{to}: {}", rms(&error));
        }
    }
}
