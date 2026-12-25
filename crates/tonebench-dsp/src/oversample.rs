//! Oversampling for nonlinear stages.
//!
//! Each doubling uses a polyphase half-band filter made of two all-pass
//! chains: H(z) = (A0(z²) + z⁻¹ A1(z²)) / 2. The passband is flat and every
//! all-pass runs at the lower of the two rates. The cost is a phase shift near
//! the top of the audible range, which is harmless when nothing is mixed with
//! the undelayed signal.
//!
//! Sources: R. A. Valenzuela and A. G. Constantinides, "Digital signal
//! processing schemes for efficient interpolation and decimation", IEE Proc. G,
//! 1983 (structure and elliptic design equations); L. Gazsi, "Explicit formulas
//! for lattice wave digital filters", IEEE Trans. CAS, 1985.

use std::f64::consts::PI;

/// Left and right samples.
pub(crate) type Frame = [f32; 2];

/// Runs a nonlinearity at 352.8 to 384 kHz whatever the host rate.
#[derive(Clone, Debug)]
pub(crate) struct Oversampler {
    doublings: u32,
    // Later stages have more room between the audio and its first image, so
    // they need fewer sections.
    first: [HalfBand<4>; 2],
    second: [HalfBand<2>; 2],
    third: [HalfBand<1>; 2],
}

impl Oversampler {
    pub(crate) fn new(rate: f32) -> Self {
        Self {
            doublings: match rate {
                r if r <= 50_000.0 => 3,
                r if r <= 100_000.0 => 2,
                _ => 1,
            },
            first: [HalfBand::new(0.04); 2],
            second: [HalfBand::new(0.27); 2],
            third: [HalfBand::new(0.385); 2],
        }
    }

    /// Calls to the nonlinearity per input frame.
    pub(crate) fn factor(&self) -> f32 {
        (1_u32 << self.doublings) as f32
    }

    pub(crate) fn reset(&mut self) {
        self.first.iter_mut().for_each(HalfBand::reset);
        self.second.iter_mut().for_each(HalfBand::reset);
        self.third.iter_mut().for_each(HalfBand::reset);
    }

    #[inline]
    pub(crate) fn process(&mut self, x: Frame, mut f: impl FnMut(Frame) -> Frame) -> Frame {
        let [up1, down1] = &mut self.first;
        let [up2, down2] = &mut self.second;
        let [up3, down3] = &mut self.third;
        let doublings = self.doublings;
        down1.decimate(up1.interpolate(x).map(|x| {
            if doublings == 1 {
                return f(x);
            }
            down2.decimate(up2.interpolate(x).map(|x| {
                if doublings == 2 {
                    return f(x);
                }
                down3.decimate(up3.interpolate(x).map(&mut f))
            }))
        }))
    }
}

/// `N` all-pass sections in each of the two branches. Lanes hold left and right
/// of the first branch, then left and right of the second.
#[derive(Clone, Copy, Debug)]
struct HalfBand<const N: usize> {
    coefficients: [[f32; 4]; N],
    input: [f32; 4],
    state: [[f32; 4]; N],
}

impl<const N: usize> HalfBand<N> {
    /// Designs an elliptic half-band filter. `transition` is the width of the
    /// transition band as a fraction of the higher rate.
    fn new(transition: f64) -> Self {
        let k = ((1.0 - 2.0 * transition) * PI / 4.0).tan().powi(2);
        let root = (1.0 - k * k).powf(0.25);
        let e = 0.5 * (1.0 - root) / (1.0 + root);
        let q = e + 2.0 * e.powi(5) + 15.0 * e.powi(9) + 150.0 * e.powi(13);
        let order = (4 * N + 1) as f64;
        let section = |index: usize| {
            let angle = (index + 1) as f64 * PI / order;
            let sign = |i: i32| if i % 2 == 0 { 1.0 } else { -1.0 };
            let numerator: f64 = (0..8)
                .map(|i| sign(i) * q.powi(i * (i + 1)) * (f64::from(2 * i + 1) * angle).sin())
                .sum();
            let denominator: f64 = (1..8)
                .map(|i| sign(i) * q.powi(i * i) * (f64::from(2 * i) * angle).cos())
                .sum();
            let w = (q.powf(0.25) * numerator / (0.5 + denominator)).powi(2);
            let x = ((1.0 - w * k) * (1.0 - w / k)).sqrt() / (1.0 + w);
            ((1.0 - x) / (1.0 + x)) as f32
        };
        Self {
            coefficients: std::array::from_fn(|n| {
                let (a, b) = (section(2 * n), section(2 * n + 1));
                [a, a, b, b]
            }),
            input: [0.0; 4],
            state: [[0.0; 4]; N],
        }
    }

    fn reset(&mut self) {
        self.input = [0.0; 4];
        self.state = [[0.0; 4]; N];
    }

    #[inline(always)]
    fn tick(&mut self, mut x: [f32; 4]) -> [f32; 4] {
        // A section's previous output is also the next one's previous input.
        let mut previous = std::mem::replace(&mut self.input, x.map(flush));
        for (c, state) in self.coefficients.iter().zip(&mut self.state) {
            let old = *state;
            x = std::array::from_fn(|i| c[i] * (x[i] - old[i]) + previous[i]);
            *state = x.map(flush);
            previous = old;
        }
        x
    }

    #[inline]
    fn interpolate(&mut self, [l, r]: Frame) -> [Frame; 2] {
        let [l0, r0, l1, r1] = self.tick([l, r, l, r]);
        [[l0, r0], [l1, r1]]
    }

    #[inline]
    fn decimate(&mut self, [older, newer]: [Frame; 2]) -> Frame {
        let [l0, r0, l1, r1] = self.tick([newer[0], newer[1], older[0], older[1]]);
        [0.5 * (l0 + l1), 0.5 * (r0 + r1)]
    }
}

/// Rounds values around 1e-22 and below to zero before they become slow
/// denormals. Two additions cost less here than a comparison.
#[inline]
pub(crate) fn flush(x: f32) -> f32 {
    const TINY: f32 = 1e-15;
    (x + TINY) - TINY
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::{db, sine, tone_level};

    #[test]
    fn round_trip_is_flat_to_20_khz() {
        for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            for hz in [50.0, 1000.0, 10_000.0, 20_000.0] {
                let mut os = Oversampler::new(rate);
                let output: Vec<f32> = sine(hz, 0.5, rate, 16_384)
                    .iter()
                    .map(|&x| os.process([x, -x], |x| x)[0])
                    .collect();
                let gain = db(tone_level(&output, hz, rate) / 0.5);
                assert!(gain.abs() < 0.02, "{gain} dB at {hz} Hz, rate {rate}");
            }
        }
    }

    /// Filters inside the nonlinearity are tuned for the rate this implies.
    #[test]
    fn the_nonlinearity_runs_as_often_as_promised() {
        for rate in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0] {
            let mut os = Oversampler::new(rate);
            let mut calls = 0.0;
            os.process([0.0; 2], |x| {
                calls += 1.0;
                x
            });
            assert_eq!(calls, os.factor());
            assert!((352_800.0..=384_000.0).contains(&(rate * calls)), "{rate}");
        }
    }

    /// Images left by interpolation would intermodulate in the nonlinearity.
    #[test]
    fn interpolation_images_are_below_80_db() {
        let rate = 48_000.0;
        for hz in [1000.0, 10_000.0, 20_000.0] {
            let mut os = Oversampler::new(rate);
            let mut inner = Vec::new();
            for x in sine(hz, 1.0, rate, 8192) {
                os.process([x, x], |x| {
                    inner.push(x[0]);
                    x
                });
            }
            for multiple in 1..=4 {
                for image in [-hz, hz].map(|side| multiple as f32 * rate + side) {
                    let level = db(tone_level(&inner, image, rate * 8.0));
                    assert!(level < -80.0, "{level} dB at {image} Hz from {hz} Hz");
                }
            }
        }
    }
}
