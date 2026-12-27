//! Six-stage phaser with feedback.
//!
//! Six equal first-order all-passes mixed with the dry signal give three
//! notches, at 0.27, 1 and 3.7 times the sweep frequency (J. O. Smith, "An
//! All-Pass Approach to Digital Phasing and Flanging", ICMC 1984; DAFX,
//! section 2.4). The sweep is a sine in octaves, so the notches spend equal
//! time per octave around the centre rather than crowding the treble.
//!
//! The stages use the power-normalised form of A. H. Gray and J. D. Markel, "A
//! Normalized Digital Filter Structure" (IEEE Trans. ASSP, 1975): each is a
//! rotation of its input and state, so it stores and returns energy but cannot
//! create any, however fast it is swept. Feedback below one is therefore
//! always stable. The loop is solved without a unit delay, so its tuning does
//! not depend on the sample rate.

use std::f32::consts::PI;

use super::{Controls, OnePole, crossfade, flush, linear, log};
use crate::lfo::Lfo;
use crate::{Descriptor, Effect, Kind, ParamSpec};

const PARAMS: [ParamSpec; 6] = [
    log("rate", "Rate", "Hz", [0.05, 0.45, 8.0]),
    linear("depth", "Depth", "%", [0.0, 75.0, 100.0]),
    log("center", "Center", "Hz", [200.0, 700.0, 3000.0]),
    linear("feedback", "Feedback", "%", [0.0, 60.0, 90.0]),
    linear("spread", "Spread", "deg", [0.0, 60.0, 180.0]),
    linear("mix", "Mix", "%", [0.0, 50.0, 100.0]),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "phaser",
    name: "Phaser",
    kind: Kind::Phaser,
    about: "Sweeping notches with control over their centre, depth and feedback.",
    inspired_by: None,
    params: &PARAMS,
    create: |rate| Box::new(Phaser::new(rate)),
};

const STAGES: usize = 6;
/// Octaves either side of the centre at full depth.
const SWEEP_OCTAVES: f32 = 2.0;
/// The all-passes are in phase at DC, so feedback would boom without this.
const FEEDBACK_LOW_CUT_HZ: f32 = 150.0;

#[derive(Clone, Copy, Debug, Default)]
struct Channel {
    stages: [f32; STAGES],
    low_cut: OnePole,
}

impl Channel {
    /// Returns the wet signal. It is the exact negative of `x` at the notches,
    /// whatever the feedback, so an equal mix always cancels fully.
    #[inline]
    fn tick(&mut self, x: f32, hz: f32, feedback: f32, low_cut: f32, sample_rate: f32) -> f32 {
        // (tan - 1) / (tan + 1), with the fractions merged.
        let (n, d) = tan_ratio(PI * hz / sample_rate);
        let c = (n - d) / (n + d);
        let k = (1.0 - c * c).sqrt();

        // Each stage's output is `gain * input + stored`. Solve the loop for
        // the input from the last one, then every stage is known at once.
        let mut stored = [0.0; STAGES + 1];
        for (i, s) in self.stages.iter().enumerate() {
            stored[i + 1] = c * stored[i] + k * s;
        }
        let loop_gain = feedback * (1.0 - low_cut);
        let c2 = c * c;
        let c4 = c2 * c2;
        let input =
            (x + loop_gain * (stored[STAGES] - self.low_cut.state)) / (1.0 - loop_gain * c4 * c2);

        let gains = [1.0, c, c2, c2 * c, c4, c4 * c];
        for i in 0..STAGES {
            let stage_input = gains[i] * input + stored[i];
            self.stages[i] = flush(k * stage_input - c * self.stages[i]);
        }
        let y = c4 * c2 * input + stored[STAGES];
        self.low_cut.low_pass(low_cut, y);
        input + y - x
    }
}

/// Numerator and denominator of a Padé approximation of `tan`, within 0.01 %
/// for the range the sweep can reach.
#[inline]
fn tan_ratio(x: f32) -> (f32, f32) {
    let square = x * x;
    (
        x * (105.0 - 10.0 * square),
        105.0 - square * (45.0 - square),
    )
}

#[derive(Debug)]
struct Phaser {
    sample_rate: f32,
    controls: Controls<{ PARAMS.len() }>,
    lfo: Lfo,
    channels: [Channel; 2],
    low_cut: f32,
    rate: f32,
    octaves: f32,
    center: f32,
    feedback: f32,
    /// Right LFO lead in cycles.
    spread: f32,
    dry: f32,
    wet: f32,
}

impl Phaser {
    fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            controls: Controls::new(&PARAMS, sample_rate),
            lfo: Lfo::default(),
            channels: Default::default(),
            low_cut: OnePole::coefficient(FEEDBACK_LOW_CUT_HZ, sample_rate),
            rate: 0.0,
            octaves: 0.0,
            center: 0.0,
            feedback: 0.0,
            spread: 0.0,
            dry: 1.0,
            wet: 0.0,
        }
    }

    fn update(&mut self, [rate, depth, center, feedback, spread, mix]: [f32; PARAMS.len()]) {
        self.rate = rate;
        self.octaves = depth * 0.01 * SWEEP_OCTAVES;
        self.center = center;
        self.feedback = feedback * 0.01;
        self.spread = spread / 360.0;
        let wet_power = (1.0 + self.feedback) / (1.0 - self.feedback);
        (self.dry, self.wet) = crossfade(mix * 0.01, wet_power);
    }
}

impl Effect for Phaser {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap();
        self.lfo = Lfo::default();
        self.channels = Default::default();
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
            for ((x, channel), offset) in [l, r]
                .into_iter()
                .zip(&mut self.channels)
                .zip([0.0, self.spread])
            {
                let hz = self.center * (self.octaves * self.lfo.sine(offset)).exp2();
                let wet = channel.tick(*x, hz, self.feedback, self.low_cut, self.sample_rate);
                *x = self.dry * *x + self.wet * wet;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modulation::testing::{RATE, build, gain_db, rms_db, run, sine};

    /// Frequency where each stage's phase shift is `degrees`.
    fn at_phase(center: f32, degrees: f32) -> f32 {
        let warped = (PI * center / RATE).tan() * (degrees.to_radians() / 2.0).tan();
        warped.atan() * RATE / PI
    }

    #[test]
    fn notches_are_deep_and_in_place_with_and_without_feedback() {
        for feedback in [0.0, 80.0] {
            let gain = |hz| {
                let settings = [("depth", 0.0), ("center", 800.0), ("feedback", feedback)];
                gain_db(&mut *build("phaser", &settings), hz)
            };
            for degrees in [30.0, 90.0, 150.0] {
                let notch = gain(at_phase(800.0, degrees));
                assert!(notch < -40.0, "{degrees}: {notch} dB");
            }
            // Between the notches, feedback adds resonance: less at the lower
            // peak, where its low cut already acts. Values from the analytic
            // response.
            for (degrees, resonant) in [(60.0, 4.8), (120.0, 8.9)] {
                let peak = gain(at_phase(800.0, degrees));
                let expected = if feedback > 0.0 { resonant } else { 3.0 };
                assert!((peak - expected).abs() < 0.2, "{degrees}: {peak} dB");
            }
        }
    }

    /// The top notch must reach the end of its range once a cycle, not beyond.
    #[test]
    fn sweep_covers_two_octaves_each_way() {
        let quietest = |hz: f32| {
            let settings = [
                ("depth", 100.0),
                ("center", 500.0),
                ("rate", 1.0),
                ("feedback", 0.0),
            ];
            let (left, _) = run(&mut *build("phaser", &settings), &sine(hz, 96_000));
            left[4800..].chunks(96).map(rms_db).fold(0.0, f32::min)
        };
        let top = at_phase(500.0 * 2.0_f32.exp2(), 150.0);
        assert!(quietest(top * 0.97) < -30.0);
        assert!(quietest(top * 1.12) > -30.0);
    }

    #[test]
    fn tangent_is_accurate_up_to_the_highest_sweep() {
        let highest = PI * PARAMS[2].max * SWEEP_OCTAVES.exp2() / 44_100.0;
        for i in 1..=100 {
            let x = highest * i as f32 / 100.0;
            let (n, d) = tan_ratio(x);
            assert!((n / d / x.tan() - 1.0).abs() < 1e-4);
        }
    }
}
