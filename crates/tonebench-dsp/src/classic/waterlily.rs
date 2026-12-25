//! Phaser after the Electro-Harmonix Small Stone of 1975.
//!
//! Four all-pass stages, each a transconductance amplifier that charges 6.8 nF
//! and so works as a resistor that the oscillator sets. The Color switch sends
//! the last stage's output back to the input, and widens the sweep. Schematic:
//! Electro-Harmonix, 14 October 1975, at synthxl.com/wp-content/uploads/2020/07/
//! Electro-Harmonix-Small-Stone-1975-Schematic.pdf (read December 2026), which
//! the tests rebuild. The amplifiers bend when a stage's input and output add up
//! to about a volt, and that is modelled.
//!
//! The oscillator charges its capacitor with a current that follows its own
//! output, so the sweep is even in octaves. Its upper end follows from the
//! parts. Its lower end and the round shape there do not, because the bias pins'
//! voltage takes over. They are taken from the spectrogram of a real pedal with
//! Color on, in A. Carson et al., arXiv:2601.04867, figure 13 (read December
//! 2026): sharp at the top and round at the bottom, some five octaves apart.
//! Without Color the sweep is assumed to span three and a half.
//!
//! Left out: clipping of the transistors at the input, which have 3 V to spare.
//! The output is mono and so is this: left and right are treated alike.

use std::array::from_fn;

use crate::control::Controls;
use crate::drive::VOLTS;
use crate::lfo::Lfo;
use crate::one_pole::OnePole;
use crate::oversample::{Frame, Oversampler};
use crate::part::VT;
use crate::shaper::Shaper;
use crate::{Descriptor, Effect, Kind, ParamSpec, Taper};

use super::bucket::triangle;
use super::parts::{Coupling, Pair};

static PARAMS: [ParamSpec; 2] = [
    // The slow end is that of 1 uF charged through 10k and 1M, twice over five
    // octaves. The other end, 10k alone, would run to 14 Hz; it is held at 10.
    ParamSpec {
        id: "rate",
        name: "Rate",
        unit: "Hz",
        min: 0.14,
        max: 10.0,
        default: 0.35,
        taper: Taper::Log,
    },
    ParamSpec {
        id: "color_switch",
        name: "Color",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        taper: Taper::Linear,
    },
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "waterlily",
    name: "Waterlily",
    kind: Kind::Phaser,
    about: "A deep, liquid sweep that lingers at the bottom and turns quickly at the top. Color \
            makes it narrow and vocal.",
    inspired_by: Some("Electro-Harmonix Small Stone (1975)"),
    params: &PARAMS,
    create: |rate| Box::new(Waterlily::new(rate)),
};

const CAPACITOR: f64 = 6.8e-9;
/// Share of a stage's input and output that reaches its amplifier: 27k from
/// each, 1.8k to ground.
const SHARE: f64 = (1.0 / 27.0) / (2.0 / 27.0 + 1.0 / 1.8);
/// Of tanh, per volt of input plus output.
const BEND: f64 = SHARE / (2.0 * VT);

/// 1k over 10k around the input transistors.
const PREAMP: f64 = 1.1;
const BASE: f64 = 1e6;
/// In front of the input with Color on, and in the way back.
const INPUT: f64 = 100e3;
const RETURN: f64 = 27e3;
/// From the way back to the output, where it meets two 27k from the first and
/// last stage.
const BLEED: f64 = 270e3;
const MIX: f64 = 13.5e3;

/// Highest corner of the stages in Hz, without and with Color. The oscillator
/// turns at 4.6 and 5.5 V, where a comparator's 30 or 46 uA through 10k, 100k
/// and 270k (or 370k) puts it, and feeds the four amplifiers through 10k.
const TOPS: [f64; 2] = [2640.0, 3240.0];
/// Octaves below the top where it turns again.
const OCTAVES: [f64; 2] = [3.5, 5.0];
/// How early the way down flattens out, as a share of the whole.
const ROUND: f64 = 0.22;

/// 0.1 uF into what follows, assumed to be 1M.
const OUTPUT_HZ: f32 = 1.6;

/// Makes the pedal as loud as the bypassed signal.
const MAKEUP: f32 = 1.35;

const INTERVAL: u32 = 16;

/// Corner frequency of the stages for a position in the cycle.
fn corner(position: f64, color: f64) -> f64 {
    let blend = |[off, on]: [f64; 2]| off + (on - off) * color;
    let height = 0.5 + 0.5 * triangle(position);
    let shape = |x: f64| x.hypot(ROUND) - ROUND;
    blend(TOPS) * (blend(OCTAVES) * (shape(height) / shape(1.0) - 1.0)).exp2()
}

/// An all-pass stage. Its capacitor's voltage is output minus input.
#[derive(Clone, Copy, Debug, Default)]
struct Stage {
    /// Input plus output at the last step, tanh of it, and the capacitor.
    sum: [f64; 2],
    bent: [f64; 2],
    charge: [f64; 2],
}

impl Stage {
    /// Output as a straight line of the input: slope and offset. `h` is what
    /// the full current adds to the capacitor in half a step.
    #[inline(always)]
    fn line(&self, h: f64) -> [[f64; 2]; 2] {
        // tanh is followed along its tangent for one step.
        let steep: [f64; 2] = from_fn(|i| h * BEND * (1.0 - self.bent[i] * self.bent[i]));
        let m: [f64; 2] = from_fn(|i| 1.0 / (1.0 + steep[i]));
        let rest =
            from_fn(|i| (self.charge[i] - 2.0 * h * self.bent[i] + steep[i] * self.sum[i]) * m[i]);
        [m.map(|m| 2.0 * m - 1.0), rest]
    }

    #[inline(always)]
    fn finish(&mut self, x: [f64; 2], y: [f64; 2], tanh: &Shaper) {
        self.sum = from_fn(|i| x[i] + y[i]);
        self.charge = from_fn(|i| y[i] - x[i]);
        self.bent = tanh.value(self.sum.map(|v| v * BEND));
    }
}

/// Everything from the input jack to the output's coupling capacitor.
struct Circuitry {
    rate: f64,
    stages: [Stage; 4],
    tanh: Shaper,
    /// 6.8 nF into 1M at the base, and from the last stage to its way back.
    base: Coupling,
    back: Coupling,
    until_flush: u32,
}

impl Circuitry {
    fn new(rate: f32) -> Self {
        Self {
            rate: f64::from(rate),
            stages: [Stage::default(); 4],
            tanh: Shaper::new(8.0, f64::tanh),
            base: Coupling::new(CAPACITOR, BASE, rate),
            back: Coupling::new(CAPACITOR, 0.0, rate),
            until_flush: 0,
        }
    }

    #[inline(always)]
    fn tick(&mut self, input: Frame, corner: f64, color: f64) -> Frame {
        let h = std::f64::consts::PI * corner / (self.rate * BEND);
        let lines = self.stages.each_ref().map(|stage| stage.line(h));
        // All four together.
        let (mut slope, mut offset) = ([1.0; 2], [0.0; 2]);
        for [a, b] in &lines {
            slope = from_fn(|i| slope[i] * a[i]);
            offset = from_fn(|i| offset[i] * a[i] + b[i]);
        }
        // The input node, where the way back is part of the same step. It goes
        // through 6.8 nF to a node that 270k leads on from to the output, and
        // with Color on 27k to the input.
        let source = 1.0 / (1.0 + INPUT * color);
        let link = color / RETURN;
        let bleed = 1.0 / (BLEED + MIX);
        let share = 1.0 / (self.back.y + bleed + link);
        let gain = PREAMP * BASE * self.base.y;
        // What the way back carries, as a straight line of the first stage's
        // input.
        let carried: [[f64; 2]; 2] = from_fn(|i| {
            [
                share * (self.back.y * slope[i] + bleed * 0.5 * (1.0 + slope[i])),
                share * (self.back.y * (offset[i] - self.back.e.0[i]) + bleed * 0.5 * offset[i]),
            ]
        });
        let node: [f64; 2] = from_fn(|i| {
            let past = self.base.e.0[i];
            let [steep, rest] = carried[i];
            (f64::from(input[i]) * source
                + self.base.y * past
                + link * (rest - steep * gain * past))
                / (source + self.base.y + link * (1.0 - link * share - steep * gain))
        });
        let dry: [f64; 2] = from_fn(|i| gain * (node[i] - self.base.e.0[i]));
        let mut x = dry;
        for (stage, [a, b]) in self.stages.iter_mut().zip(&lines) {
            let y = from_fn(|i| x[i] * a[i] + b[i]);
            stage.finish(x, y, &self.tanh);
            x = y;
        }
        self.base.voltage(Pair(node));
        let behind: [f64; 2] =
            from_fn(|i| carried[i][0] * dry[i] + carried[i][1] + link * share * node[i]);
        self.back.voltage(Pair(x) - Pair(behind));
        self.until_flush = self.until_flush.wrapping_add(1);
        if self.until_flush.is_multiple_of(64) {
            self.base.flush();
            self.back.flush();
        }
        let part = MIX / (MIX + BLEED);
        from_fn(|i| ((1.0 - part) * 0.5 * (dry[i] + x[i]) + part * behind[i]) as f32)
    }

    fn reset(&mut self) {
        self.stages = [Stage::default(); 4];
        self.base.reset();
        self.back.reset();
    }
}

struct Waterlily {
    rate: f32,
    controls: Controls<2, 2>,
    lfo: Lfo,
    until_update: u32,
    corner: f64,
    step: f64,
    oversampler: Oversampler,
    circuitry: Circuitry,
    output: OnePole,
    output_coefficient: f32,
}

impl Waterlily {
    fn new(rate: f32) -> Self {
        let oversampler = Oversampler::new(2.0 * rate);
        Self {
            rate,
            controls: Controls::new(&PARAMS, rate, |p| p),
            lfo: Lfo::default(),
            until_update: 0,
            corner: corner(0.0, 0.0),
            step: 0.0,
            circuitry: Circuitry::new(rate * oversampler.factor()),
            oversampler,
            output: OnePole::default(),
            output_coefficient: OnePole::coefficient(OUTPUT_HZ, rate),
        }
    }

    /// One frame in volts with the stages' `corner` in Hz.
    #[inline(always)]
    fn frame(&mut self, input: Frame, corner: f64, color: f64) -> Frame {
        let circuitry = &mut self.circuitry;
        let mixed = self
            .oversampler
            .process(input, |x| circuitry.tick(x, corner, color));
        self.output.high(self.output_coefficient, mixed)
    }
}

impl Effect for Waterlily {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap(|p| p);
        self.lfo = Lfo::default();
        self.until_update = 0;
        self.corner = corner(0.0, f64::from(self.controls.values()[1]));
        self.step = 0.0;
        self.oversampler.reset();
        self.circuitry.reset();
        self.output = OnePole::default();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            let &[hz, color] = self.controls.tick(|p| p);
            let color = f64::from(color);
            if self.until_update == 0 {
                self.until_update = INTERVAL;
                self.lfo.tick(hz, self.rate / INTERVAL as f32);
                let goal = corner(self.lfo.position(), color);
                self.step = (goal - self.corner) / f64::from(INTERVAL);
            }
            self.until_update -= 1;
            self.corner += self.step;
            let output = self.frame([*l * VOLTS, *r * VOLTS], self.corner, color);
            [*l, *r] = output.map(|y| y * MAKEUP / VOLTS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit::{Circuit, Node, Part};
    use crate::classic::testing::print_cost;
    use crate::measure::{
        alias_level, chord, db, effect, loudness, roughness_while_moving, run, sine, tone_level,
    };

    const RATE: f32 = 48_000.0;
    const FINE: f32 = 192_000.0;
    const OUTPUT: Node = 40;

    fn follower(plus: Node, out: Node) -> Part {
        Part::OpAmp {
            plus,
            minus: out,
            out,
            bandwidth: 3e7,
            slew: 1e8,
            low: -9.0,
            high: 9.0,
        }
    }

    /// The signal path with every amplifier at the current for a `corner`.
    fn schematic(corner: f64, color: bool) -> Vec<Part> {
        let bias = std::f64::consts::TAU * corner * CAPACITOR / BEND;
        let mut parts = vec![
            Part::Input(1),
            Part::Resistor(1, 2, if color { INPUT } else { 1.0 }),
            Part::Capacitor(2, 3, CAPACITOR),
            Part::Resistor(3, 0, BASE),
            // The two transistors, as an op-amp with the same resistors.
            Part::OpAmp {
                plus: 3,
                minus: 4,
                out: 5,
                bandwidth: 3e7,
                slew: 1e8,
                low: -9.0,
                high: 9.0,
            },
            Part::Resistor(4, 0, 10e3),
            Part::Resistor(4, 5, 1e3),
        ];
        for stage in 0..4 {
            let input = 5 + 3 * stage;
            let (minus, charge, out) = (input + 1, input + 2, input + 3);
            parts.extend([
                Part::Resistor(input, minus, 27e3),
                Part::Resistor(minus, out, 27e3),
                Part::Resistor(minus, 0, 1.8e3),
                Part::Capacitor(input, charge, CAPACITOR),
                Part::Ota {
                    plus: 0,
                    minus,
                    out: charge,
                    bias,
                },
                follower(charge, out),
            ]);
        }
        parts.extend([
            Part::Resistor(5, 39, 27e3),
            Part::Resistor(17, 39, 27e3),
            Part::Capacitor(39, OUTPUT, 0.1e-6),
            Part::Resistor(OUTPUT, 0, 1e6),
            Part::Capacitor(17, 38, CAPACITOR),
            Part::Resistor(38, OUTPUT, BLEED),
        ]);
        if color {
            parts.push(Part::Resistor(38, 2, RETURN));
        }
        parts
    }

    /// The same signal through the model and through the schematic, in volts.
    fn signals(corner: f64, color: bool, hz: f32, volts: f32) -> [Vec<f32>; 2] {
        let mut fx = Waterlily::new(RATE);
        let ours = sine(hz, volts, RATE, 9_600)
            .iter()
            .map(|x| fx.frame([*x; 2], corner, f64::from(u8::from(color)))[0])
            .collect();
        let mut circuit = Circuit::new(&schematic(corner, color), f64::from(FINE));
        [ours, circuit.run(&sine(hz, volts, FINE, 38_400), OUTPUT)]
    }

    #[test]
    fn response_follows_the_schematic() {
        let mut worst = 0.0_f32;
        for (corner, color) in [
            (300.0, false),
            (1500.0, false),
            (300.0, true),
            (1500.0, true),
        ] {
            for hz in [90.0, 200.0, 310.0, 500.0, 900.0, 1_600.0, 2_600.0, 5_000.0] {
                let [ours, real] = signals(corner, color, hz, 0.01);
                let ours = db(tone_level(&ours, hz, RATE) / 0.01);
                let real = db(tone_level(&real, hz, FINE) / 0.01);
                println!("{corner} {color} {hz}: {ours:.2} for {real:.2}");
                worst = worst.max((ours - real).abs());
            }
        }
        println!("off by {worst} dB");
        assert!(worst < 0.8, "{worst} dB");
    }

    #[test]
    fn distortion_follows_the_schematic() {
        for (corner, color, hz, volts) in [
            (800.0, false, 330.0, 0.3),
            (800.0, false, 880.0, 1.0),
            (400.0, true, 220.0, 0.9),
        ] {
            let [ours, real] = signals(corner, color, hz, volts);
            for n in 1..=5_u8 {
                let level = |y: &[f32], rate| db(tone_level(y, hz * f32::from(n), rate) / volts);
                let (ours, real) = (level(&ours, RATE), level(&real, FINE));
                println!("{volts} V, harmonic {n}: {ours:.1} for {real:.1}");
                assert!(
                    (ours - real).abs() < 2.0 || ours.max(real) < -100.0,
                    "{volts} V, harmonic {n}: {ours} for {real}"
                );
            }
        }
    }

    /// The notches of a real pedal, off the spectrogram named above, at the top
    /// of the sweep.
    #[test]
    fn notches_reach_as_high_as_measured() {
        for (from, to, measured) in [(900.0, 2_500.0, 1_450.0), (5_000.0, 13_000.0, 9_000.0)] {
            let mut lowest = (f32::MAX, 0.0);
            let mut hz: f32 = from;
            while hz < to {
                let mut fx = Waterlily::new(RATE);
                let output: Vec<f32> = sine(hz, 0.01, RATE, 9_600)
                    .iter()
                    .map(|x| fx.frame([*x; 2], TOPS[1], 1.0)[0])
                    .collect();
                let level = tone_level(&output, hz, RATE);
                if level < lowest.0 {
                    lowest = (level, hz);
                }
                hz *= 1.03;
            }
            println!("notch {}, {measured}", lowest.1);
            assert!((lowest.1 / measured - 1.0).abs() < 0.2, "{}", lowest.1);
        }
    }

    #[test]
    fn sweep_is_sharp_at_the_top_and_round_at_the_bottom() {
        for (color, octaves) in [(0.0, OCTAVES[0]), (1.0, OCTAVES[1])] {
            let sweep: Vec<f64> = (0..=1000)
                .map(|i| corner(f64::from(i) / 1000.0, color).log2())
                .collect();
            let high = sweep.iter().copied().fold(f64::MIN, f64::max);
            let low = sweep.iter().copied().fold(f64::MAX, f64::min);
            assert!((high - low - octaves).abs() < 0.05, "{high} {low}");
            assert!((sweep[0] - sweep[1000]).abs() < 1e-6);
            // More of the time is spent low than high.
            let below = sweep.iter().filter(|x| **x < 0.5 * (high + low)).count();
            assert!((520..700).contains(&below), "{below}");
        }
    }

    #[test]
    fn behaves_well() {
        let strum = chord(0.3, RATE).repeat(8);
        for color in [0.0, 1.0] {
            let output = run(
                &mut *effect("waterlily", RATE, &[("color_switch", color)]),
                &strum,
            );
            let change = loudness(&output, RATE) - loudness(&strum, RATE);
            println!("{change} dB");
            assert!(change.abs() < 0.6, "{change} dB");
        }

        let silence = run(&mut *effect("waterlily", RATE, &[]), &[0.0; 4800]);
        assert!(silence.iter().all(|x| x.abs() < 1e-7));

        let level = roughness_while_moving("waterlily", 3e-3);
        assert!(level < -80.0, "{level} dB");
    }

    #[test]
    fn works_at_every_rate_without_aliases() {
        for rate in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0] {
            for color in [0.0, 1.0] {
                let mut fx = Waterlily::new(rate);
                let output: Vec<f32> = sine(1318.5, VOLTS, rate, 40_000)
                    .iter()
                    .map(|x| fx.frame([*x; 2], 1300.0, color)[0])
                    .collect();
                let level = alias_level(&output, 1318.5, rate);
                assert!(level < -80.0, "{level} dB at {rate}");
            }
            // The loudest input with the sweep as fast as it goes.
            let mut fx = effect("waterlily", rate, &[("rate", 10.0), ("color_switch", 1.0)]);
            let mut loud = sine(130.0, 1.0, rate, 48_000);
            loud.extend(vec![0.0; rate as usize]);
            let output = run(&mut *fx, &loud);
            assert!(output.iter().all(|x| x.abs() < 4.0));
            let end = output[output.len() - 100..].iter();
            assert!(end.fold(0.0_f32, |m, x| m.max(x.abs())) < 1e-4);
        }
    }

    #[test]
    #[ignore = "a measurement"]
    fn cost() {
        print_cost("waterlily", &[]);
    }
}
