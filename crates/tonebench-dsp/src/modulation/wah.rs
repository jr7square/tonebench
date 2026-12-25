//! Wah played by a position control, by picking dynamics, or both.
//!
//! The voice is a band-pass swept evenly in octaves, because that is what the
//! inductor circuit does. J. O. Smith measured a real pedal and fitted a resonance
//! with a zero at 0 Hz: 480 Hz at the heel, 860 Hz in the middle and 2.2 kHz at the
//! toe, narrower towards the heel, which gives the "oo" to "ah" change of vowel
//! ("Making Virtual Electric Guitars and Associated Effects Using Faust", section
//! "Digitizing the CryBaby"). M. Holters and U. Zölzer measured the same shape, with
//! 100 Hz about 30 dB below the peak ("Physical Modelling of a Wah-wah Effect Pedal",
//! DAFx-11). By choice, more bass is left here, about 20 dB below the peak, so that a
//! guitar on its own does not get thin. The filter is the trapezoidal one in `svf.rs`,
//! which stays stable while its cutoff moves.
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
/// What is left far below the resonance, relative to its peak.
const BASS: f32 = 0.1;
/// How much more the toe gets, in octaves of level. A guitar has less to give up
/// there, and a loud note should not come out quieter than a soft one.
const TOE_LIFT: f32 = 0.8;
/// Peak levels that leave the filter alone and move it all the way. Softly picked
/// notes of real guitars peak near -40 to -27 dB and hard ones at -15 to -1 dB,
/// depending on the pickups.
const FLOOR_DB: f32 = -34.0;
const CEILING_DB: f32 = -10.0;

#[derive(Debug)]
struct Wah {
    sample_rate: f32,
    controls: Controls<{ PARAMS.len() }>,
    held: f32,
    envelope: f32,
    /// Low-pass and high-pass of each channel.
    filters: [[Svf; 2]; 2],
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
            let low_pass = Coefficients::low_pass(hz, q, self.sample_rate);
            let high_pass = Coefficients::high_pass(hz, q, self.sample_rate);
            // A resonance this narrow would otherwise disappear in the mix.
            let level = 0.9 * q.sqrt() * (TOE_LIFT * position).exp2();
            for (x, [first, second]) in [l, r].into_iter().zip(&mut self.filters) {
                let low = first.tick(&low_pass, *x);
                let high = second.tick(&high_pass, *x);
                // What neither of the two lets through is the band between them.
                *x = level * (*x - high - (1.0 - BASS) * low);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modulation::testing::{RATE, amplitude, build, gain_db, guitar, rms_db, run, sine};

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

    /// The pedal is a band-pass: bass far below the resonance steps back at every
    /// position, but some of it stays.
    #[test]
    fn bass_steps_back_but_does_not_vanish() {
        for (position, center) in [(0.0, HEEL_HZ), (50.0, 935.0), (100.0, TOE_HZ)] {
            let bass = manual(position, 90.0);
            let below_peak = manual(position, center) - bass;
            assert!((16.5..24.0).contains(&below_peak), "{below_peak} dB");
            assert!((-14.0..-4.0).contains(&bass), "{bass} dB");
        }
    }

    /// At the defaults the same notes move the sound clearly between soft and hard
    /// picking, for weak and hot pickups, and stay about as loud as they are.
    #[test]
    fn defaults_answer_to_how_hard_a_guitar_is_picked() {
        let strings = guitar();
        let top = strings.iter().fold(0.0_f32, |m, x| m.max(x.abs()));
        // Mean frequency of the partials of the first string, whose period is 582
        // samples, and gain over all of them.
        let play = |peak: f32| {
            let input: Vec<f32> = strings.iter().map(|x| x * peak / top).collect();
            let (output, _) = run(&mut *build("wah", &[]), &input);
            let partials = (1..60).map(|i| i as f32 * RATE / 582.0);
            let (sum, all) = partials.fold((0.0, 0.0), |(sum, all), hz| {
                let power = amplitude(&output[..82 * 582], hz).powi(2);
                (sum + hz * power, all + power)
            });
            (sum / all, rms_db(&output) - rms_db(&input))
        };
        for (pickup, hard, sweep) in [("weak", -15.0, 250.0), ("hot", -4.0, 600.0)] {
            let level = |db: f32| 10.0_f32.powf(db / 20.0);
            let (dark, quiet) = play(level(hard - 24.0));
            let (bright, loud) = play(level(hard));
            println!("{pickup}: {dark} to {bright} Hz, {quiet} to {loud} dB");
            assert!(bright - dark > sweep, "{pickup}: {dark} {bright} Hz");
            assert!((loud - quiet).abs() < 5.0, "{pickup}: {quiet} {loud} dB");
        }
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
