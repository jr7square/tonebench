//! Pitch vibrato: a delay that keeps getting longer and shorter.
//!
//! See DAFX, section 2.6. The depth is a pitch, not a time, so that turning up
//! the rate does not make it seasick.

use std::f32::consts::{FRAC_1_SQRT_2, TAU};

use super::delay::DelayLine;
use super::{Controls, crossfade, linear, log};
use crate::lfo::Lfo;
use crate::{Coefficients, Descriptor, Effect, Kind, ParamSpec, Svf};

const PARAMS: [ParamSpec; 5] = [
    log("rate", "Rate", "Hz", [0.3, 4.6, 10.0]),
    linear("depth", "Depth", "%", [0.0, 45.0, 100.0]),
    // How far the right side is behind the left, in the cycle.
    linear("spread", "Spread", "°", [0.0, 40.0, 180.0]),
    log("tone", "Tone", "Hz", [1500.0, 9000.0, 16_000.0]),
    linear("mix", "Mix", "%", [0.0, 100.0, 100.0]),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "vibrato",
    name: "Vibrato",
    kind: Kind::Tremolo,
    about: "Bends the pitch up and down like a singer's voice. Spread lets left and right \
            bend at different moments.",
    inspired_by: None,
    params: &PARAMS,
    create: |rate| Box::new(Vibrato::new(rate)),
};

/// Frequency ratio minus one at full depth: 80 cents either way.
const MAX_DETUNE: f32 = 0.047;
/// Largest excursion in seconds.
const MAX_SWING: f32 = 0.006;
/// Shortest delay in seconds.
const NEAREST: f32 = 0.0005;

#[derive(Debug)]
struct Vibrato {
    sample_rate: f32,
    controls: Controls<{ PARAMS.len() }>,
    lfo: Lfo,
    lines: [DelayLine; 2],
    high_cut: Coefficients,
    filters: [Svf; 2],
    rate: f32,
    /// In samples.
    swing: f32,
    spread: f32,
    dry: f32,
    wet: f32,
}

impl Vibrato {
    fn new(sample_rate: f32) -> Self {
        let longest = (NEAREST + 2.0 * MAX_SWING) * sample_rate + 2.0;
        Self {
            sample_rate,
            controls: Controls::new(&PARAMS, sample_rate),
            lfo: Lfo::default(),
            lines: [DelayLine::new(longest), DelayLine::new(longest)],
            high_cut: Coefficients::default(),
            filters: Default::default(),
            rate: 0.0,
            swing: 0.0,
            spread: 0.0,
            dry: 0.0,
            wet: 1.0,
        }
    }

    fn update(&mut self, [rate, depth, spread, tone, mix]: [f32; PARAMS.len()]) {
        self.rate = rate;
        let swing = (MAX_DETUNE / (TAU * rate)).min(MAX_SWING);
        self.swing = depth * 0.01 * swing * self.sample_rate;
        self.spread = spread / 360.0;
        self.high_cut = Coefficients::low_pass(tone, FRAC_1_SQRT_2, self.sample_rate);
        (self.dry, self.wet) = crossfade(mix * 0.01, 1.0);
    }
}

impl Effect for Vibrato {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap();
        self.lfo = Lfo::default();
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.filters = Default::default();
    }

    fn is_whole_on_the_left(&self) -> bool {
        true
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            if let Some(values) = self.controls.tick() {
                self.update(values);
            }
            self.lfo.tick(self.rate, self.sample_rate);
            for (channel, (x, offset)) in [(l, 0.0), (r, self.spread)].into_iter().enumerate() {
                let line = &mut self.lines[channel];
                line.push(*x);
                // As short as the swing allows, to answer the fingers at once.
                let delay = NEAREST * self.sample_rate + self.swing * (1.0 + self.lfo.sine(offset));
                let wet = self.filters[channel].tick(&self.high_cut, line.read(delay));
                *x = self.dry * *x + self.wet * wet;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::modulation::testing::{RATE, build, run, sine};

    /// Highest and lowest frequency, from the times between zero crossings.
    fn pitches(rate: f32, depth: f32) -> (f32, f32) {
        let settings = [("rate", rate), ("depth", depth), ("spread", 0.0)];
        let (left, _) = run(&mut *build("vibrato", &settings), &sine(1000.0, 192_000));
        let crossings: Vec<f32> = left[48_000..]
            .windows(2)
            .enumerate()
            .filter(|(_, x)| x[0] < 0.0 && x[1] >= 0.0)
            .map(|(n, x)| n as f32 + x[0] / (x[0] - x[1]))
            .collect();
        let periods = crossings.windows(5).map(|t| (t[4] - t[0]) / 4.0);
        let (short, long) = periods.fold((f32::MAX, 0.0_f32), |(a, b), t| (a.min(t), b.max(t)));
        (RATE / short, RATE / long)
    }

    #[test]
    fn depth_is_a_pitch_whatever_the_rate() {
        for rate in [2.0, 5.0, 10.0] {
            let (high, low) = pitches(rate, 100.0);
            for cents in [
                1200.0 * (high / 1000.0).log2(),
                -1200.0 * (low / 1000.0).log2(),
            ] {
                assert!((74.0..86.0).contains(&cents), "{rate} Hz: {cents} cents");
            }
        }
        let (high, low) = pitches(5.0, 0.0);
        assert!(high - low < 0.1);
    }
}
