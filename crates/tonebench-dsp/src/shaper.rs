//! Anti-aliased memoryless clipping.
//!
//! First-order antiderivative anti-aliasing: J. D. Parker, V. Zavalishin and
//! E. Le Bivic, "Reducing the aliasing of nonlinear waveshaping using
//! continuous-time convolution", DAFx-16. The output is the curve's average
//! over each step of the input. The curve is a piecewise cubic, so its integral
//! is known exactly and the division does not amplify table errors.

use std::array::from_fn;

use crate::table::{END, INTERVALS, limit, split};

/// A curve that is flat outside `-range..range`.
#[derive(Clone, Debug)]
pub(crate) struct Shaper {
    range: f64,
    per_unit: f64,
    /// Integral over each interval as a quartic, constant term first.
    table: Box<[[f64; 5]; INTERVALS]>,
    /// Values at both ends.
    ends: [f64; 2],
}

/// Previous left and right inputs, with the integral there.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ShaperState {
    x: [f64; 2],
    integral: [f64; 2],
}

impl Shaper {
    pub(crate) fn new(range: f64, curve: impl Fn(f64) -> f64) -> Self {
        let width = 2.0 * range / INTERVALS as f64;
        let node = |i: usize| {
            let x = i as f64 * width - range;
            let d = width * 1e-3;
            (curve(x), (curve(x + d) - curve(x - d)) / 2e-3)
        };
        let mut table = Box::new([[0.0; 5]; INTERVALS]);
        let mut integral = 0.0;
        for (i, c) in table.iter_mut().enumerate() {
            let ((a, da), (b, db)) = (node(i), node(i + 1));
            let rise = b - a;
            let cubic = [a, da, 3.0 * rise - 2.0 * da - db, da + db - 2.0 * rise];
            *c = [
                integral,
                cubic[0] * width,
                cubic[1] * width / 2.0,
                cubic[2] * width / 3.0,
                cubic[3] * width / 4.0,
            ];
            integral = c.iter().sum();
        }
        Self {
            range,
            per_unit: 1.0 / width,
            table,
            ends: [curve(-range), curve(range)],
        }
    }

    /// The curve itself.
    #[inline(always)]
    pub(crate) fn value(&self, x: [f64; 2]) -> [f64; 2] {
        let [(l, tl), (r, tr)] = x.map(|x| self.locate(x));
        let (l, r, t) = (&self.table[l], &self.table[r], [tl, tr]);
        let mut sum = [4.0 * l[4], 4.0 * r[4]];
        for (k, power) in [(3, 3.0), (2, 2.0), (1, 1.0)] {
            let c = [power * l[k], power * r[k]];
            sum = from_fn(|i| sum[i] * t[i] + c[i]);
        }
        sum.map(|y| y * self.per_unit)
    }

    /// State of an input resting at `x`.
    pub(crate) fn state(&self, x: f64) -> ShaperState {
        ShaperState {
            x: [x; 2],
            integral: self.integral([x; 2]),
        }
    }

    /// Both channels are calculated together so that the compiler can use SIMD.
    #[inline(always)]
    pub(crate) fn tick(&self, state: &mut ShaperState, x: [f64; 2]) -> [f64; 2] {
        let integral = self.integral(x);
        let dx: [f64; 2] = from_fn(|i| x[i] - state.x[i]);
        let mut y = from_fn(|i| (integral[i] - state.integral[i]) / dx[i]);
        if dx[0].abs() < 1e-6 || dx[1].abs() < 1e-6 {
            // Too small to divide by.
            let direct = self.value(from_fn(|i| 0.5 * (x[i] + state.x[i])));
            y = from_fn(|i| if dx[i].abs() < 1e-6 { direct[i] } else { y[i] });
        }
        *state = ShaperState { x, integral };
        y
    }

    #[inline(always)]
    fn integral(&self, x: [f64; 2]) -> [f64; 2] {
        let inside = x.map(|x| limit(x, -self.range, self.range));
        let [(l, tl), (r, tr)] = inside.map(|x| self.locate(x));
        let (l, r, t) = (&self.table[l], &self.table[r], [tl, tr]);
        let mut sum = [l[4], r[4]];
        for k in (0..4).rev() {
            let c = [l[k], r[k]];
            sum = from_fn(|i| sum[i] * t[i] + c[i]);
        }
        from_fn(|i| sum[i] + self.ends[usize::from(x[i] > 0.0)] * (x[i] - inside[i]))
    }

    /// Interval and fraction for an `x` within the range.
    #[inline(always)]
    fn locate(&self, x: f64) -> (usize, f64) {
        split(limit((x + self.range) * self.per_unit, 0.0, END))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_curve_and_is_flat_outside_its_range() {
        let shaper = Shaper::new(4.0, f64::tanh);
        for i in -600..=600 {
            let x = f64::from(i) * 0.01;
            let expected = x.clamp(-4.0, 4.0).tanh();
            assert!((shaper.value([x, 0.0])[0] - expected).abs() < 1e-6, "{x}");
            // Tiny steps on both sides of the switch to direct evaluation.
            for step in [1e-7, 2e-6, 1e-3] {
                let mut state = shaper.state(x);
                let [y, _] = shaper.tick(&mut state, [x + step; 2]);
                assert!((y - expected).abs() < step + 1e-6, "{x} + {step}");
            }
        }
    }
}
