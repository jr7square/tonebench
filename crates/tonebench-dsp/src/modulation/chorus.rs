//! Stereo chorus voiced like a bucket-brigade one.
//!
//! Each channel mixes two modulated taps with the dry signal. The taps drift
//! at unrelated rates, so the pattern does not audibly repeat, and left and
//! right move in opposite directions: while one side is sharp the other is
//! flat. No tap is polarity-inverted, so the mono sum keeps its body.
//!
//! What is borrowed from bucket brigades is the band limit of the filters
//! around them, not clock noise or distortion: C. Raffel and J. O. Smith,
//! "Practical Modeling of Bucket-Brigade Device Circuits", DAFx-10; M. Holters
//! and J. D. Parker, "A Combined Model for a Bucket Brigade Device and its
//! Input and Output Filters", DAFx-18. Delay ranges follow Dattorro.

use std::f32::consts::{FRAC_1_SQRT_2, TAU};

use super::delay::DelayLine;
use super::{Controls, crossfade, linear, log};
use crate::lfo::Lfo;
use crate::{Coefficients, Descriptor, Effect, Kind, ParamSpec, Svf};

const PARAMS: [ParamSpec; 5] = [
    log("rate", "Rate", "Hz", [0.1, 0.7, 8.0]),
    linear("depth", "Depth", "%", [0.0, 60.0, 100.0]),
    log("tone", "Tone", "Hz", [1500.0, 6500.0, 12_000.0]),
    linear("width", "Width", "%", [0.0, 100.0, 100.0]),
    linear("mix", "Mix", "%", [0.0, 50.0, 100.0]),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "chorus",
    name: "Chorus",
    kind: Kind::Chorus,
    about: "Doubles the guitar with slightly detuned copies, from a gentle shimmer to a wide wash.",
    inspired_by: None,
    params: &PARAMS,
    create: |rate| Box::new(Chorus::new(rate)),
};

/// Centre delay of each tap in seconds.
const CENTERS: [f32; 2] = [0.0071, 0.0113];
/// Speed of each tap's LFO relative to the Rate control.
const RATIOS: [f32; 2] = [1.0, 0.618];
/// Largest delay excursion in seconds.
const MAX_SWING: f32 = 0.0045;
/// Peak detuning at full depth, as a frequency ratio minus one (24 cents).
const MAX_DETUNE: f32 = 0.014;
/// Keeps lows out of the wet path, where they would comb against the dry.
const LOW_CUT_HZ: f32 = 120.0;

#[derive(Debug)]
struct Chorus {
    sample_rate: f32,
    controls: Controls<{ PARAMS.len() }>,
    lfos: [Lfo; 2],
    lines: [DelayLine; 2],
    low_cut: Coefficients,
    high_cut: Coefficients,
    filters: [[Svf; 2]; 2],
    rate: f32,
    /// Peak excursion of each tap in samples.
    swing: [f32; 2],
    dry: f32,
    /// Gains of a channel's own wet signal and the opposite channel's.
    own: f32,
    cross: f32,
}

impl Chorus {
    fn new(sample_rate: f32) -> Self {
        let max_delay = (CENTERS[1] + MAX_SWING) * sample_rate;
        Self {
            sample_rate,
            controls: Controls::new(&PARAMS, sample_rate),
            lfos: Default::default(),
            lines: [DelayLine::new(max_delay), DelayLine::new(max_delay)],
            low_cut: Coefficients::high_pass(LOW_CUT_HZ, FRAC_1_SQRT_2, sample_rate),
            high_cut: Coefficients::default(),
            filters: Default::default(),
            rate: 0.0,
            swing: [0.0; 2],
            dry: 1.0,
            own: 0.0,
            cross: 0.0,
        }
    }

    fn update(&mut self, [rate, depth, tone, width, mix]: [f32; PARAMS.len()]) {
        self.rate = rate;
        // Detuning is excursion times LFO speed. Holding it constant keeps the
        // chorus from turning seasick as the rate goes up.
        self.swing = RATIOS.map(|ratio| {
            let swing = (MAX_DETUNE / (TAU * rate * ratio)).min(MAX_SWING);
            depth * 0.01 * swing * self.sample_rate
        });
        self.high_cut = Coefficients::low_pass(tone, FRAC_1_SQRT_2, self.sample_rate);
        let (dry, wet) = crossfade(mix * 0.01, 1.0);
        let cross = 1.0 - width * 0.01;
        self.dry = dry;
        // The two taps, and the two channels' wet signals, add as power.
        self.own = wet * FRAC_1_SQRT_2 / (1.0 + cross * cross).sqrt();
        self.cross = self.own * cross;
    }
}

impl Effect for Chorus {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap();
        self.lfos = Default::default();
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
            let mut offsets = [0.0; 2];
            for i in 0..2 {
                self.lfos[i].tick(self.rate * RATIOS[i], self.sample_rate);
                offsets[i] = self.lfos[i].sine(0.0) * self.swing[i];
            }
            let mut wet = [0.0; 2];
            for (channel, (x, direction)) in [(*l, 1.0), (*r, -1.0)].into_iter().enumerate() {
                let line = &mut self.lines[channel];
                line.push(x);
                let taps = line.read(CENTERS[0] * self.sample_rate + direction * offsets[0])
                    + line.read(CENTERS[1] * self.sample_rate + direction * offsets[1]);
                let [low, high] = &mut self.filters[channel];
                wet[channel] = high.tick(&self.high_cut, low.tick(&self.low_cut, taps));
            }
            *l = self.dry * *l + self.own * wet[0] + self.cross * wet[1];
            *r = self.dry * *r + self.own * wet[1] + self.cross * wet[0];
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::modulation::testing::{amplitude, build, guitar, run, sine};

    /// A fast, deep chorus must still only bend the pitch slightly: 24 cents at
    /// 1 kHz is 14 Hz, plus a few multiples of the 8 Hz rate.
    #[test]
    fn detuning_stays_small_at_high_rates() {
        let settings = [("rate", 8.0), ("depth", 100.0), ("mix", 100.0)];
        let (left, _) = run(&mut *build("chorus", &settings), &sine(1000.0, 144_000));
        let settled = &left[48_000..];
        let level = |hz: i32| amplitude(settled, hz as f32);
        assert!(level(992).max(level(1008)) > 0.1);
        for hz in (850..950).chain(1050..1150) {
            assert!(level(hz) < 0.01, "{hz} Hz: {}", level(hz));
        }
    }

    #[test]
    fn zero_width_is_mono_and_zero_mix_is_dry() {
        let input = &guitar()[..48_000];
        let (left, right) = run(&mut *build("chorus", &[("width", 0.0)]), input);
        assert!(left.iter().zip(&right).all(|(l, r)| (l - r).abs() < 1e-6));
        let (left, _) = run(&mut *build("chorus", &[("mix", 0.0)]), input);
        assert_eq!(left, input);
    }
}
