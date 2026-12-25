//! Noise gate.
//!
//! The detector follows peaks and lets go slowly enough to bridge the gaps
//! between cycles of a low string. Opening and closing use different
//! thresholds, and closing also waits for the hold time, so a note decaying
//! through the threshold closes the gate once. The release falls evenly in
//! decibels, as a string does. Both channels share one gain.

use super::{approach, db, ms};
use crate::control::Controls;
use crate::one_pole::OnePole;
use crate::{Descriptor, Effect, Kind, ParamSpec, db_to_gain};

static PARAMS: [ParamSpec; 5] = [
    db("threshold", "Threshold", -80.0, -20.0, -55.0),
    db("hysteresis", "Hysteresis", 0.0, 20.0, 6.0),
    ms("hold", "Hold", 5.0, 500.0, 50.0),
    ms("release", "Release", 10.0, 2000.0, 180.0),
    db("range", "Range", 10.0, 90.0, 80.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "gate",
    name: "Noise Gate",
    kind: Kind::Gate,
    about: "Closes when you stop playing, so that high gain stays quiet between riffs.",
    inspired_by: None,
    params: &PARAMS,
    create: |rate| Box::new(Gate::new(rate)),
};

/// Fast enough to keep the pick, slow enough not to click.
const ATTACK_MS: f32 = 0.3;
const DETECTOR_RELEASE_MS: f32 = 20.0;
/// Keeps handling noise and most of the mains hum out of the detector.
const DETECTOR_HIGH_PASS_HZ: f32 = 70.0;

struct Gate {
    rate: f32,
    controls: Controls<5, 5>,
    high_pass: OnePole,
    high_pass_coefficient: f32,
    envelope: f32,
    envelope_fall: f32,
    /// Samples since the envelope was last above the closing threshold.
    quiet: f32,
    open: bool,
    gain: f32,
    attack: f32,
}

impl Gate {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            controls: Controls::new(&PARAMS, rate, |p| coefficients(p, rate)),
            high_pass: OnePole::default(),
            high_pass_coefficient: OnePole::coefficient(DETECTOR_HIGH_PASS_HZ, rate),
            envelope: 0.0,
            envelope_fall: 1.0 - approach(DETECTOR_RELEASE_MS, rate),
            quiet: 0.0,
            open: false,
            gain: 0.0,
            attack: approach(ATTACK_MS, rate),
        }
    }
}

fn coefficients([threshold, hysteresis, hold, release, range]: [f32; 5], rate: f32) -> [f32; 5] {
    [
        db_to_gain(threshold),
        db_to_gain(threshold - hysteresis),
        hold * 0.001 * rate,
        db_to_gain(-range / (release * 0.001 * rate)),
        db_to_gain(-range),
    ]
}

impl Effect for Gate {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        let rate = self.rate;
        self.controls.snap(|p| coefficients(p, rate));
        self.high_pass = OnePole::default();
        self.envelope = 0.0;
        self.quiet = 0.0;
        self.open = false;
        self.gain = 0.0;
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let rate = self.rate;
        for (l, r) in left.iter_mut().zip(right) {
            let &[opens, closes, hold, fall, floor] = self.controls.tick(|p| coefficients(p, rate));
            let [a, b] = self.high_pass.high(self.high_pass_coefficient, [*l, *r]);
            // The lower limit keeps the decay away from slow denormals.
            self.envelope = (self.envelope * self.envelope_fall)
                .max(a.abs())
                .max(b.abs())
                .max(1e-12);

            if self.envelope >= closes {
                self.quiet = 0.0;
            } else {
                self.quiet += 1.0;
            }
            if self.envelope >= opens {
                self.open = true;
            } else if self.quiet > hold {
                self.open = false;
            }

            if self.open {
                self.gain += (1.0 - self.gain) * self.attack;
            } else {
                self.gain = (self.gain * fall).max(floor);
            }
            *l *= self.gain;
            *r *= self.gain;
        }
    }
}
