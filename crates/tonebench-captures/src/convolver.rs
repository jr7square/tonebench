//! Zero-latency convolution with evenly spread work.
//!
//! Non-uniform partitioning after William G. Gardner, "Efficient Convolution
//! without Input-Output Delay" (JAES 43, 1995). The first taps are convolved
//! directly. Each later tier convolves blocks of `B` samples by FFT and covers
//! taps from `2B` on, so a result is not due until `B` samples after its input
//! is complete. That slack is used to spread the work over the whole block.

use std::sync::Arc;

use realfft::{ComplexToReal, RealFftPlanner, RealToComplex, num_complex::Complex32};

use crate::dot;

/// Block sizes of the tiers. A tier ends where the next one starts.
const TIERS: [usize; 2] = [64, 1024];
const HEAD: usize = 2 * TIERS[0];
/// Processing is split on a grid of this many samples.
const SLICE: usize = TIERS[0];

pub struct Convolver {
    /// First taps, last one first.
    head: Vec<f32>,
    /// The `HEAD - 1` latest samples, then room for one slice.
    recent: Vec<f32>,
    tiers: Vec<Tier>,
    /// Position on the slice grid.
    clock: usize,
    memory: usize,
}

impl Convolver {
    pub fn new(ir: &[f32]) -> Self {
        let mut head = vec![0.0; HEAD];
        for (h, x) in head.iter_mut().rev().zip(ir) {
            *h = *x;
        }
        let tiers = TIERS
            .iter()
            .enumerate()
            .filter_map(|(i, &block)| {
                let end = TIERS.get(i + 1).map_or(ir.len(), |next| 2 * next);
                let taps = ir.get(2 * block..end.min(ir.len()))?;
                (!taps.is_empty()).then(|| Tier::new(taps, block))
            })
            .collect();
        Self {
            head,
            recent: vec![0.0; HEAD - 1 + SLICE],
            tiers,
            clock: 0,
            memory: ir.len() + 4 * TIERS[TIERS.len() - 1],
        }
    }

    /// Input older than this many samples cannot affect the state.
    pub fn memory(&self) -> usize {
        self.memory
    }

    pub fn reset(&mut self) {
        self.recent.fill(0.0);
        self.clock = 0;
        self.tiers.iter_mut().for_each(Tier::reset);
    }

    /// Copies the audio state of a convolver made from the same response.
    pub fn copy_state(&mut self, other: &Self) {
        self.recent.copy_from_slice(&other.recent);
        self.clock = other.clock;
        for (tier, other) in self.tiers.iter_mut().zip(&other.tiers) {
            tier.copy_state(other);
        }
    }

    pub fn process(&mut self, mut io: &mut [f32]) {
        while !io.is_empty() {
            let frames = io.len().min(SLICE - self.clock);
            let (slice, rest) = io.split_at_mut(frames);
            io = rest;
            self.clock = (self.clock + frames) % SLICE;

            self.recent[HEAD - 1..][..frames].copy_from_slice(slice);
            for (y, window) in slice.iter_mut().zip(self.recent.windows(HEAD)) {
                *y = dot(window, &self.head);
            }
            for tier in &mut self.tiers {
                tier.process(&self.recent[HEAD - 1..][..frames], slice);
            }
            self.recent.copy_within(frames..frames + HEAD - 1, 0);
        }
    }
}

/// Real and imaginary parts apart, which vectorises better than pairs.
#[derive(Clone)]
struct Spectra {
    re: Vec<f32>,
    im: Vec<f32>,
}

impl Spectra {
    fn new(len: usize) -> Self {
        Self {
            re: vec![0.0; len],
            im: vec![0.0; len],
        }
    }

    fn store(&mut self, start: usize, spectrum: &[Complex32]) {
        let re = &mut self.re[start..][..spectrum.len()];
        let im = &mut self.im[start..][..spectrum.len()];
        for ((re, im), x) in re.iter_mut().zip(im).zip(spectrum) {
            *re = x.re;
            *im = x.im;
        }
    }

    fn fill(&mut self, value: f32) {
        self.re.fill(value);
        self.im.fill(value);
    }

    fn copy(&mut self, other: &Self) {
        self.re.copy_from_slice(&other.re);
        self.im.copy_from_slice(&other.im);
    }
}

/// Uniformly partitioned overlap-save convolution, delayed by two blocks.
struct Tier {
    block: usize,
    bins: usize,
    partitions: usize,
    response: Spectra,
    forward: Arc<dyn RealToComplex<f32>>,
    inverse: Arc<dyn ComplexToReal<f32>>,
    /// Working space only; holds nothing between calls.
    time: Vec<f32>,
    spectrum: Vec<Complex32>,
    scratch: Vec<Complex32>,

    /// Two complete blocks of input, then the one being filled.
    input: Vec<f32>,
    /// Spectra of past input, as a ring ending at `newest`.
    history: Spectra,
    newest: usize,
    sum: Spectra,
    output: Vec<f32>,
    filled: usize,
    /// Partitions of the current sum already added.
    done: usize,
}

/// Cost of one FFT in units of one partition's multiplications.
const FFT_COST: usize = 8;

impl Tier {
    fn new(taps: &[f32], block: usize) -> Self {
        let mut planner = RealFftPlanner::new();
        let forward = planner.plan_fft_forward(2 * block);
        let inverse = planner.plan_fft_inverse(2 * block);
        let mut time = forward.make_input_vec();
        let mut spectrum = forward.make_output_vec();
        let scratch_len = forward.get_scratch_len().max(inverse.get_scratch_len());
        let mut scratch = vec![Complex32::default(); scratch_len];
        let bins = block + 1;
        let partitions = taps.len().div_ceil(block);
        let mut response = Spectra::new(partitions * bins);
        for (i, taps) in taps.chunks(block).enumerate() {
            time.fill(0.0);
            // The FFT pair scales by its length.
            for (t, x) in time.iter_mut().zip(taps) {
                *t = x / (2 * block) as f32;
            }
            let done = forward.process_with_scratch(&mut time, &mut spectrum, &mut scratch);
            debug_assert!(done.is_ok());
            response.store(i * bins, &spectrum);
        }
        Self {
            block,
            bins,
            partitions,
            forward,
            inverse,
            time,
            spectrum,
            scratch,
            input: vec![0.0; 3 * block],
            history: Spectra::new(partitions * bins),
            response,
            newest: 0,
            sum: Spectra::new(bins),
            output: vec![0.0; block],
            filled: 0,
            done: 0,
        }
    }

    fn reset(&mut self) {
        self.input.fill(0.0);
        self.history.fill(0.0);
        self.newest = 0;
        self.sum.fill(0.0);
        self.output.fill(0.0);
        self.filled = 0;
        self.done = 0;
    }

    fn copy_state(&mut self, other: &Self) {
        self.input.copy_from_slice(&other.input);
        self.history.copy(&other.history);
        self.newest = other.newest;
        self.sum.copy(&other.sum);
        self.output.copy_from_slice(&other.output);
        self.filled = other.filled;
        self.done = other.done;
    }

    /// Adds this tier's output. A slice must not cross a multiple of `block`.
    fn process(&mut self, x: &[f32], y: &mut [f32]) {
        if self.filled == 0 {
            self.transform_input();
        }
        self.input[2 * self.block + self.filled..][..x.len()].copy_from_slice(x);
        for (y, out) in y.iter_mut().zip(&self.output[self.filled..]) {
            *y += out;
        }
        self.filled += x.len();

        // The transforms at either end take their share of the time.
        let work = (self.partitions + 2 * FFT_COST) * self.filled / self.block;
        let target = work.saturating_sub(FFT_COST).min(self.partitions);
        while self.done < target {
            self.add_partition();
        }
        if self.filled == self.block {
            self.finish_output();
            self.input.copy_within(self.block.., 0);
            self.filled = 0;
        }
    }

    /// Starts a new sum with the two latest complete blocks.
    fn transform_input(&mut self) {
        self.time.copy_from_slice(&self.input[..2 * self.block]);
        let done = self.forward.process_with_scratch(
            &mut self.time,
            &mut self.spectrum,
            &mut self.scratch,
        );
        debug_assert!(done.is_ok());
        self.newest = (self.newest + 1) % self.partitions;
        self.history.store(self.newest * self.bins, &self.spectrum);
        self.sum.fill(0.0);
        self.done = 0;
    }

    fn add_partition(&mut self) {
        let slot = (self.newest + self.partitions - self.done) % self.partitions;
        let bins = self.bins;
        let x_re = &self.history.re[slot * bins..][..bins];
        let x_im = &self.history.im[slot * bins..][..bins];
        let h_re = &self.response.re[self.done * bins..][..bins];
        let h_im = &self.response.im[self.done * bins..][..bins];
        let y_re = &mut self.sum.re[..bins];
        let y_im = &mut self.sum.im[..bins];
        for i in 0..bins {
            y_re[i] += x_re[i] * h_re[i] - x_im[i] * h_im[i];
            y_im[i] += x_re[i] * h_im[i] + x_im[i] * h_re[i];
        }
        self.done += 1;
    }

    fn finish_output(&mut self) {
        for ((x, re), im) in self.spectrum.iter_mut().zip(&self.sum.re).zip(&self.sum.im) {
            *x = Complex32::new(*re, *im);
        }
        let done = self.inverse.process_with_scratch(
            &mut self.spectrum,
            &mut self.time,
            &mut self.scratch,
        );
        debug_assert!(done.is_ok());
        self.output.copy_from_slice(&self.time[self.block..]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(len: usize, mut seed: u32) -> Vec<f32> {
        (0..len)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 16) as f32 / 32_768.0 - 1.0
            })
            .collect()
    }

    fn convolve(ir: &[f32], input: &[f32], block: usize) -> Vec<f32> {
        let mut convolver = Convolver::new(ir);
        let mut out = input.to_vec();
        for chunk in out.chunks_mut(block) {
            convolver.process(chunk);
        }
        out
    }

    #[test]
    fn matches_direct_convolution() {
        // Lengths on, before and after every partition boundary.
        for len in [1, 127, 128, 129, 2047, 2048, 2049, 3072, 5000] {
            let ir = noise(len, 1);
            let input = noise(9000, 2);
            let out = convolve(&ir, &input, 64);
            for n in (0..input.len()).step_by(7) {
                let expected: f64 = ir
                    .iter()
                    .zip(input[..=n].iter().rev())
                    .map(|(h, x)| f64::from(*h) * f64::from(*x))
                    .sum();
                let error = (f64::from(out[n]) - expected).abs();
                assert!(
                    error < 2e-6 * len as f64 + 1e-5,
                    "{len} taps at {n}: {error}"
                );
            }
        }
    }

    #[test]
    fn output_does_not_depend_on_block_size() {
        let (ir, input) = (noise(6000, 3), noise(10_000, 4));
        let expected = convolve(&ir, &input, input.len());
        for block in [1, 13, 32, 64, 100, 480, 1024, 4096] {
            assert_eq!(convolve(&ir, &input, block), expected, "{block}");
        }
    }

    /// Counts work rather than time, which would be unreliable in a test.
    #[test]
    fn long_responses_are_spread_over_the_block() {
        let mut convolver = Convolver::new(&noise(48_000, 5));
        let mut most = 0;
        for _ in 0..64 {
            let before = convolver.tiers[1].done;
            convolver.process(&mut [0.5; 64]);
            most = most.max(convolver.tiers[1].done.saturating_sub(before));
        }
        // 45 partitions over 16 slices.
        assert!(most <= 4, "{most}");
    }
}
