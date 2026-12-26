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
