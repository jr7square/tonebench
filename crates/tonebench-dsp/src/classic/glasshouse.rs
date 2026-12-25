//! Flanger after the Electro-Harmonix Electric Mistress of 1977, version 2.
//!
//! The signal is boosted by up to 21 dB in the treble and delayed by a single
//! SAD1024 bucket brigade. Straight and delayed signal meet in a network of
//! resistors and capacitors that takes the boost back, and a part of the
//! delayed one is fed back into the input. A triangle oscillator moves the
//! clock. The Filter Matrix switch stops it, so that Range picks one place of
//! the sweep to stay at.
//!
//! Schematic and measurements: Ralf Metzger's pages on the Mistress,
//! metzgerralf.de/elekt/stomp/mistress (electric-mistress-v2.shtml, how.shtml
//! and measure.shtml, read December 2026). The sweep's delay is his measured
//! curve, and the oscillator's speed follows from the parts and agrees with the
//! 0.067 Hz he found at the slow end. His sweeps of the comb's response settle
//! what the schematic leaves open: how much treble the brigade loses (a corner
//! near 5.8 kHz), and where the feedback trimmer sits.
//!
//! Assumed: both halves of the brigade, which run side by side, take the same
//! samples, 256 at a time, and it bends by 1.5 %, the most in its data as
//! quoted by Metzger, at 1 V. Left out: clipping of the op-amp, and the
//! original's loss of level, which the later versions put right too. The
//! original inverts the signal and this does not. Its output is mono and so is
//! this.

use crate::control::Controls;
use crate::drive::{VOLTS, knob};
use crate::lfo::Lfo;
use crate::{Descriptor, Effect, Kind, ParamSpec, Taper};

use super::bucket::{Brigade, Corner, INTERVAL, Link, Response, triangle};
use super::parts::{Coupling, Pair};

static PARAMS: [ParamSpec; 4] = [
    // From 7.7k to 1M more at an integrator of 2.25 uF.
    ParamSpec {
        id: "rate",
        name: "Rate",
        unit: "Hz",
        min: 0.069,
        max: 9.0,
        default: 0.2,
        taper: Taper::Log,
    },
    knob("range", "Range", 7.0),
    knob("color", "Color", 5.0),
    ParamSpec {
        id: "filter_matrix",
        name: "Filter Matrix",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        taper: Taper::Linear,
    },
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "glasshouse",
    name: "Glasshouse",
    kind: Kind::Flanger,
    about: "Slow, glassy sweeps that ring like light on panes. The switch stops the sweep and \
            leaves a chiming filter.",
    inspired_by: Some("Electro-Harmonix Electric Mistress (1977)"),
    params: &PARAMS,
    create: |rate| Box::new(Glasshouse::new(rate)),
};

const STAGES: usize = 512;
/// Level at which the brigade has lost 3 dB.
const LIMIT: f64 = 4.1;

/// Input stage: 470 ohms and 4.7k, with 47 nF across the latter, into 6.8k.
const INPUT: f64 = 470.0;
const BRIDGED: f64 = 4.7e3;
const LIFT_SECONDS: f64 = BRIDGED * 47e-9;
const FEEDBACK: f64 = 6.8e3;
/// 5.6k and 100k at the very input.
const INPUT_GAIN: f64 = 100.0 / 105.6;

/// From the delayed signal to the Color control: 7.5k with the 100k trimmer
/// across it.
const TRIMMER: f64 = 7.5e3;

/// The brigade's treble loss, from the measured depth of the notches.
const LOSS_HZ: f64 = 5.8e3;

/// Makes the pedal as loud as the bypassed signal.
const MAKEUP: f64 = 1.95;

/// Voltages of the oscillator's turning points.
const LFO_LOW: f64 = 0.4;
const LFO_HIGH: f64 = 10.6;
/// The end of the Range control sits at this voltage behind 4.7k.
const FOOT: f64 = 0.07;
const SUPPLY: f64 = 12.0;

/// Milliseconds of delay at each volt from the Range control, as measured.
const DELAYS: [f64; 12] = [
    0.6, 1.7, 2.9, 4.1, 5.3, 6.4, 7.5, 8.5, 9.5, 10.35, 10.85, 11.1,
];

fn delay(volts: f64) -> f64 {
    let place = volts.clamp(0.0, 10.99);
    let i = place as usize;
    1e-3 * (DELAYS[i] + (DELAYS[i + 1] - DELAYS[i]) * place.fract())
}

/// Voltage at the Range control, for the oscillator's or the switch's.
fn range(top: f64, knob: f64) -> f64 {
    FOOT + (top - FOOT) * (4.7 + 10.0 * knob) / 104.7
}

/// Voltage at the top of the Range control with 39k from the supply.
const STILL: f64 = FOOT + (SUPPLY - FOOT) * 104.7 / 143.7;

/// The network after the brigade. Its three nodes are the delayed signal
/// behind 47 nF, the top of the Color control, and the output.
#[derive(Clone, Copy, Debug)]
struct Network {
    delayed: Coupling,
    straight: Coupling,
    color_shunt: Coupling,
    output_shunt: Coupling,
    inverse: [[f64; 3]; 3],
}

impl Network {
    fn new(rate: f32) -> Self {
        // One ohm stands for the brigade's own.
        let delayed = Coupling::new(47e-9, 1.0, rate);
        let straight = Coupling::new(47e-9, 13e3, rate);
        let shunt = Coupling::new(47e-9, 470.0, rate);
        let (color, output) = (1.0 / TRIMMER, 1.0 / 10e3);
        let matrix = [
            [delayed.y + color + output, -color, -output],
            [-color, color + 1.0 / 10e3 + shunt.y, 0.0],
            [-output, 0.0, output + straight.y + shunt.y],
        ];
        Self {
            delayed,
            straight,
            color_shunt: shunt,
            output_shunt: shunt,
            inverse: invert(matrix),
        }
    }

    /// Currents into the three nodes from outside and from the past.
    #[inline(always)]
    fn currents(&self, delayed: Pair, straight: Pair) -> [Pair; 3] {
        [
            (delayed - self.delayed.e) * self.delayed.y,
            self.color_shunt.e * self.color_shunt.y,
            (straight - self.straight.e) * self.straight.y
                + self.output_shunt.e * self.output_shunt.y,
        ]
    }

    /// Voltage at the Color control, without ending the time step.
    #[inline(always)]
    fn color(&self, delayed: Pair, straight: Pair) -> Pair {
        let currents = self.currents(delayed, straight);
        let row = self.inverse[1];
        currents[0] * row[0] + currents[1] * row[1] + currents[2] * row[2]
    }

    /// Voltages at the Color control and at the output.
    #[inline(always)]
    fn tick(&mut self, delayed: Pair, straight: Pair) -> [Pair; 2] {
        let currents = self.currents(delayed, straight);
        let [behind, color, output] = self
            .inverse
            .map(|row| currents[0] * row[0] + currents[1] * row[1] + currents[2] * row[2]);
        self.delayed.voltage(delayed - behind);
        self.straight.voltage(straight - output);
        self.color_shunt.voltage(color);
        self.output_shunt.voltage(output);
        for part in self.parts() {
            part.flush();
        }
        [color, output]
    }

    fn parts(&mut self) -> [&mut Coupling; 4] {
        [
            &mut self.delayed,
            &mut self.straight,
            &mut self.color_shunt,
            &mut self.output_shunt,
        ]
    }
}

/// Inverse of a symmetrical matrix.
fn invert(m: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let cofactor = |r: usize, c: usize| {
        let (r1, r2, c1, c2) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
        m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1]
    };
    let determinant: f64 = (0..3).map(|c| m[0][c] * cofactor(0, c)).sum();
    std::array::from_fn(|r| std::array::from_fn(|c| cofactor(r, c) / determinant))
}

struct Glasshouse {
    rate: f32,
    controls: Controls<4, 4>,
    lfo: Lfo,
    input: Corner,
    /// Gains of the first stage for its two inputs.
    lift: Corner,
    lift_feedback: Corner,
    /// 4.7 nF into 100k behind the Color control.
    color: Corner,
    brigade: Brigade,
    network: Network,
    /// The signal between the two halves of the pedal, one frame ago.
    lifted: [f64; 2],
}

fn map([hz, range, color, still]: [f32; 4]) -> [f32; 4] {
    [hz, range, color / 10.0, still]
}

impl Glasshouse {
    fn new(rate: f32) -> Self {
        let below = [INPUT + BRIDGED, INPUT * LIFT_SECONDS];
        let entry = Response::chain(&[
            // The op-amp's megahertz over its gain in the treble.
            Link::Series(1e3),
            Link::Ground(2.4e-9),
        ]);
        let loss = Response::chain(&[
            Link::Series(1e3),
            Link::Ground(1.0 / (std::f64::consts::TAU * LOSS_HZ * 1e3)),
        ]);
        Self {
            rate,
            controls: Controls::new(&PARAMS, rate, map),
            lfo: Lfo::default(),
            input: Corner::high_pass(0.1e-6 * 105.6e3, rate),
            lift: Corner::new([FEEDBACK, FEEDBACK * LIFT_SECONDS], below, rate),
            lift_feedback: Corner::new(
                [below[0] + FEEDBACK, below[1] + FEEDBACK * LIFT_SECONDS],
                below,
                rate,
            ),
            color: Corner::high_pass(4.7e-9 * 100e3, rate),
            brigade: Brigade::new(
                STAGES,
                &entry,
                &loss.then(&Response::guard(20e3)),
                LIMIT,
                rate,
            ),
            network: Network::new(rate),
            lifted: [0.0; 2],
        }
    }

    /// One frame in volts.
    #[inline(always)]
    fn frame(&mut self, input: [f64; 2], color: f64) -> [f64; 2] {
        let delayed = self.brigade.output();
        let input = self.lift.tick(self.input.tick(input));
        // What returns comes from the brigade. The straight signal hardly gets
        // back here, so its last value will do.
        let top = self.network.color(Pair(delayed), Pair(self.lifted));
        let returned = self.lift_feedback.tick(self.color.tick((top * color).0));
        self.lifted = std::array::from_fn(|i| input[i] * INPUT_GAIN + returned[i]);
        self.brigade.input(self.lifted);
        let [_, output] = self.network.tick(Pair(delayed), Pair(self.lifted));
        output.0
    }
}

impl Effect for Glasshouse {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap(map);
        self.lfo = Lfo::default();
        for corner in [
            &mut self.input,
            &mut self.lift,
            &mut self.lift_feedback,
            &mut self.color,
        ] {
            corner.reset();
        }
        self.brigade.reset();
        for part in self.network.parts() {
            part.reset();
        }
        self.lifted = [0.0; 2];
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            let &[hz, knob, color, still] = self.controls.tick(map);
            if self.brigade.is_due() {
                self.lfo.tick(hz, self.rate / INTERVAL as f32);
                let wave = 0.5 + 0.5 * triangle(self.lfo.position() + 0.25);
                let moving = LFO_LOW + (LFO_HIGH - LFO_LOW) * wave;
                let top = moving + (STILL - moving) * f64::from(still);
                self.brigade.set_delay(delay(range(top, f64::from(knob))));
            }
            let input = [*l, *r].map(|x| f64::from(x * VOLTS));
            let output = self.frame(input, f64::from(color));
            [*l, *r] = output.map(|y| (y * MAKEUP / f64::from(VOLTS)) as f32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classic::testing::print_cost;
    use crate::measure::{
        alias_level, chord, db, effect, loudness, roughness_while_moving, run, sine, tone_level,
    };

    const RATE: f32 = 48_000.0;

    /// Gain with the sweep stopped at `seconds` in the buckets.
    fn gain(hz: f32, seconds: f64, color: f64) -> f32 {
        let mut fx = Glasshouse::new(RATE);
        let output: Vec<f32> = sine(hz, 0.02, RATE, 24_000)
            .iter()
            .map(|x| {
                if fx.brigade.is_due() {
                    fx.brigade.set_delay(seconds);
                }
                fx.frame([f64::from(*x); 2], color)[0] as f32
            })
            .collect();
        db(tone_level(&output, hz, RATE) / 0.02)
    }

    /// Highest and lowest gain within a tooth of the comb on either side.
    fn teeth(around: f32, color: f64) -> [f32; 2] {
        let gains: Vec<f32> = (-40..=40_i16)
            .map(|i| gain(around + f32::from(i) * 8.0, 0.0025, color))
            .collect();
        [
            gains.iter().copied().fold(f32::MIN, f32::max),
            gains.iter().copied().fold(f32::MAX, f32::min),
        ]
    }

    /// Against Metzger's plots with a delay of 2.5 ms.
    #[test]
    fn the_comb_follows_the_measurements() {
        // The first notches, at 200 and 600 Hz.
        for (n, hz) in [(1.0, 200.0), (3.0, 600.0)] {
            let lowest = (-60..=60_i16)
                .map(|i| hz * (1.0 + 0.004 * f32::from(i)))
                .min_by(|a, b| gain(*a, 0.0025, 0.0).total_cmp(&gain(*b, 0.0025, 0.0)))
                .unwrap();
            println!("notch {n} at {lowest} Hz");
            assert!((lowest / hz - 1.0).abs() < 0.12, "{lowest} for {hz}");
        }
        // From peak to notch, where the plot is fine enough to tell. The
        // treble that the brigade loses fills the upper ones.
        for (hz, depth) in [(500.0, 21.0), (10_000.0, 10.0), (15_000.0, 6.0)] {
            let [high, low] = teeth(hz, 0.0);
            println!("{hz} Hz: {:.1} for {depth} dB", high - low);
            assert!((high - low - depth).abs() < 5.0, "{hz}: {high} to {low}");
        }
        // Feedback raises the peaks, least so at the bottom.
        let rise = |hz| teeth(hz, 1.0)[0] - teeth(hz, 0.0)[0];
        let (low, middle) = (rise(440.0), rise(3_000.0));
        println!("feedback adds {low:.1} and {middle:.1} dB");
        assert!((2.5..4.5).contains(&(middle - low)), "{low} and {middle}");
        assert!((8.0..13.0).contains(&middle), "{middle}");
    }

    #[test]
    fn the_network_follows_the_schematic() {
        use crate::circuit::{Circuit, Part};
        // From the brigade, or from the straight signal, to both outputs.
        let schematic = |straight: bool| {
            let (delayed, dry) = if straight { (0, 1) } else { (1, 0) };
            [
                Part::Input(1),
                Part::Capacitor(delayed, 2, 47e-9),
                Part::Resistor(2, 3, TRIMMER),
                Part::Resistor(3, 0, 10e3),
                Part::Resistor(3, 4, 470.0),
                Part::Capacitor(4, 0, 47e-9),
                Part::Resistor(2, 5, 10e3),
                Part::Capacitor(dry, 6, 47e-9),
                Part::Resistor(6, 5, 13e3),
                Part::Resistor(5, 7, 470.0),
                Part::Capacitor(7, 0, 47e-9),
            ]
        };
        for straight in [false, true] {
            for hz in [100.0, 400.0, 1_500.0, 5_000.0] {
                let mut network = Network::new(RATE);
                let input = sine(hz, 1.0, RATE, 12_000);
                let (color, output): (Vec<f32>, Vec<f32>) = input
                    .iter()
                    .map(|x| {
                        let x = Pair([f64::from(*x); 2]);
                        let none = Pair::default();
                        let [c, o] = if straight {
                            network.tick(none, x)
                        } else {
                            network.tick(x, none)
                        };
                        (c.0[0] as f32, o.0[0] as f32)
                    })
                    .unzip();
                let fine = 192_000.0;
                for (ours, node) in [(&color, 3), (&output, 5)] {
                    let mut circuit = Circuit::new(&schematic(straight), f64::from(fine));
                    let real = circuit.run(&sine(hz, 1.0, fine, 48_000), node);
                    let real = db(tone_level(&real, hz, fine));
                    let ours = db(tone_level(ours, hz, RATE));
                    assert!(
                        real < -50.0 || (ours - real).abs() < 0.25,
                        "{hz}, {node}: {ours} for {real}"
                    );
                }
            }
        }
    }

    #[test]
    fn behaves_well() {
        let strum = chord(0.3, RATE).repeat(4);
        let output = run(&mut *effect("glasshouse", RATE, &[]), &strum);
        let change = loudness(&output, RATE) - loudness(&strum, RATE);
        assert!(change.abs() < 1.0, "{change} dB");

        let silence = run(&mut *effect("glasshouse", RATE, &[]), &[0.0; 4800]);
        assert!(silence.iter().all(|x| x.abs() < 1e-7));

        let level = roughness_while_moving("glasshouse", 3e-2);
        assert!(level < -74.0, "{level} dB");

        // Like the original's, its clock comes down to the notes when Range is
        // near the top.
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            let settings = [("filter_matrix", 1.0), ("range", 5.0), ("color", 10.0)];
            let input = sine(1318.5, 0.3, rate, 60_000);
            let output = run(&mut *effect("glasshouse", rate, &settings), &input);
            let level = alias_level(&output, 1318.5, rate);
            assert!(level < -68.0, "{level} dB at {rate}");
        }
    }

    /// The loudest settings must not run away.
    #[test]
    fn feedback_stays_in_bounds() {
        for range in [0.0, 3.0, 10.0] {
            let settings = [("filter_matrix", 1.0), ("range", range), ("color", 10.0)];
            let mut input = chord(1.0, RATE).repeat(2);
            input.extend(vec![0.0; 48_000]);
            let output = run(&mut *effect("glasshouse", RATE, &settings), &input);
            assert!(output.iter().all(|x| x.abs() < 8.0));
            let end = output[output.len() - 4_800..].iter();
            assert!(end.fold(0.0_f32, |m, x| m.max(x.abs())) < 1e-4);
        }
    }

    #[test]
    #[ignore = "a measurement"]
    fn cost() {
        print_cost("glasshouse", &[]);
    }
}
