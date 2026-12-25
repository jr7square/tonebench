use std::f32::consts::PI;

/// Low-frequency oscillator with an integer phase, so slow rates stay exact
/// at high sample rates and the phase never drifts or needs wrapping.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Lfo {
    /// Position in the cycle, in units of 2^-32 cycles.
    phase: u32,
}

impl Lfo {
    /// Advances one sample at `hz`.
    #[inline]
    pub(crate) fn tick(&mut self, hz: f32, sample_rate: f32) {
        let step = f64::from(hz) / f64::from(sample_rate) * 4_294_967_296.0;
        self.phase = self.phase.wrapping_add(step as u32);
    }

    /// Position in the cycle, in `0.0..1.0`.
    #[inline]
    pub(crate) fn position(&self) -> f64 {
        f64::from(self.phase) / 4_294_967_296.0
    }

    /// Sine at the current phase plus `offset` cycles, with `offset` in `0.0..1.0`.
    #[inline]
    pub(crate) fn sine(&self, offset: f32) -> f32 {
        let phase = self.phase.wrapping_add((offset * 4_294_967_296.0) as u32);
        let half_cycles = phase.cast_signed() as f32 / 2_147_483_648.0;
        // Fold into the quarter cycles around zero, where a short Taylor
        // series is accurate to 4e-6 and much cheaper than `sin`.
        let folded = if half_cycles.abs() > 0.5 {
            half_cycles.signum() - half_cycles
        } else {
            half_cycles
        };
        let x = PI * folded;
        let x2 = x * x;
        x * (1.0 - x2 / 6.0 * (1.0 - x2 / 20.0 * (1.0 - x2 / 42.0 * (1.0 - x2 / 72.0))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_rates_are_exact_at_high_sample_rates() {
        for (hz, rate) in [(0.05, 192_000.0), (0.8, 44_100.0), (12.0, 48_000.0)] {
            let mut lfo = Lfo::default();
            let cycles = 3;
            let mut rises = 0;
            let mut previous = -1.0;
            let mut samples = 0;
            // The first rise is at the start, so one more completes the last cycle.
            while rises <= cycles {
                let value = lfo.sine(0.0);
                if previous < 0.0 && value >= 0.0 {
                    rises += 1;
                }
                previous = value;
                lfo.tick(hz, rate);
                samples += 1;
            }
            let measured = cycles as f32 * rate / (samples - 1) as f32;
            assert!((measured / hz - 1.0).abs() < 1e-3, "{measured} for {hz}");
        }
    }

    #[test]
    fn sine_is_accurate_at_every_offset() {
        let lfo = Lfo::default();
        for i in 0..1000 {
            let offset = i as f32 / 1000.0;
            let exact = (std::f32::consts::TAU * offset).sin();
            assert!((lfo.sine(offset) - exact).abs() < 5e-6, "{offset}");
        }
    }
}
