//! Trapezoidal state-variable filter.
//!
//! Source: Andrew Simper (Cytomic), "Linear Trapezoidal Integrated State
//! Variable Filter With Low Noise Optimisation". Chosen over direct-form
//! biquads because it behaves well while its cutoff is moving.

use std::f32::consts::PI;

/// Filter response, independent of audio state.
#[derive(Clone, Copy, Debug, Default)]
pub struct Coefficients {
    a1: f32,
    a2: f32,
    a3: f32,
    m0: f32,
    m1: f32,
    m2: f32,
}

impl Coefficients {
    fn new(g: f32, k: f32, m0: f32, m1: f32, m2: f32) -> Self {
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        Self {
            a1,
            a2,
            a3: g * a2,
            m0,
            m1,
            m2,
        }
    }

    fn warp(hz: f32, rate: f32) -> f32 {
        (PI * (hz / rate).clamp(1e-5, 0.49)).tan()
    }

    /// 12 dB/octave low-pass.
    #[must_use]
    pub fn low_pass(hz: f32, q: f32, rate: f32) -> Self {
        Self::new(Self::warp(hz, rate), 1.0 / q, 0.0, 0.0, 1.0)
    }

    /// 12 dB/octave high-pass.
    #[must_use]
    pub fn high_pass(hz: f32, q: f32, rate: f32) -> Self {
        let k = 1.0 / q;
        Self::new(Self::warp(hz, rate), k, 1.0, -k, -1.0)
    }

    /// Peaking filter.
    #[must_use]
    pub fn bell(hz: f32, q: f32, db: f32, rate: f32) -> Self {
        let a = 10.0_f32.powf(db / 40.0);
        let k = 1.0 / (q * a);
        Self::new(Self::warp(hz, rate), k, 1.0, k * (a * a - 1.0), 0.0)
    }

    /// Low shelf.
    #[must_use]
    pub fn low_shelf(hz: f32, q: f32, db: f32, rate: f32) -> Self {
        let a = 10.0_f32.powf(db / 40.0);
        let k = 1.0 / q;
        let g = Self::warp(hz, rate) / a.sqrt();
        Self::new(g, k, 1.0, k * (a - 1.0), a * a - 1.0)
    }

    /// High shelf.
    #[must_use]
    pub fn high_shelf(hz: f32, q: f32, db: f32, rate: f32) -> Self {
        let a = 10.0_f32.powf(db / 40.0);
        let k = 1.0 / q;
        let g = Self::warp(hz, rate) * a.sqrt();
        Self::new(g, k, a * a, k * (1.0 - a) * a, 1.0 - a * a)
    }
}

/// One channel of filter state.
#[derive(Clone, Copy, Debug, Default)]
pub struct Svf {
    s1: f32,
    s2: f32,
}

impl Svf {
    /// Filters one sample.
    #[inline]
    pub fn tick(&mut self, c: &Coefficients, x: f32) -> f32 {
        let v3 = x - self.s2;
        let v1 = c.a1 * self.s1 + c.a2 * v3;
        let v2 = self.s2 + c.a2 * self.s1 + c.a3 * v3;
        self.s1 = flush(2.0 * v1 - self.s1);
        self.s2 = flush(2.0 * v2 - self.s2);
        c.m0 * x + c.m1 * v1 + c.m2 * v2
    }
}

/// Zeroes values far below audibility, before they become slow denormals.
#[inline]
pub(crate) fn flush(x: f32) -> f32 {
    if x.abs() < 1e-20 { 0.0 } else { x }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::{db, sine, tone_level};

    /// The analog filters of R. Bristow-Johnson's "Audio EQ Cookbook", as `[b, a]` with
    /// the constant term first and the corner at 1.
    fn cookbook(shape: &str, q: f32, level: f32) -> [[f32; 3]; 2] {
        let a = 10.0_f32.powf(level / 40.0);
        let slope = a.sqrt() / q;
        match shape {
            "bell" => [[1.0, a / q, 1.0], [1.0, 1.0 / (a * q), 1.0]],
            "low shelf" => [[a * a, a * slope, a], [1.0, slope, a]],
            _ => [[a, a * slope, a * a], [a, slope, 1.0]],
        }
    }

    /// Next to the peak and around the corner, where a wrong width or corner shows. The
    /// level of the peak is right without either.
    #[test]
    fn bells_and_shelves_follow_the_cookbook() {
        const RATE: f32 = 48_000.0;
        for shape in ["bell", "low shelf", "high shelf"] {
            for (q, level) in [(0.5, 12.0), (0.707, -12.0), (3.0, 12.0), (3.0, -12.0)] {
                let coefficients = match shape {
                    "bell" => Coefficients::bell(1000.0, q, level, RATE),
                    "low shelf" => Coefficients::low_shelf(1000.0, q, level, RATE),
                    _ => Coefficients::high_shelf(1000.0, q, level, RATE),
                };
                for hz in [100.0, 500.0, 800.0, 1000.0, 1300.0, 2000.0, 8000.0] {
                    let mut state = Svf::default();
                    let input = sine(hz, 0.5, RATE, 24_000);
                    let output: Vec<f32> = (input.iter())
                        .map(|x| state.tick(&coefficients, *x))
                        .collect();
                    let found = db(tone_level(&output, hz, RATE) / 0.5);
                    let warp = |hz: f32| (std::f32::consts::PI * hz / RATE).tan();
                    let w = warp(hz) / warp(1000.0);
                    let [top, bottom] =
                        cookbook(shape, q, level).map(|p| (p[0] - p[2] * w * w).hypot(p[1] * w));
                    let expected = db(top / bottom);
                    assert!(
                        (found - expected).abs() < 0.1,
                        "{shape}, q {q}, {level} dB at {hz} Hz: {found} dB, not {expected}"
                    );
                }
            }
        }
    }
}
