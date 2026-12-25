//! Bass, middle and treble controls for a capture.
//!
//! A capture is a snapshot of an amp with its knobs where they were, so its own
//! tone controls are out of reach. These follow it instead. In the middle of
//! their travel they leave the sound exactly as it was.

use std::f32::consts::FRAC_1_SQRT_2;

use tonebench_dsp::{Coefficients, ParamSpec, Ramp, Svf, Taper};

pub const BANDS: usize = 3;
/// Position that changes nothing.
const FLAT: f32 = 5.0;
/// Change in dB per step of a knob: 12 dB at either end.
const DB_PER_STEP: f32 = 2.4;
/// Samples between coefficient updates while a control is moving.
const CONTROL_INTERVAL: u32 = 16;

pub const fn knob(id: &'static str, name: &'static str) -> ParamSpec {
    ParamSpec {
        id,
        name,
        unit: "",
        min: 0.0,
        max: 10.0,
        default: FLAT,
        taper: Taper::Linear,
    }
}

pub struct Tone {
    rate: f32,
    /// Bass, middle and treble in dB.
    gains: [Ramp; BANDS],
    coefficients: [Coefficients; BANDS],
    state: [[Svf; BANDS]; 2],
    until_update: u32,
}

impl Tone {
    pub fn new(rate: f32) -> Self {
        let ticks = (rate * 0.03) as u32 / CONTROL_INTERVAL;
        let mut tone = Self {
            rate,
            gains: [Ramp::new(0.0, ticks); BANDS],
            coefficients: Default::default(),
            state: Default::default(),
            until_update: 0,
        };
        tone.update();
        tone
    }

    pub fn set(&mut self, band: usize, position: f32) {
        if let Some(gain) = self.gains.get_mut(band) {
            gain.set((position - FLAT) * DB_PER_STEP);
        }
    }

    /// Forgets what was heard.
    pub fn clear(&mut self) {
        self.state = Default::default();
    }

    /// Also jumps to where the knobs are.
    pub fn reset(&mut self) {
        self.clear();
        self.gains.iter_mut().for_each(Ramp::snap);
        self.until_update = 0;
        self.update();
    }

    fn update(&mut self) {
        let [bass, middle, treble] = self.gains.map(|gain| gain.value());
        self.coefficients = [
            Coefficients::low_shelf(140.0, FRAC_1_SQRT_2, bass, self.rate),
            Coefficients::bell(600.0, 0.6, middle, self.rate),
            Coefficients::high_shelf(2_400.0, FRAC_1_SQRT_2, treble, self.rate),
        ];
    }

    #[inline]
    pub fn tick(&mut self, sides: [&mut f32; 2]) {
        if self.until_update == 0 {
            self.until_update = CONTROL_INTERVAL;
            if self.gains.iter().any(|gain| !gain.is_settled()) {
                for gain in &mut self.gains {
                    gain.tick();
                }
                self.update();
            }
        }
        self.until_update -= 1;
        for (sample, state) in sides.into_iter().zip(&mut self.state) {
            for (filter, c) in state.iter_mut().zip(&self.coefficients) {
                *sample = filter.tick(c, *sample);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::*;

    fn play(positions: [f32; BANDS], input: &[f32]) -> Vec<f32> {
        let mut tone = Tone::new(48_000.0);
        for (band, position) in positions.into_iter().enumerate() {
            tone.set(band, position);
        }
        tone.reset();
        let tick = |x: &f32| {
            let (mut l, mut r) = (*x, *x);
            tone.tick([&mut l, &mut r]);
            assert_eq!(l, r);
            l
        };
        input.iter().map(tick).collect()
    }

    fn sine(hz: f32) -> Vec<f32> {
        let sample = |n| (TAU * hz * n as f32 / 48_000.0).sin();
        (0..48_000).map(sample).collect()
    }

    fn response(positions: [f32; BANDS], hz: f32) -> f32 {
        let input = sine(hz);
        let power = |x: &[f32]| x[24_000..].iter().map(|x| x * x).sum::<f32>();
        10.0 * (power(&play(positions, &input)) / power(&input)).log10()
    }

    #[test]
    fn the_middle_of_the_travel_changes_nothing() {
        let input = sine(440.0);
        assert!(play([FLAT; BANDS], &input) == input);
    }

    #[test]
    fn each_knob_moves_its_own_range() {
        let ranges = [30.0, 600.0, 12_000.0];
        for band in 0..BANDS {
            for (position, expected) in [(0.0, -12.0), (10.0, 12.0)] {
                let mut positions = [FLAT; BANDS];
                positions[band] = position;
                for (other, hz) in ranges.into_iter().enumerate() {
                    let got = response(positions, hz);
                    if other == band {
                        assert!((got - expected).abs() < 0.5, "{band} at {hz} Hz: {got}");
                    } else {
                        assert!(got.abs() < 1.5, "{band} at {hz} Hz: {got}");
                    }
                }
            }
        }
    }
}
