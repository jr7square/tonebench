//! Closed-form solutions for diodes and transistors in simple circuits.
//!
//! A diode I = Is (e^(V/Vt) - 1) fed through a resistance has the solution
//! V = p - Vt ω(ln(Is/(g Vt)) + p/Vt), where ω is the Wright omega function
//! (ω + ln ω = x). This replaces an iterative solver with one table lookup.
//!
//! Sources: D. T. Yeh, J. S. Abel and J. O. Smith, "Simplified,
//! physically-informed models of distortion and overdrive guitar effects
//! pedals", DAFx-07 (the clipping circuits); K. J. Werner et al., "An improved
//! and generalized diode clipper model for wave digital filters", AES 139,
//! 2015, and S. D'Angelo, L. Gabrielli and L. Turchet, "Fast approximation of
//! the Lambert W function for virtual analog modelling", DAFx-19 (the use of
//! ω). The interpolation is our own.

use std::array::from_fn;

use crate::table::{END, INTERVALS, limit, split};
use crate::wide::Wide;

/// Saturation current of a small-signal silicon diode, in amps.
const SATURATION: f64 = 2.52e-9;
/// Thermal voltage times ideality factor of the same diode, in volts.
pub(crate) const THERMAL: f64 = 0.0453;

/// The Wright omega function, tabulated.
#[derive(Clone, Debug)]
pub(crate) struct Omega {
    /// Cubic coefficients of each interval, constant term first.
    table: Box<[[f64; 4]; INTERVALS]>,
}

impl Omega {
    const MIN: f64 = -16.0;
    const MAX: f64 = 48.0;
    const PER_UNIT: f64 = 4.0;

    pub(crate) fn new() -> Self {
        let node = |i: usize| {
            let w = solve(Self::MIN + i as f64 / Self::PER_UNIT);
            (w, w / (1.0 + w) / Self::PER_UNIT)
        };
        let mut table = Box::new([[0.0; 4]; INTERVALS]);
        for (i, c) in table.iter_mut().enumerate() {
            let ((a, da), (b, db)) = (node(i), node(i + 1));
            let rise = b - a;
            *c = [a, da, 3.0 * rise - 2.0 * da - db, da + db - 2.0 * rise];
        }
        Self { table }
    }

    /// Both channels are calculated together so that the compiler can use SIMD.
    #[inline(always)]
    pub(crate) fn get(&self, x: [f64; 2]) -> [f64; 2] {
        let mut w = self.up_to_max(x);
        for (w, x) in w.iter_mut().zip(x) {
            if x > Self::MAX {
                *w = asymptote(x);
            }
        }
        w
    }

    /// The same for circuits that cannot exceed [`Self::MAX`], where it stops
    /// rising.
    #[inline(always)]
    pub(crate) fn up_to_max(&self, x: [f64; 2]) -> [f64; 2] {
        let [(l, tl), (r, tr)] =
            x.map(|x| split(limit((x - Self::MIN) * Self::PER_UNIT, 0.0, END)));
        let (l, r, t) = (&self.table[l], &self.table[r], [tl, tr]);
        let mut sum = [l[3], r[3]];
        for k in (0..3).rev() {
            let c = [l[k], r[k]];
            sum = from_fn(|i| sum[i] * t[i] + c[i]);
        }
        sum
    }
}

impl Omega {
    /// The same as [`Self::get`], for long formulas in [`Wide`].
    #[inline(always)]
    pub(crate) fn wide(&self, x: Wide) -> Wide {
        let [l, r] = ((x - Self::MIN) * Self::PER_UNIT).limit(0.0, END).get();
        let ((l, tl), (r, tr)) = (split(l), split(r));
        let (l, r, t) = (&self.table[l], &self.table[r], Wide::new([tl, tr]));
        let c = |k: usize| Wide::new([l[k], r[k]]);
        let w = ((c(3) * t + c(2)) * t + c(1)) * t + c(0);
        let [l, r] = x.get();
        if (l > Self::MAX) | (r > Self::MAX) {
            return beyond(w, x);
        }
        w
    }
}

/// Replaces values of `w` past the end of the table.
#[cold]
#[inline(never)]
fn beyond(w: Wide, x: Wide) -> Wide {
    let (w, x) = (w.get(), x.get());
    Wide::new(from_fn(|i| {
        if x[i] > Omega::MAX {
            asymptote(x[i])
        } else {
            w[i]
        }
    }))
}

/// Series for large arguments; the next term is below 1e-4 where it is used.
/// Kept out of line so the common path need not save registers for the call.
#[inline(never)]
fn asymptote(x: f64) -> f64 {
    let l = x.ln();
    x - l + l / x + l * (l - 2.0) / (2.0 * x * x)
}

/// Newton's method on ω + ln ω = x.
fn solve(x: f64) -> f64 {
    let mut w = if x < 1.0 { x.exp() } else { x };
    for _ in 0..12 {
        w *= (1.0 + x - w.ln()) / (1.0 + w);
    }
    w
}

/// An antiparallel diode pair in parallel with a resistor and a capacitor,
/// driven by a current, as in the feedback loop of an op-amp.
///
/// Backward Euler gives C/T (V - V₋₁) + V/R + I(V) = I_in, solved exactly for
/// the diode that conducts. The other one's leakage is negligible.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DiodePair {
    /// Conductance of the capacitor over one time step.
    pub(crate) capacitor: f64,
    /// Inverse of (total conductance times thermal voltage).
    pub(crate) scale: f64,
    /// ln(Is / (g Vt)).
    pub(crate) offset: f64,
    /// Is / (g Vt).
    pub(crate) leak: f64,
    /// Thermal voltage times ideality factor.
    pub(crate) thermal: f64,
}

impl DiodePair {
    pub(crate) fn new(resistance: f64, capacitance: f64, rate: f64) -> Self {
        Self::of((SATURATION, THERMAL), resistance, capacitance, rate)
    }

    /// The same with other diodes, given by their saturation current and by their
    /// thermal voltage times ideality factor.
    pub(crate) fn of(
        (saturation, thermal): (f64, f64),
        resistance: f64,
        capacitance: f64,
        rate: f64,
    ) -> Self {
        let capacitor = capacitance * rate;
        let scale = 1.0 / ((capacitor + 1.0 / resistance) * thermal);
        let leak = saturation * scale;
        Self {
            capacitor,
            scale,
            offset: leak.ln(),
            leak,
            thermal,
        }
    }

    /// Voltages with `current` flowing in, for a pair without a capacitor whose
    /// circuit keeps the argument of omega below its limit.
    #[inline(always)]
    pub(crate) fn settle(&self, omega: &Omega, current: [f64; 2]) -> [f64; 2] {
        let p = current.map(|i| i.abs() * self.scale + self.leak);
        let w = omega.up_to_max(p.map(|p| self.offset + p));
        from_fn(|i| self.thermal * (p[i] - w[i]).copysign(current[i]))
    }

    /// Advances left and right `voltage` one step with `current` flowing in.
    #[inline(always)]
    pub(crate) fn tick(&self, omega: &Omega, voltage: &mut [f64; 2], current: [f64; 2]) {
        let total: [f64; 2] = from_fn(|i| current[i] + self.capacitor * voltage[i]);
        let p = total.map(|i| i.abs() * self.scale + self.leak);
        let w = omega.get(p.map(|p| self.offset + p));
        *voltage = from_fn(|i| self.thermal * (p[i] - w[i]).copysign(total[i]));
    }
}

/// Softly rectified `x`: near zero below zero, rising with slope one above it.
/// This is the current through a transistor with an emitter resistor.
pub(crate) fn conduction(x: f64, softness: f64) -> f64 {
    softness * solve(x / softness)
}

/// Voltage over an antiparallel diode pair fed through a resistor.
pub(crate) fn diode_clip(input: f64, resistance: f64) -> f64 {
    let leak = SATURATION * resistance / THERMAL;
    let p = input.abs() / THERMAL + leak;
    THERMAL * (p - solve(leak.ln() + p)).copysign(input)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omega_satisfies_its_equation() {
        let omega = Omega::new();
        for i in 0..4000 {
            let x = -12.0 + f64::from(i) * 0.05;
            let [w, _] = omega.get([x, 0.0]);
            assert!((w + w.ln() - x).abs() < 1e-3, "{x}");
            assert!((w - solve(x)).abs() < 5e-5, "{x}");
            let [_, same] = omega.wide(Wide::new([0.0, x])).get();
            assert!((w - same).abs() < 1e-12, "{x}");
        }
    }

    #[test]
    fn settled_diodes_balance_the_input_current() {
        let omega = Omega::new();
        let pair = DiodePair::new(100e3, 100e-12, 384e3);
        for current in [-1e-3, -1e-5, 1e-7, 1e-4] {
            let mut v = [0.0; 2];
            for _ in 0..20_000 {
                pair.tick(&omega, &mut v, [current; 2]);
            }
            let v = v[0];
            let diode = SATURATION * ((v.abs() / THERMAL).exp() - 1.0) * v.signum();
            let sum = v / 100e3 + diode;
            assert!((sum / current - 1.0).abs() < 1e-3, "{current}: {sum}");
        }
    }
}
