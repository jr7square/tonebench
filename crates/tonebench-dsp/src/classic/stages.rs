//! Building blocks for solving a pedal's schematic one time step at a time.
//!
//! Capacitors follow the trapezoidal rule: over one step each acts as a
//! resistor in series with a voltage that depends only on the past (see
//! L. W. Nagel, "SPICE2", UC Berkeley, 1975). Left and right are calculated
//! together so that the compiler can use SIMD.

use std::array::from_fn;
use std::f64::consts::TAU;
use std::ops::{Add, AddAssign, Mul, Sub};

use crate::oversample::Frame;
use crate::table::limit;

/// A left and a right value, aligned as one SIMD register.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(align(16))]
pub(super) struct Two(pub(super) [f64; 2]);

impl Two {
    pub(super) fn both(x: f64) -> Self {
        Self([x; 2])
    }

    #[inline(always)]
    pub(super) fn map(self, f: impl Fn(f64) -> f64) -> Self {
        Self(self.0.map(f))
    }

    #[inline(always)]
    pub(super) fn limit(self, low: Self, high: Self) -> Self {
        Self(from_fn(|i| limit(self.0[i], low.0[i], high.0[i])))
    }

    pub(super) fn frame(self) -> Frame {
        self.0.map(|x| x as f32)
    }
}

impl From<Frame> for Two {
    fn from(x: Frame) -> Self {
        Self(x.map(f64::from))
    }
}

impl Add for Two {
    type Output = Self;
    #[inline(always)]
    fn add(self, other: Self) -> Self {
        Self(from_fn(|i| self.0[i] + other.0[i]))
    }
}

impl AddAssign for Two {
    #[inline(always)]
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl Sub for Two {
    type Output = Self;
    #[inline(always)]
    fn sub(self, other: Self) -> Self {
        Self(from_fn(|i| self.0[i] - other.0[i]))
    }
}

impl Mul for Two {
    type Output = Self;
    #[inline(always)]
    fn mul(self, other: Self) -> Self {
        Self(from_fn(|i| self.0[i] * other.0[i]))
    }
}

impl Mul<f64> for Two {
    type Output = Self;
    #[inline(always)]
    fn mul(self, x: f64) -> Self {
        Self(self.0.map(|v| v * x))
    }
}

/// A capacitor, with a resistor in series or without. The current through it is
/// `g` times (the voltage across it minus `past`).
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Branch {
    pub(super) g: f64,
    /// How far `past` moves towards the voltage across in a step.
    renew: f64,
}

impl Branch {
    pub(super) fn new(ohms: f64, farads: f64, rate: f64) -> Self {
        let reactance = 0.5 / (farads * rate);
        let g = 1.0 / (ohms + reactance);
        Self {
            g,
            renew: 2.0 * reactance * g,
        }
    }

    /// Moves on to the next step, after one with this voltage across it.
    #[inline(always)]
    pub(super) fn pass(&self, past: &mut Two, across: Two) {
        *past += (across - *past) * self.renew;
    }
}

/// Conductance over a step of a capacitor by the backward Euler rule, which
/// cannot ring when a conducting junction short-circuits it. Its `past` is just
/// its last voltage.
pub(super) fn damped(farads: f64, rate: f64) -> f64 {
    farads * rate
}

/// One pole, slew limited, clipping at its supply rails.
#[derive(Clone, Copy, Debug)]
pub(super) struct OpAmp {
    /// Rise per step for one volt between the inputs.
    gain: f64,
    slew: f64,
    low: f64,
    high: f64,
}

impl OpAmp {
    /// Gain-bandwidth product in Hz, slew rate in volts per second.
    pub(super) fn new(bandwidth: f64, slew: f64, rails: [f64; 2], rate: f64) -> Self {
        Self {
            gain: TAU * bandwidth / rate,
            slew: slew / rate,
            low: rails[0],
            high: rails[1],
        }
    }

    /// What [`Self::tick`] needs to know about the feedback.
    pub(super) fn damping(&self, feedback: f64) -> f64 {
        1.0 / (1.0 + self.gain * feedback)
    }

    /// Next output. The inverting input is at `feedback` times the output plus
    /// `minus`. The rise falls steadily with the output, so limiting the linear
    /// solution is exact.
    #[inline(always)]
    pub(super) fn tick(&self, plus: Two, minus: Two, damping: f64, last: Two) -> Two {
        let free = (last + (plus - minus) * self.gain) * damping;
        let slew = Two::both(self.slew);
        free.limit(last - slew, last + slew)
            .limit(Two::both(self.low), Two::both(self.high))
    }
}
