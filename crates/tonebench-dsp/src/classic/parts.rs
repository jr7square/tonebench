//! Parts for models that solve a circuit's equations sample by sample.
//!
//! With the trapezoidal rule a capacitor is a voltage behind a resistance, both
//! known before the time step, so every step is a circuit of resistors and
//! sources only (L. O. Chua and P.-M. Lin, "Computer-Aided Analysis of
//! Electronic Circuits", 1975).

use std::array::from_fn;
use std::ops::{Add, Mul, Sub};

/// Left and right voltages or currents.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Pair(pub(super) [f64; 2]);

impl Add for Pair {
    type Output = Self;
    #[inline(always)]
    fn add(self, other: Self) -> Self {
        Self(from_fn(|n| self.0[n] + other.0[n]))
    }
}

impl Sub for Pair {
    type Output = Self;
    #[inline(always)]
    fn sub(self, other: Self) -> Self {
        Self(from_fn(|n| self.0[n] - other.0[n]))
    }
}

impl Mul<f64> for Pair {
    type Output = Self;
    #[inline(always)]
    fn mul(self, factor: f64) -> Self {
        Self(self.0.map(|x| x * factor))
    }
}

/// Rounds inaudible values to zero before they become slow denormals.
#[inline(always)]
fn flush(x: Pair) -> Pair {
    const TINY: f64 = 1e-12;
    Pair(x.0.map(|x| (x + TINY) - TINY))
}

/// A capacitor, alone or with a resistor across it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Capacitor {
    /// The resistance over one time step, and the voltage behind it.
    pub(super) z: f64,
    pub(super) e: Pair,
    /// Share of the voltage that is remembered, two without a resistor.
    keep: f64,
}

impl Capacitor {
    pub(super) fn new(farads: f64, rate: f32) -> Self {
        Self::with_resistor(farads, f64::INFINITY, rate)
    }

    pub(super) fn with_resistor(farads: f64, ohms: f64, rate: f32) -> Self {
        let conductance = 2.0 * farads * f64::from(rate);
        let z = 1.0 / (conductance + 1.0 / ohms);
        Self {
            z,
            e: Pair::default(),
            keep: 2.0 * conductance * z,
        }
    }

    /// Ends the time step, given the voltage across it.
    #[inline(always)]
    pub(super) fn voltage(&mut self, v: Pair) {
        self.e = v * self.keep - self.e;
    }

    /// Ends the time step, given the current through both parts.
    #[inline(always)]
    pub(super) fn current(&mut self, i: Pair) {
        self.voltage(self.e + i * self.z);
    }

    pub(super) fn reset(&mut self) {
        self.e = Pair::default();
    }

    /// Needed every few time steps.
    #[inline(always)]
    pub(super) fn flush(&mut self) {
        self.e = flush(self.e);
    }
}

/// A capacitor and a resistor in series.
#[derive(Clone, Copy, Debug)]
pub(super) struct Coupling {
    /// The conductance over one time step, and the voltage behind it.
    pub(super) y: f64,
    pub(super) e: Pair,
    /// Share of the difference that charges the capacitor.
    charge: f64,
}

impl Coupling {
    pub(super) fn new(farads: f64, ohms: f64, rate: f32) -> Self {
        let z = 0.5 / (farads * f64::from(rate));
        let y = 1.0 / (z + ohms);
        Self {
            y,
            e: Pair::default(),
            charge: 2.0 * z * y,
        }
    }

    /// Ends the time step, given the voltage across both. Returns the current
    /// divided by `y`.
    #[inline(always)]
    pub(super) fn voltage(&mut self, v: Pair) -> Pair {
        let rest = v - self.e;
        self.e = self.e + rest * self.charge;
        rest
    }

    pub(super) fn reset(&mut self) {
        self.e = Pair::default();
    }

    /// Needed every few time steps.
    #[inline(always)]
    pub(super) fn flush(&mut self) {
        self.e = flush(self.e);
    }
}

/// An op-amp's lowest and highest output. The limited signal is averaged over
/// each step of the input against aliasing (see `shaper.rs`).
#[derive(Clone, Copy, Debug)]
pub(super) struct Rails(pub(super) f64, pub(super) f64);

impl Rails {
    #[inline(always)]
    pub(super) fn clamp(self, x: f64) -> f64 {
        x.max(self.0).min(self.1)
    }

    #[inline(always)]
    pub(super) fn tick(self, last: &mut Pair, x: Pair) -> Pair {
        let a = std::mem::replace(last, x);
        let inside = |x: Pair| x.0.map(|x| self.clamp(x)) == x.0;
        if inside(a) & inside(x) {
            (a + x) * 0.5
        } else {
            self.limit(a, x)
        }
    }

    #[inline(never)]
    fn limit(self, Pair(a): Pair, Pair(b): Pair) -> Pair {
        Pair(from_fn(|n| {
            let step = b[n] - a[n];
            if step.abs() < 1e-6 {
                self.clamp(b[n])
            } else {
                (self.integral(b[n]) - self.integral(a[n])) / step
            }
        }))
    }

    fn integral(self, x: f64) -> f64 {
        let inside = self.clamp(x);
        inside * (x - 0.5 * inside)
    }
}
