//! Analog delay with modulation after the Electro-Harmonix Deluxe Memory Man, in
//! the version with two MN3005 chips.
//!
//! Schematic: New Sensor's drawing EC2000 "Deluxe Memory Man" of 1995,
//! music-electronics-forum.com/filedata/fetch?id=985053, read in December 2026.
//! It also gives the clock's period, 8 to 100 µs, which over 8192 buckets makes 33
//! to 410 ms. Level is the gain of the first op-amp, ahead of everything, dry
//! signal included. The next one adds the repeats and lifts the treble. Half of
//! an NE570 compresses that, five filters surround the two chips, the other half
//! expands and the last op-amp lowers the treble again.
//!
//! The oscillator is an integrator and a trigger, so its triangle's rate follows
//! from the parts: 4 x 120k x C, which is 0.95 Hz with the capacitor for chorus and
//! 4.4 Hz with that for vibrato. The original switches between the two; here the
//! knob also reaches what lies in between, so that it can follow the tempo.
//!
//! Assumed, because nothing is published: how much the modulation bends the
//! clock. It charges a 1N4001 that lies across the timing capacitor. With the
//! usual 15 pF of such a diode at 4 V that makes 1.3 %. Also assumed: the gains
//! set with the trimmers around the chips. Left out: the noise.

use super::analog::Analog;
use super::compander::{Averager, Bend, chip_loss, clip, distort};
use super::medium::{Head, Medium};
use super::{audio_taper, time};
use crate::control::Controls;
use crate::drive::{VOLTS, knob};
use crate::lfo::Lfo;
use crate::one_pole::OnePole;
use crate::oversample::Frame;
use crate::{Descriptor, Effect, Kind, ParamSpec, Taper};

/// Half the clock's period for each of 8192 buckets.
const RANGE: [f32; 2] = [32.8, 409.6];
const CHORUS_HZ: f32 = 0.947;
const VIBRATO_HZ: f32 = 4.433;
/// Largest share by which the clock's period changes, up and down.
const DEPTH: f32 = 0.013;

static PARAMS: [ParamSpec; 6] = [
    knob("level", "Level", 5.4),
    knob("blend", "Blend", 4.0),
    knob("feedback", "Feedback", 4.0),
    time("Delay", [RANGE[0], 375.0, RANGE[1]]),
    knob("depth", "Depth", 3.0),
    ParamSpec {
        id: "rate",
        name: "Chorus / Vibrato",
        unit: "Hz",
        min: CHORUS_HZ,
        max: VIBRATO_HZ,
        default: CHORUS_HZ,
        taper: Taper::Log,
    },
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "stillwater",
    name: "Stillwater",
    kind: Kind::Delay,
    about: "Lush, slightly blurred analog echoes that shimmer like a chorus or waver like a \
            vibrato. The preamp warms the dry sound too.",
    inspired_by: Some("Electro-Harmonix Deluxe Memory Man (1995)"),
    params: &PARAMS,
    create: |rate| Box::new(Stillwater::new(rate)),
};

/// How far the op-amps swing from the middle of 15 V. Assumed, 1.5 V short of it.
const SWING: f64 = 6.0;
/// Gain around the loop with Feedback all the way up. The schematic's own depends
/// on two trimmers. The pedal is known to run away near the end of the knob.
const RETURN: f32 = 1.5;

fn coefficients([level, blend, feedback, ms, depth, hz]: [f32; 6], rate: f32) -> [f32; 7] {
    [
        // 22k and a 1M pot over 100k.
        0.22 + 10.0 * audio_taper(level),
        blend / 10.0,
        RETURN * audio_taper(feedback).sqrt() * feedback / 10.0,
        1000.0 / (ms * rate),
        DEPTH * depth / 10.0,
        hz,
        // The two chips one after the other lose twice as much, but each has only
        // half of the buckets.
        chip_loss(4096.0, ms, rate),
    ]
}

struct Stillwater {
    rate: f32,
    controls: Controls<6, 7>,
    preamp: Bend,
    /// For the dry signal and for the repeats, where they meet.
    entry: [Analog; 2],
    compressor: Averager,
    before: [Analog; 2],
    chips: Medium,
    head: Head,
    loss: OnePole,
    lfo: Lfo,
    sweep: OnePole,
    sweep_coefficient: f32,
    after: [Analog; 4],
    expander: Averager,
    relief: Analog,
}

impl Stillwater {
    fn new(rate: f32) -> Self {
        // The dry signal comes through 100k beside 1.2 nF, the repeats through
        // 100k and 22 nF. A gain of two follows.
        let (a, b) = (100e3 * 1.2e-9, 100e3 * 22e-9);
        let bottom = [1.0, a + b + b, a * b, 0.0];
        let entry = [
            Analog::new([2.0, 2.0 * (a + b), 2.0 * a * b, 0.0], bottom, rate),
            Analog::new([0.0, 2.0 * b, 0.0, 0.0], bottom, rate),
        ];
        // 180k beside 150 pF and beside 330k with 120 pF, over 240k.
        let (r, c, near, far) = (180e3, 150e-12, 330e3 * 120e-12, 180e3 * 120e-12);
        let relief = Analog::new(
            [1.0, near, 0.0, 0.0],
            [1.0, near + far + r * c, near * r * c, 0.0],
            rate,
        );
        Self {
            rate,
            controls: Controls::new(&PARAMS, rate, |p| coefficients(p, rate)),
            preamp: Bend::new(rate, 40.0, clip(SWING)),
            entry,
            compressor: Averager::new(1e-6, rate),
            before: [
                // 24k beside 51k, 16k and twice 2.7 nF around a gain of two.
                Analog::resonant(3648.0, 1.01, rate),
                // 1k and 33 nF.
                Analog::low_pass(4823.0, rate),
            ],
            chips: Medium::new(RANGE[1] * rate / 1000.0 * (1.0 + 2.0 * DEPTH)),
            head: Head::default(),
            loss: OnePole::default(),
            lfo: Lfo::default(),
            sweep: OnePole::default(),
            // 7.5k and 2.2 µF.
            sweep_coefficient: OnePole::coefficient(9.6, rate),
            after: [
                // 16k and 2.7 nF twice, around a gain of 2.37.
                Analog::resonant(3684.0, 1.577, rate),
                // 470 ohms and 47 nF.
                Analog::low_pass(7205.0, rate),
                // 15k, 16k and 2.7 nF twice, around a gain of 1.38.
                Analog::resonant(3805.0, 0.614, rate),
                Analog::high_pass(8.0, rate),
            ],
            expander: Averager::new(1e-6, rate),
            relief,
        }
    }

    #[inline]
    fn frame(&mut self, input: Frame, values: [f32; 7]) -> Frame {
        let [level, blend, feedback, speed, depth, hz, loss] = values;
        self.lfo.tick(hz, self.rate);
        let position = self.lfo.position() as f32;
        let triangle = 1.0 - 4.0 * (position - 0.5).abs();
        let [sweep, _] = self.sweep.low(self.sweep_coefficient, [triangle; 2]);
        self.chips.advance(speed / (1.0 + depth * sweep));

        let out = self.chips.read(&mut self.head, 1.0);
        let mut wet = self.loss.low(loss, out);
        for filter in &mut self.after {
            wet = filter.tick(wet);
        }
        let wet = self.expander.expand(wet);

        let dry = self.preamp.tick(input.map(|x| x * level));
        let [direct, back] = &mut self.entry;
        let (new, old) = (direct.tick(dry), back.tick(wet.map(|x| x * feedback)));
        let mut into = self
            .compressor
            .compress(std::array::from_fn(|i| new[i] + old[i]));
        for filter in &mut self.before {
            into = filter.tick(into);
        }
        // Each chip adds its own distortion.
        self.chips.write(0.0, distort(distort(into)));
        let wet = self.relief.tick(wet);
        std::array::from_fn(|i| dry[i] + blend * (wet[i] - dry[i]))
    }
}

impl Effect for Stillwater {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        let rate = self.rate;
        self.controls.snap(|p| coefficients(p, rate));
        self.chips.clear();
        self.head = Head::default();
        self.loss = OnePole::default();
        self.sweep = OnePole::default();
        self.lfo = Lfo::default();
        self.preamp.reset();
        self.compressor.reset();
        self.expander.reset();
        let filters = self.entry.iter_mut().chain(&mut self.before);
        filters.chain(&mut self.after).for_each(Analog::reset);
        self.relief.reset();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let rate = self.rate;
        for (l, r) in left.iter_mut().zip(right) {
            let values = *self.controls.tick(|p| coefficients(p, rate));
            [*l, *r] = self
                .frame([*l * VOLTS, *r * VOLTS], values)
                .map(|y| y / VOLTS);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::classic::checks::{echo_response, echo_times, pitch_range};
    use crate::measure::{db, effect, run, sine, tone_level};

    const RATE: f32 = 48_000.0;

    #[test]
    fn repeats_come_on_time_over_the_whole_range() {
        for rate in [44_100.0, 96_000.0] {
            for ms in [32.8, 150.0, 409.6] {
                let settings = [
                    ("time", ms),
                    ("feedback", 6.0),
                    ("blend", 10.0),
                    ("depth", 0.0),
                ];
                for (n, late) in echo_times("stillwater", rate, &settings, ms, 2) {
                    assert!(late.abs() < 0.8 * n as f32, "{ms} ms: {late}");
                }
            }
        }
    }

    /// The filters are flat up to their corner at 3.7 kHz.
    #[test]
    fn repeats_lose_what_the_filters_take() {
        let settings = [
            ("time", 200.0),
            ("feedback", 0.0),
            ("blend", 10.0),
            ("depth", 0.0),
        ];
        let level = |hz: f32| echo_response("stillwater", &settings, 200.0, hz, 400.0);
        let levels = [150.0, 1500.0, 3000.0, 6000.0].map(level);
        println!("{levels:?}");
        assert!(levels[0].abs() < 1.5 && levels[1].abs() < 4.0);
        assert!(levels[3] < -30.0);
    }

    /// What comes out bends by the clock now against the clock when it went in, a
    /// delay ago.
    #[test]
    fn modulation_bends_the_pitch_as_calculated() {
        for hz in [super::CHORUS_HZ, super::VIBRATO_HZ] {
            let settings = [
                ("time", 400.0),
                ("rate", hz),
                ("depth", 10.0),
                ("blend", 10.0),
                ("feedback", 0.0),
            ];
            let turns = (hz * 0.4).fract();
            let expected = 1200.0 * (1.0 + 4.0 * turns.min(1.0 - turns) * super::DEPTH).log2();
            let [low, high] = pitch_range("stillwater", &settings);
            println!("{hz} Hz: {low:.1} to {high:.1} cents, {expected:.1} calculated");
            for cents in [-low, high] {
                assert!((cents / expected - 1.0).abs() < 0.1, "{hz} Hz: {cents}");
            }
        }
    }

    #[test]
    fn level_drives_the_preamp() {
        let third = |level: f32| {
            let settings = [("level", level), ("blend", 0.0)];
            let output = run(
                &mut *effect("stillwater", RATE, &settings),
                &sine(220.0, 0.4, RATE, 24_000),
            );
            db(tone_level(&output, 660.0, RATE) / tone_level(&output, 220.0, RATE))
        };
        assert!(third(4.5) < -60.0, "{}", third(4.5));
        assert!(third(9.0) > -25.0, "{}", third(9.0));
    }
}
