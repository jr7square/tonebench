//! Chorus after the Boss CE-2 of 1979.
//!
//! Treble is boosted by 15 dB, the signal goes through a 1024-stage bucket
//! brigade between two third-order low-pass filters, and at the output the
//! boost is taken back while untreated and delayed signal are added in equal
//! parts. A triangle oscillator bends the clock. Component values and the
//! filters' corners: electrosmash.com/posts/boss-ce2-analysis (read December
//! 2026), whose schematic the tests rebuild.
//!
//! The delay follows from the clock's timing parts: 47 pF charged through 150k
//! from a starting voltage that the oscillator moves, up to half the supply.
//! Stray capacitance, which is not published, would make it slightly longer.
//! The brigade's bend at high levels is set to the distortion that the
//! analysis quotes for the MN3007, 0.5 % at 0.78 V.
//!
//! Left out: the clipping of the op-amps, which have room for 4 V, and the
//! 100 pF capacitors that act above 30 kHz. The output was mono and so is this:
//! left and right are treated alike.

use crate::control::Controls;
use crate::drive::{VOLTS, knob};
use crate::lfo::Lfo;
use crate::{Descriptor, Effect, Kind, ParamSpec, Taper};

use super::bucket::{Brigade, Corner, INTERVAL, Link, Response, triangle};

static PARAMS: [ParamSpec; 2] = [
    // From 10k to the whole 110k at the integrator. Boss gives 3.5 Hz for the
    // fast end, the parts 3.56.
    ParamSpec {
        id: "rate",
        name: "Rate",
        unit: "Hz",
        min: 0.32,
        max: 3.56,
        default: 0.7,
        taper: Taper::Log,
    },
    knob("depth", "Depth", 5.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "regatta",
    name: "Regatta",
    kind: Kind::Chorus,
    about: "A second guitar sails along just behind the first, drifting closer and further away. \
            Warm, round and never too much.",
    inspired_by: Some("Boss CE-2 (1979)"),
    params: &PARAMS,
    create: |rate| Box::new(Regatta::new(rate)),
};

const STAGES: usize = 1024;
/// Level at which the brigade has lost 3 dB, from its published distortion.
pub(super) const MN3007_LIMIT: f64 = 5.5;

/// 47k with 10k and 6.8 nF across it: seconds of the shelf's two corners.
const SHELF: [f64; 2] = [57e3 * 6.8e-9, 10e3 * 6.8e-9];

/// Supply and threshold of the clock.
const SUPPLY: f64 = 9.0;
const HALF: f64 = 4.5;
/// 150k and 47 pF.
const CLOCK_SECONDS: f64 = 150e3 * 47e-12;
/// The integrator runs between the thresholds of a comparator that reaches
/// about 3.5 V either way, 33k against 47k.
const SWING: f64 = 3.5 * 33.0 / 47.0;
/// 220k and 10 nF between the depth control and the clock.
const SMOOTHING_SECONDS: f64 = 220e3 * 10e-9;

/// Makes the pedal as loud as the bypassed signal.
const MAKEUP: f64 = 0.99;

/// The filter on either side, around a transistor, with the 33 nF that lead to
/// it into some resistor.
fn band_pass(load: f64) -> Response {
    Response::chain(&[
        Link::Coupling(33e-9),
        Link::Load(load),
        Link::Series(10e3),
        Link::Ground(3.3e-9),
        Link::Series(10e3),
        Link::Output(8.2e-9),
        Link::Series(10e3),
        Link::Ground(470e-12),
    ])
}

/// Seconds in the buckets for an oscillator voltage around its middle.
fn delay(volts: f64) -> f64 {
    // An emitter follower, two equal resistors and a diode.
    let start = (HALF + volts - 0.6) / 2.0 - 0.5;
    let period = CLOCK_SECONDS * ((SUPPLY - start) / (SUPPLY - HALF)).ln();
    // The driver halves the frequency, and a sample moves two stages a cycle.
    STAGES as f64 * period
}

struct Regatta {
    rate: f32,
    controls: Controls<2, 2>,
    lfo: Lfo,
    volts: f64,
    smoothing: f64,
    boost: Corner,
    high_pass: Corner,
    brigade: Brigade,
    cut: Corner,
}

fn map([hz, depth]: [f32; 2]) -> [f32; 2] {
    [hz, depth / 10.0]
}

impl Regatta {
    fn new(rate: f32) -> Self {
        let block = f64::from(rate) / f64::from(INTERVAL);
        let [low, high] = SHELF;
        Self {
            rate,
            controls: Controls::new(&PARAMS, rate, map),
            lfo: Lfo::default(),
            volts: 0.0,
            smoothing: 1.0 - (-1.0 / (SMOOTHING_SECONDS * block)).exp(),
            boost: Corner::new([1.0, low], [1.0, high], rate),
            // Into 1M and 47k.
            high_pass: Corner::high_pass(33e-9 * 44.89e3, rate),
            brigade: Brigade::new(
                STAGES,
                &band_pass(100e3),
                &band_pass(330e3),
                MN3007_LIMIT,
                rate,
            ),
            cut: Corner::new([1.0, high], [1.0, low], rate),
        }
    }
}

impl Effect for Regatta {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap(map);
        self.lfo = Lfo::default();
        self.volts = 0.0;
        self.boost.reset();
        self.high_pass.reset();
        self.brigade.reset();
        self.cut.reset();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            let &[hz, depth] = self.controls.tick(map);
            if self.brigade.is_due() {
                self.lfo.tick(hz, self.rate / INTERVAL as f32);
                // Starts in the middle of the sweep.
                let goal = triangle(self.lfo.position() + 0.25) * SWING * f64::from(depth);
                self.volts += (goal - self.volts) * self.smoothing;
                self.brigade.set_delay(delay(self.volts));
            }
            let dry = [*l, *r].map(|x| f64::from(x * VOLTS));
            let delayed = self.brigade.tick(self.boost.tick(dry));
            let wet = self.cut.tick(self.high_pass.tick(delayed));
            let gain = MAKEUP / f64::from(VOLTS);
            *l = ((dry[0] + wet[0]) * gain) as f32;
            *r = ((dry[1] + wet[1]) * gain) as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit::{Circuit, Part};
    use crate::classic::testing::print_cost;
    use crate::measure::{
        alias_level, chord, db, effect, loudness, roughness_while_moving, run, sine, tone_level,
    };

    const RATE: f32 = 48_000.0;

    fn op_amp(minus: usize, out: usize) -> Part {
        Part::OpAmp {
            plus: 0,
            minus,
            out,
            bandwidth: 3e6,
            slew: 1e6,
            low: -4.0,
            high: 4.0,
        }
    }

    /// A low-pass filter from node `n` on, whose output is node `n + 4`.
    fn ladder(n: usize) -> Vec<Part> {
        vec![
            Part::Resistor(n, n + 1, 10e3),
            Part::Capacitor(n + 1, 0, 3.3e-9),
            Part::Resistor(n + 1, n + 2, 10e3),
            Part::Capacitor(n + 2, n + 4, 8.2e-9),
            Part::Resistor(n + 2, n + 3, 10e3),
            Part::Capacitor(n + 3, 0, 470e-12),
            // The transistor, as a perfect follower.
            Part::OpAmp {
                plus: n + 3,
                minus: n + 4,
                out: n + 4,
                bandwidth: 1e8,
                slew: 1e9,
                low: -9.0,
                high: 9.0,
            },
        ]
    }

    /// Gain of a circuit from its input to a node.
    fn gain(parts: &[Part], node: usize, hz: f32) -> f32 {
        let rate = 192_000.0;
        let input = sine(hz, 0.05, rate, 96_000);
        let output = Circuit::new(parts, f64::from(rate)).run(&input, node);
        tone_level(&output, hz, rate) / 0.05
    }

    #[test]
    fn the_delayed_signal_follows_the_schematic() {
        let mut before = vec![
            Part::Input(1),
            Part::Resistor(1, 2, 47e3),
            Part::Capacitor(1, 3, 6.8e-9),
            Part::Resistor(3, 2, 10e3),
            Part::Resistor(2, 4, 47e3),
            Part::Capacitor(2, 4, 100e-12),
            op_amp(2, 4),
            Part::Capacitor(4, 5, 33e-9),
            Part::Resistor(5, 0, 100e3),
        ];
        before.extend(ladder(5));
        let mut after = vec![
            Part::Input(1),
            Part::Capacitor(1, 2, 33e-9),
            Part::Resistor(2, 0, 330e3),
        ];
        after.extend(ladder(2));
        after.extend([
            Part::Capacitor(6, 7, 33e-9),
            Part::Resistor(7, 0, 1e6),
            Part::Resistor(7, 8, 47e3),
            Part::Resistor(8, 9, 47e3),
            Part::Capacitor(8, 9, 100e-12),
            Part::Capacitor(8, 10, 6.8e-9),
            Part::Resistor(10, 9, 10e3),
            op_amp(8, 9),
        ]);
        for hz in [
            60.0, 110.0, 250.0, 600.0, 1_300.0, 2_600.0, 4_200.0, 6_500.0,
        ] {
            let input = sine(hz, 0.01, RATE, 48_000);
            let output = run(&mut *effect("regatta", RATE, &[("depth", 0.0)]), &input);
            let wet: Vec<f32> = output
                .iter()
                .zip(&input)
                .map(|(y, x)| y / MAKEUP as f32 - x)
                .collect();
            let ours = db(tone_level(&wet, hz, RATE) / 0.01);
            let real = db(gain(&before, 9, hz) * gain(&after, 9, hz));
            println!("{hz} Hz: {ours:.2} for {real:.2} dB");
            assert!((ours - real).abs() < 0.4, "{hz} Hz: {ours} for {real} dB");
        }
    }

    #[test]
    fn delays_by_a_few_milliseconds() {
        let sweep = [-SWING, 0.0, SWING].map(|v| delay(v) * 1e3);
        println!("{sweep:?} ms");
        assert!((sweep[1] - 3.74).abs() < 0.03, "{sweep:?}");
        assert!(sweep[0] < 5.0 && sweep[2] > 2.3, "{sweep:?}");
    }

    #[test]
    fn behaves_well() {
        let strum = chord(0.3, RATE).repeat(4);
        let output = run(&mut *effect("regatta", RATE, &[]), &strum);
        let change = loudness(&output, RATE) - loudness(&strum, RATE);
        assert!(change.abs() < 0.5, "{change} dB");

        let silence = run(&mut *effect("regatta", RATE, &[]), &[0.0; 4800]);
        assert!(silence.iter().all(|x| x.abs() < 1e-7));

        let level = roughness_while_moving("regatta", 0.1);
        assert!(level < -80.0, "{level} dB");

        for rate in [44_100.0, 48_000.0, 96_000.0] {
            let input = sine(1318.5, 1.0, rate, 60_000);
            let output = run(&mut *effect("regatta", rate, &[("depth", 0.0)]), &input);
            let level = alias_level(&output, 1318.5, rate);
            assert!(level < -70.0, "{level} dB at {rate}");
        }
    }

    #[test]
    #[ignore = "a measurement"]
    fn cost() {
        print_cost("regatta", &[]);
    }
}
