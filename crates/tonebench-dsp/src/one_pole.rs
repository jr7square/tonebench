//! First-order filters, the building block of passive tone circuits.

use std::array::from_fn;
use std::f32::consts::PI;

use crate::oversample::{Frame, flush};

/// Stereo first-order low-pass, trapezoidal integration (V. Zavalishin, "The
/// Art of VA Filter Design"). The high-pass is the input minus the output.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct OnePole {
    state: Frame,
}

impl OnePole {
    /// Coefficient for a cutoff. Safe to interpolate.
    pub(crate) fn coefficient(hz: f32, rate: f32) -> f32 {
        let g = (PI * (hz / rate).min(0.49)).tan();
        g / (1.0 + g)
    }

    #[inline]
    pub(crate) fn low(&mut self, c: f32, x: Frame) -> Frame {
        let v: Frame = from_fn(|i| (x[i] - self.state[i]) * c);
        let y = from_fn(|i| self.state[i] + v[i]);
        self.state = from_fn(|i| flush(y[i] + v[i]));
        y
    }

    #[inline]
    pub(crate) fn high(&mut self, c: f32, x: Frame) -> Frame {
        let low = self.low(c, x);
        [x[0] - low[0], x[1] - low[1]]
    }
}
