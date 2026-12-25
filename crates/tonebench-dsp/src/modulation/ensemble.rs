//! Tri Chorus: three voices, a third of a cycle apart, left, centre and right.
//!
//! The idea of the string ensembles and rack choruses of the 1970s and 80s. As
//! the three detunings always add up to zero, the pitch as a whole stands still
//! while the sound keeps turning. A second, faster oscillator adds shimmer.

use std::f32::consts::{FRAC_1_SQRT_2, TAU};

use super::delay::DelayLine;
use super::{Controls, crossfade, linear, log};
use crate::lfo::Lfo;
use crate::{Coefficients, Descriptor, Effect, Kind, ParamSpec, Svf};

const PARAMS: [ParamSpec; 6] = [
    log("rate", "Rate", "Hz", [0.08, 0.45, 3.0]),
    linear("depth", "Depth", "%", [0.0, 55.0, 100.0]),
    linear("shimmer", "Shimmer", "%", [0.0, 20.0, 100.0]),
    log("tone", "Tone", "Hz", [1500.0, 8000.0, 14_000.0]),
    linear("width", "Width", "%", [0.0, 100.0, 100.0]),
    linear("mix", "Mix", "%", [0.0, 50.0, 100.0]),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "ensemble",
    name: "Tri Chorus",
    kind: Kind::Chorus,
    about: "Three choruses across the stereo field, lush without wobbling. Wonderful in \
            front of a long reverb.",
    inspired_by: None,
    params: &PARAMS,
    create: |rate| Box::new(Ensemble::new(rate)),
};

/// Middle delay of each voice in seconds.
const CENTERS: [f32; 3] = [0.0083, 0.0109, 0.0137];
const MAX_SWING: f32 = 0.0055;
/// Frequency ratios minus one at full depth and full shimmer.
const MAX_DETUNE: f32 = 0.011;
const MAX_SHIMMER: f32 = 0.006;
const SHIMMER_HZ: f32 = 5.7;
const LOW_CUT_HZ: f32 = 110.0;

#[derive(Debug)]
struct Ensemble {
    sample_rate: f32,
    controls: Controls<{ PARAMS.len() }>,
    slow: Lfo,
    fast: Lfo,
    lines: [DelayLine; 2],
    low_cut: Coefficients,
    high_cut: Coefficients,
    filters: [[Svf; 2]; 3],
    rate: f32,
    /// Excursions in samples.
    swing: f32,
    flicker: f32,
    dry: f32,
    /// Gains of the voice on a channel's own side, in the middle and opposite.
    own: f32,
    middle: f32,
    cross: f32,
}

impl Ensemble {
    fn new(sample_rate: f32) -> Self {
        let flicker = MAX_SHIMMER / (TAU * SHIMMER_HZ);
        let longest = (CENTERS[2] + MAX_SWING + flicker) * sample_rate + 2.0;
        Self {
            sample_rate,
            controls: Controls::new(&PARAMS, sample_rate),
            slow: Lfo::default(),
            fast: Lfo::default(),
            lines: [DelayLine::new(longest), DelayLine::new(longest)],
            low_cut: Coefficients::high_pass(LOW_CUT_HZ, FRAC_1_SQRT_2, sample_rate),
            high_cut: Coefficients::default(),
            filters: Default::default(),
            rate: 0.0,
            swing: 0.0,
            flicker: 0.0,
            dry: 1.0,
            own: 0.0,
            middle: 0.0,
            cross: 0.0,
        }
    }

    fn update(&mut self, [rate, depth, shimmer, tone, width, mix]: [f32; PARAMS.len()]) {
        self.rate = rate;
        let swing = (MAX_DETUNE / (TAU * rate)).min(MAX_SWING);
        self.swing = depth * 0.01 * swing * self.sample_rate;
        self.flicker = shimmer * 0.01 * MAX_SHIMMER / (TAU * SHIMMER_HZ) * self.sample_rate;
        self.high_cut = Coefficients::low_pass(tone, FRAC_1_SQRT_2, self.sample_rate);
        let (dry, wet) = crossfade(mix * 0.01, 1.0);
        let cross = 1.0 - width * 0.01;
        self.dry = dry;
        // The voices add as power.
        let middle = FRAC_1_SQRT_2;
        let scale = wet / (1.0 + middle * middle + cross * cross).sqrt();
        (self.own, self.middle, self.cross) = (scale, scale * middle, scale * cross);
    }
}

impl Effect for Ensemble {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap();
        self.slow = Lfo::default();
        self.fast = Lfo::default();
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.filters = Default::default();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            if let Some(values) = self.controls.tick() {
                self.update(values);
            }
            self.slow.tick(self.rate, self.sample_rate);
            self.fast.tick(SHIMMER_HZ, self.sample_rate);
            self.lines[0].push(*l);
            self.lines[1].push(*r);
            let mut voices = [0.0; 3];
            for (i, voice) in voices.iter_mut().enumerate() {
                let phase = i as f32 / 3.0;
                let delay = CENTERS[i] * self.sample_rate
                    + self.swing * self.slow.sine(phase)
                    + self.flicker * self.fast.sine(phase);
                let x = match i {
                    0 => self.lines[0].read(delay),
                    1 => 0.5 * (self.lines[0].read(delay) + self.lines[1].read(delay)),
                    _ => self.lines[1].read(delay),
                };
                let [low, high] = &mut self.filters[i];
                *voice = high.tick(&self.high_cut, low.tick(&self.low_cut, x));
            }
            let [a, middle, b] = voices;
            let middle = self.middle * middle;
            *l = self.dry * *l + self.own * a + middle + self.cross * b;
            *r = self.dry * *r + self.own * b + middle + self.cross * a;
        }
    }
}
