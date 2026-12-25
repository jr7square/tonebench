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

/// Resistors around [`Analog::follower`].
const OHMS: f64 = 10e3;
/// Collector current of its transistor, 4 V across 10k, over the thermal voltage.
const SIEMENS: f64 = 0.4e-3 / 0.0258;
/// Its current gain.
const GAIN: f64 = 300.0;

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

    /// A transistor as a follower, with 10k at its emitter and 10k twice in a row into
    /// its base: `first` from their middle to its emitter and `last` from its base to
    /// ground. `front` is one more such resistor with a capacitor to ground before
    /// them. The source has some `ohms` itself, and `load` is what follows.
    ///
    /// That the transistor needs some current damps the filter's peak a lot, so this
    /// is Kirchhoff's law and not the formula for an ideal follower.
    pub(super) fn follower(
        [ohms, load]: [f64; 2],
        front: Option<f64>,
        [first, last]: [f64; 2],
        rate: f32,
    ) -> Self {
        let sum = |a: [f64; 4], b: [f64; 4], share: f64| from_fn(|i| a[i] + share * b[i]);
        let into_base = SIEMENS / GAIN;
        let gain = SIEMENS + into_base;
        let droop = 1.0 + OHMS * into_base;
        // From the output back to the input, all as multiples of the same unknown.
        let output = [gain, first * droop, first * last * OHMS, 0.0];
        let base = [1.0 / OHMS + 1.0 / load + gain, first * droop, 0.0, 0.0];
        let mut middle = product(base, [droop, OHMS * last, 0.0, 0.0]);
        middle = sum(middle, output, -OHMS * into_base);
        // But for rounding.
        middle[2] = output[2];
        // Through both resistors and `first`, times 10k.
        let across: [f64; 4] = sum(middle, output, -1.0);
        let current = sum(
            sum(middle, base, -1.0),
            product(across, [0.0, first, 0.0, 0.0]),
            OHMS,
        );
        let input = match front {
            None => sum(middle, current, 1.0 + ohms / OHMS),
            Some(farads) => {
                let ohms = OHMS + ohms;
                let corner = product(sum(middle, current, 1.0), [1.0, ohms * farads, 0.0, 0.0]);
                sum(corner, current, ohms / OHMS)
            }
        };
        Self::new(output, input, rate)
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
        let mut high = Analog::high_pass(100.0, 48_000.0);
        assert!((level(&mut high, 100.0) + 3.01).abs() < 0.05);
    }

    /// Against the same three circuits solved node by node at each frequency.
    #[test]
    fn followers_are_those_of_the_circuit() {
        let rate = 192_000.0;
        let cases = [
            (
                [0.0, 100e3],
                Some(6.8e-9),
                [82e-9, 330e-12],
                [0.38, 0.50, -7.66],
            ),
            (
                [5e3, f64::INFINITY],
                Some(2.2e-9),
                [33e-9, 1e-9],
                [1.86, 0.89, -10.96],
            ),
            ([0.0, 6.7e3], None, [39e-9, 330e-12], [0.10, 1.30, 4.59]),
        ];
        for (ohms, front, farads, expected) in cases {
            let mut filter = Analog::follower(ohms, front, farads, rate);
            for (hz, expected) in [1000.0, 2000.0, 3500.0].into_iter().zip(expected) {
                filter.reset();
                let output: Vec<f32> = sine(hz, 1.0, rate, 38_400)
                    .into_iter()
                    .map(|x| filter.tick([x; 2])[0])
                    .collect();
                let found = db(tone_level(&output, hz, rate));
                println!("{hz}: {found:.2}");
                assert!((found - expected).abs() < 0.1, "{hz} Hz: {found}");
            }
        }
    }
}
