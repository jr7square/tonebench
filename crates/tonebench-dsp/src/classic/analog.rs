//! Networks of resistors and capacitors as ratios of polynomials.

use std::array::from_fn;

use crate::oversample::Frame;

/// A filter of up to third order, by the bilinear transform.
#[derive(Clone, Copy, Debug)]
pub(super) struct Analog {
    top: [f64; 4],
    bottom: [f64; 4],
    state: [[f64; 3]; 2],
}

/// What a transistor as a follower lacks to a gain of one. It damps the peaks of
/// the filters below. Assumed: 65 ohms of a small transistor at 0.4 mA against 10k,
/// and as much again for the current into its base.
const LOSS: f64 = 0.015;

/// Multiplies two polynomials whose product is of third order at most.
fn product(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    from_fn(|n| (0..=n).map(|i| a[i] * b[n - i]).sum())
}

impl Analog {
    /// Coefficients of 1, s, s² and s³ above and below the line.
    pub(super) fn new(top: [f64; 4], bottom: [f64; 4], rate: f32) -> Self {
        let order = (0..4).rev().find(|i| bottom[*i] != 0.0).unwrap_or(0);
        // s = 2 rate (1 - z) / (1 + z), everything times (1 + z) to the order.
        let turn = |p: [f64; 4]| {
            let mut sum = [0.0; 4];
            for (i, factor) in p.iter().enumerate().take(order + 1) {
                let mut term = [
                    factor * (2.0 * f64::from(rate)).powi(i as i32),
                    0.0,
                    0.0,
                    0.0,
                ];
                for k in 0..order {
                    let sign = if k < i { -1.0 } else { 1.0 };
                    term = product(term, [1.0, sign, 0.0, 0.0]);
                }
                sum = from_fn(|n| sum[n] + term[n]);
            }
            sum
        };
        let (top, bottom) = (turn(top), turn(bottom));
        Self {
            top: top.map(|x| x / bottom[0]),
            bottom: bottom.map(|x| x / bottom[0]),
            state: [[0.0; 3]; 2],
        }
    }

    /// First order: passes what is below `hz`.
    pub(super) fn low_pass(hz: f64, rate: f32) -> Self {
        let seconds = 1.0 / (std::f64::consts::TAU * hz);
        Self::new([1.0, 0.0, 0.0, 0.0], [1.0, seconds, 0.0, 0.0], rate)
    }

    /// First order: passes what is above `hz`.
    pub(super) fn high_pass(hz: f64, rate: f32) -> Self {
        let seconds = 1.0 / (std::f64::consts::TAU * hz);
        Self::new([0.0, seconds, 0.0, 0.0], [1.0, seconds, 0.0, 0.0], rate)
    }

    /// Second order: passes what is below `hz`.
    pub(super) fn resonant(hz: f64, q: f64, rate: f32) -> Self {
        let seconds = 1.0 / (std::f64::consts::TAU * hz);
        let bottom = [1.0, seconds / q, seconds * seconds, 0.0];
        Self::new([1.0, 0.0, 0.0, 0.0], bottom, rate)
    }

    /// Two equal resistors into a transistor as a follower, with `first` from their
    /// middle to its output and `last` from its input to ground.
    pub(super) fn sallen_key_2(ohms: f64, [first, last]: [f64; 2], rate: f32) -> Self {
        let [a, b] = [ohms * first, ohms * last];
        let bottom = [1.0, 2.0 * b + a * LOSS, a * b, 0.0];
        Self::new([1.0, 0.0, 0.0, 0.0], bottom, rate)
    }

    /// The same with one more resistor in front, and `ground` between the two.
    pub(super) fn sallen_key_3(ohms: f64, [ground, first, last]: [f64; 3], rate: f32) -> Self {
        let [a, b, c] = [ohms * ground, ohms * first, ohms * last];
        let bottom = [
            1.0,
            a + 3.0 * c + 2.0 * b * LOSS,
            2.0 * c * (a + b) + a * b * LOSS,
            a * b * c,
        ];
        Self::new([1.0, 0.0, 0.0, 0.0], bottom, rate)
    }

    #[inline]
    pub(super) fn tick(&mut self, x: Frame) -> Frame {
        let (t, b) = (&self.top, &self.bottom);
        from_fn(|i| {
            let (x, s) = (f64::from(x[i]), &mut self.state[i]);
            let y = t[0] * x + s[0];
            *s = [
                flush(t[1] * x - b[1] * y + s[1]),
                flush(t[2] * x - b[2] * y + s[2]),
                flush(t[3] * x - b[3] * y),
            ];
            y as f32
        })
    }

    pub(super) fn reset(&mut self) {
        self.state = [[0.0; 3]; 2];
    }
}

/// Zeroes values far below audibility, before they become slow denormals.
#[inline]
fn flush(x: f64) -> f64 {
    if x.abs() < 1e-20 { 0.0 } else { x }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::{db, sine, tone_level};

    fn level(filter: &mut Analog, hz: f32) -> f32 {
        let output: Vec<f32> = sine(hz, 1.0, 48_000.0, 24_000)
            .into_iter()
            .map(|x| filter.tick([x; 2])[0])
            .collect();
        db(tone_level(&output, hz, 48_000.0))
    }

    #[test]
    fn responses_are_those_of_the_formulas() {
        let mut first = Analog::low_pass(1000.0, 48_000.0);
        assert!((level(&mut first, 1000.0) + 3.01).abs() < 0.05);
        let mut second = Analog::resonant(500.0, 2.0, 48_000.0);
        assert!((level(&mut second, 500.0) - 6.02).abs() < 0.05);
        // With only the first capacitor it is a filter of first order.
        let mut third = Analog::sallen_key_3(10e3, [15.9155e-9, 1e-13, 0.0], 48_000.0);
        assert!((level(&mut third, 1000.0) + 3.01).abs() < 0.05);
        let mut high = Analog::high_pass(100.0, 48_000.0);
        assert!((level(&mut high, 100.0) + 3.01).abs() < 0.05);
    }
}
