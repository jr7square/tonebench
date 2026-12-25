/// Fractional delay line with four-point Lagrange interpolation, which loses
/// about 0.5 dB at 10 kHz (48 kHz rate) in its worst position; linear
/// interpolation loses 2 dB. Its gain never exceeds one, so it is safe in a
/// feedback loop. See DAFX, section 2.5.
#[derive(Debug)]
pub(super) struct DelayLine {
    buffer: Vec<f32>,
    newest: usize,
}

impl DelayLine {
    /// Allocates room for delays up to `max_delay` samples.
    pub(super) fn new(max_delay: f32) -> Self {
        Self {
            buffer: vec![0.0; (max_delay as usize + 4).next_power_of_two()],
            newest: 0,
        }
    }

    pub(super) fn clear(&mut self) {
        self.buffer.fill(0.0);
    }

    #[inline]
    pub(super) fn push(&mut self, x: f32) {
        self.newest = (self.newest + 1) & (self.buffer.len() - 1);
        self.buffer[self.newest] = x;
    }

    /// Reads `delay` samples behind the newest one; `delay` is at least 1.
    #[inline]
    pub(super) fn read(&self, delay: f32) -> f32 {
        let delay = delay.max(1.0);
        let whole = delay as usize;
        let t = delay - whole as f32;
        let mask = self.buffer.len() - 1;
        let at = |age: usize| self.buffer[self.newest.wrapping_sub(age) & mask];
        let (a, b, c, d) = (at(whole - 1), at(whole), at(whole + 1), at(whole + 2));
        let (before, after, last) = (t + 1.0, 1.0 - t, 2.0 - t);
        b * before * after * last * 0.5 + c * before * t * last * 0.5
            - a * t * after * last / 6.0
            - d * before * t * after / 6.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modulation::testing::{RATE, amplitude, sine};

    #[test]
    fn delay_is_accurate_and_loses_little_treble() {
        for (hz, max_loss) in [(1000.0, 0.001), (5000.0, 0.05), (10_000.0, 0.6)] {
            for delay in [1.0, 47.25, 100.5] {
                let mut line = DelayLine::new(120.0);
                let output: Vec<f32> = sine(hz, 9600)
                    .into_iter()
                    .map(|x| {
                        line.push(x);
                        line.read(delay)
                    })
                    .collect();
                let loss = -20.0 * amplitude(&output[4800..], hz).log10();
                assert!((-0.001..max_loss).contains(&loss), "{hz} {delay}: {loss}");
                if hz < 2000.0 {
                    let expected = (std::f32::consts::TAU * hz * (9599.0 - delay) / RATE).sin();
                    assert!((output[9599] - expected).abs() < 2e-3);
                }
            }
        }
    }
}
