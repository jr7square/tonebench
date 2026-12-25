//! Wah played by a position control, by picking dynamics, or both.
//!
//! The voice is a resonant low-pass, which is close to what the inductor and
//! capacitor of the classic circuit do, swept evenly in octaves. As in
//! measurements of that circuit (J. O. Smith, "Physical Audio Signal
//! Processing", section on the wah pedal) resonance narrows towards the heel,
//! giving the "oo" to "ah" change of vowel. The filter is the trapezoidal one
//! in `svf.rs`, which stays stable while its cutoff moves.
//!
//! The envelope is the smooth decoupled peak detector of D. Giannoulis, M.
//! Massberg and J. Reiss, "Digital Dynamic Range Compressor Design", J. Audio
//! Eng. Soc. 60(6), 2012, read in decibels so that a decaying note closes the
//! filter at a steady speed.

use super::{Controls, flush, linear, log};
use crate::{Coefficients, Descriptor, Effect, Kind, ParamSpec, Svf};

const PARAMS: [ParamSpec; 5] = [
    linear("position", "Position", "%", [0.0, 15.0, 100.0]),
    linear("envelope", "Envelope", "%", [-100.0, 65.0, 100.0]),
    linear("resonance", "Resonance", "%", [0.0, 50.0, 100.0]),
    log("attack", "Attack", "ms", [2.0, 10.0, 100.0]),
    log("release", "Release", "ms", [40.0, 200.0, 1000.0]),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "wah",
    name: "Wah",
    kind: Kind::Wah,
    about: "A resonant filter that sweeps by hand or follows how hard you play.",
    inspired_by: None,
    params: &PARAMS,
    create: |rate| Box::new(Wah::new(rate)),
};

const HEEL_HZ: f32 = 380.0;
const TOE_HZ: f32 = 2300.0;
/// Peak levels that leave the filter alone and move it all the way.
const FLOOR_DB: f32 = -45.0;
const CEILING_DB: f32 = -9.0;

#[derive(Debug)]
struct Wah {
    sample_rate: f32,
    controls: Controls<{ PARAMS.len() }>,
    held: f32,
    envelope: f32,
    filters: [Svf; 2],
    position: f32,
    amount: f32,
    resonance: f32,
    attack: f32,
    release: f32,
}

impl Wah {
    fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            controls: Controls::new(&PARAMS, sample_rate),
            held: 0.0,
            envelope: 0.0,
            filters: Default::default(),
            position: 0.0,
            amount: 0.0,
            resonance: 0.0,
            attack: 0.0,
            release: 0.0,
        }
    }

    fn update(&mut self, [position, envelope, resonance, attack, release]: [f32; PARAMS.len()]) {
        self.position = position * 0.01;
        self.amount = envelope * 0.01;
        self.resonance = resonance * 0.01;
        let decay = |ms: f32| (-1000.0 / (ms * self.sample_rate)).exp();
        self.attack = decay(attack);
        self.release = decay(release);
    }

    /// Follows the louder channel; returns how far open it asks the filter to be.
    #[inline]
    fn follow(&mut self, peak: f32) -> f32 {
        self.held = flush(peak.max(self.release * self.held));
        self.envelope = flush(self.held + self.attack * (self.envelope - self.held));
        let db = 20.0 * self.envelope.max(1e-6).log10();
        ((db - FLOOR_DB) / (CEILING_DB - FLOOR_DB)).clamp(0.0, 1.0)
    }
}

impl Effect for Wah {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap();
        self.held = 0.0;
        self.envelope = 0.0;
        self.filters = Default::default();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            if let Some(values) = self.controls.tick() {
                self.update(values);
            }
            let opening = self.follow(l.abs().max(r.abs()));
            let position = (self.position + self.amount * opening).clamp(0.0, 1.0);
            let hz = HEEL_HZ * (TOE_HZ / HEEL_HZ).powf(position);
            let q = 2.0 * (self.resonance * 2.0 + 1.0 - position).exp2();
            let coefficients = Coefficients::low_pass(hz, q, self.sample_rate);
            // A resonance this narrow would otherwise leap out of the mix.
            let level = 1.25 / q.sqrt();
            for (x, filter) in [l, r].into_iter().zip(&mut self.filters) {
                *x = level * filter.tick(&coefficients, *x);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modulation::testing::{RATE, amplitude, build, gain_db, run, sine};

    /// Gain at `hz` with the pedal at `position` and no envelope.
    fn manual(position: f32, hz: f32) -> f32 {
        let settings = [("position", position), ("envelope", 0.0)];
        gain_db(&mut *build("wah", &settings), hz)
    }

    #[test]
    fn position_sweeps_the_resonance_from_heel_to_toe() {
        for (position, center) in [(0.0, HEEL_HZ), (100.0, TOE_HZ)] {
            let peak = manual(position, center);
            assert!(peak > manual(position, center * 0.5) + 6.0);
            assert!(peak > manual(position, center * 1.5) + 6.0);
        }
    }

    #[test]
    fn envelope_opens_for_loud_notes_and_closes_again() {
        let mut fx = build("wah", &[("position", 0.0), ("envelope", 100.0)]);
        // Brightness is the level of a high partial relative to the input.
        let mut brightness = |level: f32| {
            let input: Vec<f32> = sine(2000.0, 48_000).iter().map(|x| x * level).collect();
            let (left, _) = run(&mut *fx, &input);
            20.0 * (amplitude(&left[43_200..], 2000.0) / level).log10()
        };
        let quiet = brightness(0.003);
        let loud = brightness(0.5);
        let quiet_again = brightness(0.003);
        assert!(loud > quiet + 25.0, "{quiet} {loud}");
        assert!((quiet_again - quiet).abs() < 1.0);
    }

    #[test]
    fn attack_and_release_take_the_set_time() {
        let mut wah = Wah::new(RATE);
        wah.set_param(3, 10.0);
        wah.set_param(4, 200.0);
        wah.reset();
        run(&mut wah, &vec![0.5; 480]);
        assert!((wah.envelope / 0.5 - 0.632).abs() < 0.01);
        run(&mut wah, &vec![0.5; 9600]);
        run(&mut wah, &vec![0.0; 9600]);
        // One release time later, plus the lag of the attack smoothing.
        assert!(
            (wah.envelope / 0.5 - 0.387).abs() < 0.01,
            "{}",
            wah.envelope
        );
    }
}
