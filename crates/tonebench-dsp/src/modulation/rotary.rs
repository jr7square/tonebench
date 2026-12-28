//! Rotary speaker: a horn and a drum that turn in front of two microphones.
//!
//! After J. O. Smith, S. Serafin, J. Abel and D. Berners, "Doppler Simulation and
//! the Leslie", DAFx-02: each rotor is a delay for its Doppler shift, and a level
//! and a brightness that follow the way it faces. The horn is light and gets up
//! to speed quickly; the drum takes several times as long.
//!
//! The horn's voice follows the measurements in that paper (figures 7, 8 and 12), of
//! a model 600, which has the same horn as the other models: strongest from 1.4 to
//! 3 kHz, weak below 600 Hz, falling quickly above 4 kHz, and about 10 dB louder in
//! front than behind. By choice the top falls later and more gently here, since a
//! guitar has less of it to spare than an organ. Of the drum the paper only says that
//! its throb in level matters most.
//!
//! These cabinets cross over at 800 Hz, and the horn itself falls off below that, so
//! the slopes are steep: 24 dB per octave after Linkwitz and Riley (S. Linkwitz,
//! "Active Crossover Networks for Noncoincident Drivers", J. Audio Eng. Soc. 24(1),
//! 1976), whose halves are in phase everywhere and add up to a flat response. Once the
//! rotors turn, their distances differ, and the crossover dips a little at some angles.
//!
//! What leaves a rotor also reaches the microphone by way of the cabinet's walls, a
//! little later and from another side. As the rotor turns, one path gets shorter while
//! the other gets longer, so the notches between them wander. At the slow speed, where
//! there is hardly any Doppler shift, that is most of the swirl.
//!
//! The cabinets have two speeds, about 0.8 and 6.7 turns of the horn per second. Rate
//! covers both, all between, and a little more on either side.
//!
//! Left out: the distortion of the valve amplifier.
//! The latter needs oversampling to stay clean in the treble, and an overdrive in front
//! of the pedal does it with more control.

use std::f32::consts::FRAC_1_SQRT_2;

use super::delay::DelayLine;
use super::{Controls, OnePole, crossfade, flush, linear, log};
use crate::lfo::Lfo;
use crate::{Coefficients, Descriptor, Effect, Kind, ParamSpec, Svf};

const PARAMS: [ParamSpec; 6] = [
    log("rate", "Rate", "Hz", [0.5, 2.0, 8.0]),
    log("ramp", "Ramp", "s", [0.2, 1.0, 5.0]),
    linear("horn", "Horn", "%", [0.0, 50.0, 100.0]),
    linear("depth", "Depth", "%", [0.0, 85.0, 100.0]),
    linear("width", "Width", "%", [0.0, 70.0, 100.0]),
    linear("mix", "Mix", "%", [0.0, 100.0, 100.0]),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "rotary",
    name: "Rotary",
    kind: Kind::Tremolo,
    about: "The spinning speaker of a church organ. Keep Rate low for a gentle swirl, turn \
            it up for a fast shimmer, and Ramp sets how long it takes to get there.",
    inspired_by: None,
    params: &PARAMS,
    create: |rate| Box::new(Rotary::new(rate)),
};

const CROSSOVER_HZ: f32 = 800.0;
/// Above this the horn is a beam.
const BEAM_HZ: f32 = 2500.0;
/// How much more of the beam arrives from the front, and less from behind.
const BEAM: f32 = 0.5;
/// Where the horn is strongest, and by how much.
const PRESENCE_HZ: f32 = 2200.0;
const PRESENCE_DB: f32 = 3.0;
/// Where its treble ends.
const TOP_HZ: f32 = 6500.0;

struct Make {
    /// How fast it turns, relative to the control.
    gear: f32,
    /// Time to change speed, relative to the control.
    inertia: f32,
    /// Seconds that sound takes from the axis to the mouth.
    reach: f32,
    /// How much louder it is from the front, and quieter from behind.
    swell: f32,
    /// How much of it the walls send back.
    walls: f32,
}

const HORN: Make = Make {
    gear: 1.0,
    inertia: 1.0,
    reach: 0.000_55,
    swell: 0.62,
    walls: 1.0,
};
const DRUM: Make = Make {
    // Between those of the two speeds, 0.67 and 5.8 turns per second.
    gear: 0.85,
    inertia: 3.5,
    reach: 0.000_22,
    swell: 0.5,
    // More would leave a hole in the body of the sound, since the notches of such long
    // waves hardly move.
    walls: 0.3,
};

/// Paths by way of the cabinet's walls: how much later in seconds, seen from which
/// side in turns, and how loud. The walls are about a foot from the axis.
const WALLS: [(f32, f32, f32); 2] = [(0.001_3, 0.3, 0.45), (0.002_1, 0.8, 0.35)];

#[derive(Debug, Default)]
struct Rotor {
    lfo: Lfo,
    speed: f32,
}

impl Rotor {
    fn turn(&mut self, kind: &Make, rate: f32, share: f32, sample_rate: f32) {
        let target = kind.gear * rate;
        self.speed += share / kind.inertia * (target - self.speed);
        self.lfo.tick(self.speed, sample_rate);
    }
}

#[derive(Debug)]
struct Rotary {
    sample_rate: f32,
    controls: Controls<{ PARAMS.len() }>,
    horn: Rotor,
    drum: Rotor,
    lines: [[DelayLine; 2]; 2],
    /// Low-pass and high-pass, both used twice.
    crossover: [Coefficients; 2],
    beam: f32,
    split: [[Svf; 4]; 2],
    /// The horn's presence and its end of the treble.
    voice: [Coefficients; 2],
    voices: [[Svf; 2]; 2],
    beams: [OnePole; 2],
    /// Turns of the horn per second that were asked for.
    rate: f32,
    /// Share of the way to the new speed per sample.
    share: f32,
    /// Levels of drum and horn.
    levels: [f32; 2],
    depth: f32,
    /// What makes up for the power of the swell and the reflections.
    trims: [f32; 2],
    /// Where each microphone stands, in turns.
    places: [f32; 2],
    dry: f32,
    wet: f32,
}

impl Rotary {
    fn new(sample_rate: f32) -> Self {
        let line = || DelayLine::new((2.0 * HORN.reach + WALLS[1].0) * sample_rate + 4.0);
        let mut rotary = Self {
            sample_rate,
            controls: Controls::new(&PARAMS, sample_rate),
            horn: Rotor::default(),
            drum: Rotor::default(),
            lines: [[line(), line()], [line(), line()]],
            crossover: [
                Coefficients::low_pass(CROSSOVER_HZ, FRAC_1_SQRT_2, sample_rate),
                Coefficients::high_pass(CROSSOVER_HZ, FRAC_1_SQRT_2, sample_rate),
            ],
            beam: OnePole::coefficient(BEAM_HZ, sample_rate),
            split: Default::default(),
            voice: [
                Coefficients::bell(PRESENCE_HZ, 0.6, PRESENCE_DB, sample_rate),
                Coefficients::low_pass(TOP_HZ, 0.8, sample_rate),
            ],
            voices: Default::default(),
            beams: Default::default(),
            rate: 0.0,
            share: 0.0,
            levels: [1.0; 2],
            depth: 0.0,
            trims: [1.0; 2],
            places: [0.0; 2],
            dry: 0.0,
            wet: 1.0,
        };
        rotary.reset();
        rotary
    }

    fn update(&mut self, [rate, ramp, horn, depth, width, mix]: [f32; PARAMS.len()]) {
        self.rate = rate;
        // Nine tenths of the way in the time set.
        self.share = 2.3 / (ramp * self.sample_rate);
        let horn = horn * 0.01;
        // Unity in the middle.
        self.levels = [(2.0 * (1.0 - horn)).min(1.0), (2.0 * horn).min(1.0)];
        self.depth = depth * 0.01;
        let power: f32 = WALLS.iter().map(|(.., level)| level * level).sum();
        self.trims = [&DRUM, &HORN].map(|kind| {
            let walls = self.depth * kind.walls;
            let swell = self.depth * kind.swell;
            ((1.0 + walls * walls * power) * (1.0 + 0.5 * swell * swell))
                .sqrt()
                .recip()
        });
        // Opposite each other at most.
        let apart = width * 0.01 * 0.25;
        self.places = [0.5 - apart, 0.5 + apart];
        (self.dry, self.wet) = crossfade(mix * 0.01, 1.0);
    }
}

impl Effect for Rotary {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap();
        if let Some(values) = self.controls.tick() {
            self.update(values);
        }
        self.controls.changed = true;
        for (rotor, kind) in [(&mut self.horn, &HORN), (&mut self.drum, &DRUM)] {
            *rotor = Rotor {
                lfo: Lfo::default(),
                speed: kind.gear * self.rate,
            };
        }
        let lines = self.lines.as_flattened_mut();
        lines.iter_mut().for_each(DelayLine::clear);
        self.split = Default::default();
        self.voices = Default::default();
        self.beams = Default::default();
    }

    fn is_whole_on_the_left(&self) -> bool {
        true
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            if let Some(values) = self.controls.tick() {
                self.update(values);
            }
            let rate = self.sample_rate;
            self.horn.turn(&HORN, self.rate, self.share, rate);
            self.drum.turn(&DRUM, self.rate, self.share, rate);
            for (channel, x) in [l, r].into_iter().enumerate() {
                let [low, high] = &self.crossover;
                let [a, b, c, d] = &mut self.split[channel];
                let low = b.tick(low, a.tick(low, *x));
                let high = d.tick(high, c.tick(high, *x));
                let [presence, top] = &self.voice;
                let [a, b] = &mut self.voices[channel];
                let high = b.tick(top, a.tick(presence, high));
                let place = self.places[channel];
                let mut wet = 0.0;
                // The rotors turn in opposite directions.
                for (i, (band, rotor, kind, place)) in [
                    (low, &self.drum, &DRUM, 1.0 - place),
                    (high, &self.horn, &HORN, place),
                ]
                .into_iter()
                .enumerate()
                {
                    // One when it faces the microphone, minus one behind.
                    let facing = self.depth * rotor.lfo.sine(place);
                    let line = &mut self.lines[channel][i];
                    line.push(band);
                    // At rest both rotors are equally far away, or they would
                    // cancel each other around the crossover.
                    let y = line.read(1.0 + rate * (HORN.reach - kind.reach * facing));
                    let y = if i == 1 {
                        let dull = self.beams[channel].low_pass(self.beam, y);
                        dull + (y - dull) * (1.0 + BEAM * facing)
                    } else {
                        y
                    };
                    let mut sum = y * (1.0 + kind.swell * facing);
                    for (later, side, level) in WALLS {
                        let facing = self.depth * rotor.lfo.sine(place + side);
                        let path = HORN.reach + later - kind.reach * facing;
                        let y = line.read(1.0 + rate * path);
                        sum += self.depth * kind.walls * level * y * (1.0 + kind.swell * facing);
                    }
                    wet += self.levels[i] * self.trims[i] * sum;
                }
                *x = flush(self.dry * *x + self.wet * wet);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::modulation::testing::{RATE, build, index, mono, rms_db, run, sine};

    /// Turns per second of the horn, from how often the level of a high note
    /// passes its middle.
    fn turns(x: &[f32]) -> f32 {
        let levels: Vec<f32> = (x.chunks(480))
            .map(|x| x.iter().fold(0.0, |peak: f32, x| peak.max(x.abs())))
            .collect();
        let (low, high) =
            (levels.iter().skip(10)).fold((f32::MAX, 0.0_f32), |(a, b), x| (a.min(*x), b.max(*x)));
        let middle = 0.5 * (low + high);
        let rises = levels
            .windows(2)
            .filter(|x| x[0] < middle && x[1] >= middle);
        rises.count() as f32 * RATE / x.len() as f32
    }

    /// Mean power in dB of the left channel and of the mono sum, over ten seconds
    /// in which both rotors turn several times.
    fn mean(depth: f32, hz: f32) -> [f32; 2] {
        let mut fx = build("rotary", &[("depth", depth)]);
        let (left, right) = run(&mut *fx, &sine(hz, 528_000));
        [&left, &mono(&left, &right)].map(|x| rms_db(&x[48_000..]) + 3.01)
    }

    #[test]
    fn the_crossover_adds_no_hump() {
        // Without rotation the lows and the crossover come through unchanged.
        for hz in [60.0, 125.0, 250.0, 400.0, 500.0, 650.0, 800.0] {
            let [level, _] = mean(0.0, hz);
            assert!(level.abs() < 1.0, "{hz} Hz: {level} dB");
        }
        for hz in [125.0, 250.0, 500.0, 650.0, 800.0, 1000.0] {
            let [level, mono] = mean(70.0, hz);
            assert!((-2.0..1.0).contains(&level), "{hz} Hz: {level} dB");
            assert!(level - mono < 5.0, "{hz} Hz: {level} {mono} dB in mono");
        }
    }

    #[test]
    fn the_horn_has_presence_and_a_soft_top() {
        for depth in [0.0, 70.0] {
            let [body, presence, bright, top] =
                [400.0, 2500.0, 5000.0, 10_000.0].map(|hz| mean(depth, hz)[0]);
            assert!((2.0..5.0).contains(&(presence - body)), "{presence} dB");
            assert!((0.0..3.0).contains(&(bright - body)), "{bright} dB");
            assert!((-12.0..-5.0).contains(&(top - body)), "{top} dB");
        }
    }

    #[test]
    fn the_horn_winds_up_to_the_rate() {
        let note = sine(3000.0, 480_000);
        let mut fx = build("rotary", &[("rate", 0.8), ("ramp", 1.0), ("depth", 5.0)]);
        let slow = turns(&run(&mut *fx, &note).0);
        assert!((0.6..1.0).contains(&slow), "{slow}");
        fx.set_param(index("rotary", "rate"), 6.7);
        let first = turns(&run(&mut *fx, &note[..24_000]).0);
        let later = turns(&run(&mut *fx, &note).0);
        assert!(
            first < 6.0 && (6.2..7.0).contains(&later),
            "{first} {later}"
        );
    }
}
