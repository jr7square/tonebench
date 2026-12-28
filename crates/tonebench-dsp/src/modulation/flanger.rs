//! Stereo flanger.
//!
//! The standard structure of DAFX section 2.6: a short modulated delay with
//! feedback, mixed with the dry signal. Positive feedback sharpens every
//! harmonic of the comb into a jet sweep; negative feedback sharpens only the
//! odd ones and sounds hollow. The delay sweeps evenly in octaves, so the comb
//! moves like a musical glide instead of rushing at the short end.
//!
//! Stability: the interpolator and the feedback filter never exceed unity gain
//! and feedback stays below one. A soft limit inside the loop, inaudible at
//! normal levels, bounds it unconditionally.

use super::delay::DelayLine;
use super::{Controls, OnePole, crossfade, flush, linear, log};
use crate::lfo::Lfo;
use crate::{Descriptor, Effect, Kind, ParamSpec};

const PARAMS: [ParamSpec; 6] = [
    log("rate", "Rate", "Hz", [0.05, 0.25, 5.0]),
    linear("depth", "Depth", "%", [0.0, 85.0, 100.0]),
    log("delay", "Delay", "ms", [0.5, 1.3, 6.0]),
    linear("feedback", "Feedback", "%", [-95.0, 65.0, 95.0]),
    linear("spread", "Spread", "deg", [0.0, 90.0, 180.0]),
    linear("mix", "Mix", "%", [0.0, 50.0, 100.0]),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "flanger",
    name: "Flanger",
    kind: Kind::Flanger,
    about: "A short moving delay fed back into itself, for jet sweeps and metallic colours.",
    inspired_by: None,
    params: &PARAMS,
    create: |rate| Box::new(Flanger::new(rate)),
};

/// Octaves either side of the set delay at full depth. The short end makes the jet:
/// an MXR flanger goes from 0.33 to 5.5 ms, four octaves in all.
const SWEEP_OCTAVES: f32 = 2.0;
/// The comb has a peak at DC, so feedback would boom without this.
const FEEDBACK_LOW_CUT_HZ: f32 = 120.0;
/// How long the delay takes to follow its knob. A quicker glide is shifted up in pitch
/// again on every round through the feedback, and chirps.
const GLIDE_SECONDS: f32 = 0.06;
/// Level the feedback signal cannot exceed, well above any normal resonance.
const FEEDBACK_CEILING: f32 = 16.0;

#[derive(Debug)]
struct Flanger {
    sample_rate: f32,
    controls: Controls<{ PARAMS.len() }>,
    lfo: Lfo,
    lines: [DelayLine; 2],
    filters: [OnePole; 2],
    low_cut: f32,
    rate: f32,
    octaves: f32,
    /// Centre delay in samples, and where the knob wants it.
    delay: f32,
    target: f32,
    glide: f32,
    feedback: f32,
    /// Right LFO lead in cycles.
    spread: f32,
    dry: f32,
    wet: f32,
    /// On its way to one, or to minus one with negative feedback: added upright, a loop
    /// that inverts would take back the very comb it makes.
    polarity: f32,
}

impl Flanger {
    fn new(sample_rate: f32) -> Self {
        let max_delay = PARAMS[2].max * 0.001 * sample_rate * SWEEP_OCTAVES.exp2();
        Self {
            sample_rate,
            controls: Controls::new(&PARAMS, sample_rate),
            lfo: Lfo::default(),
            lines: [DelayLine::new(max_delay), DelayLine::new(max_delay)],
            filters: Default::default(),
            low_cut: OnePole::coefficient(FEEDBACK_LOW_CUT_HZ, sample_rate),
            rate: 0.0,
            octaves: 0.0,
            delay: 0.0,
            target: 0.0,
            glide: 1.0 / (GLIDE_SECONDS * sample_rate),
            feedback: 0.0,
            spread: 0.0,
            dry: 1.0,
            wet: 0.0,
            polarity: 1.0,
        }
    }

    fn update(&mut self, [rate, depth, delay, feedback, spread, mix]: [f32; PARAMS.len()]) {
        self.rate = rate;
        self.octaves = depth * 0.01 * SWEEP_OCTAVES;
        self.target = delay * 0.001 * self.sample_rate;
        self.feedback = feedback * 0.01;
        self.spread = spread / 360.0;
        let wet_power = (1.0 - self.feedback * self.feedback).recip();
        (self.dry, self.wet) = crossfade(mix * 0.01, wet_power);
    }
}

impl Effect for Flanger {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap();
        if let Some(values) = self.controls.tick() {
            self.update(values);
        }
        self.controls.changed = true;
        self.delay = self.target;
        self.polarity = 1.0_f32.copysign(self.feedback);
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
            self.delay += self.glide * (self.target - self.delay);
            let sign = 1.0_f32.copysign(self.feedback);
            self.polarity += self.glide * (sign - self.polarity);
            self.lfo.tick(self.rate, self.sample_rate);
            for (((x, line), filter), offset) in [l, r]
                .into_iter()
                .zip(&mut self.lines)
                .zip(&mut self.filters)
                .zip([0.0, self.spread])
            {
                let delay = self.delay * (self.octaves * self.lfo.sine(offset)).exp2();
                // The newest sample in the line is already one sample old.
                let wet = line.read(delay - 1.0);
                let feedback = wet - filter.low_pass(self.low_cut, wet);
                line.push(flush(*x + self.feedback * soft_limit(feedback)));
                *x = self.dry * *x + self.polarity * self.wet * wet;
            }
        }
    }
}

#[inline]
fn soft_limit(x: f32) -> f32 {
    let ratio = x / FEEDBACK_CEILING;
    x / (1.0 + ratio * ratio).sqrt()
}

#[cfg(test)]
mod tests {
    use crate::modulation::testing::{RATE, build, gain_db, run, sine};

    /// A rising ramp comes out lower by exactly the delay, which reveals it.
    fn delays_ms(settings: &[(&str, f32)]) -> (Vec<f32>, Vec<f32>) {
        let ramp: Vec<f32> = (0..96_000).map(|n| n as f32).collect();
        let settings = [settings, &[("mix", 100.0), ("feedback", 0.0)]].concat();
        let (left, right) = run(&mut *build("flanger", &settings), &ramp);
        let delay = |out: Vec<f32>| {
            let samples = ramp.iter().zip(&out).skip(2000).map(|(x, y)| x - y);
            samples.map(|d| d * 1000.0 / RATE).collect()
        };
        (delay(left), delay(right))
    }

    #[test]
    fn sweep_range_and_rate_match_the_controls() {
        let (left, right) = delays_ms(&[
            ("delay", 2.0),
            ("depth", 100.0),
            ("rate", 2.0),
            ("spread", 180.0),
        ]);
        let min = left.iter().copied().fold(f32::MAX, f32::min);
        let max = left.iter().copied().fold(0.0, f32::max);
        assert!((min - 2.0 / 2.0_f32.exp2()).abs() < 0.005, "{min}");
        assert!((max - 2.0 * 2.0_f32.exp2()).abs() < 0.02, "{max}");
        let period = RATE as usize / 2;
        for (n, (l, r)) in left.iter().zip(&right).enumerate().skip(period) {
            assert!((l - left[n - period]).abs() < 0.01);
            // Opposite sides mirror each other around the set delay.
            assert!((l * r - 4.0).abs() < 0.02);
        }
    }

    #[test]
    fn feedback_polarity_selects_all_or_odd_harmonics() {
        let gain = |feedback, hz| {
            let settings = [("depth", 0.0), ("delay", 1.0), ("feedback", feedback)];
            gain_db(&mut *build("flanger", &settings), hz)
        };
        // With a 1 ms delay the comb peaks at 1, 2, ... kHz, notches between.
        for khz in [1000.0, 2000.0] {
            assert!(gain(85.0, khz) > gain(85.0, khz + 500.0) + 15.0);
            assert!(gain(-85.0, khz + 500.0) > gain(-85.0, khz) + 6.0);
        }
    }

    /// A tone sitting on the resonance is the worst case for the loop.
    #[test]
    fn resonance_is_bounded_even_when_overdriven() {
        for feedback in [-95.0, 95.0] {
            for hz in [500.0, 1000.0] {
                let settings = [
                    ("depth", 0.0),
                    ("delay", 1.0),
                    ("feedback", feedback),
                    ("mix", 100.0),
                ];
                let input: Vec<f32> = sine(hz, 96_000).iter().map(|x| x * 100.0).collect();
                let (left, _) = run(&mut *build("flanger", &settings), &input);
                assert!(left.iter().all(|x| x.abs() < 40.0));
            }
        }
    }
}
