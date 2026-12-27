//! Phase shifter after the Shin-ei Uni-Vibe of 1968: a small lamp in a tin box
//! with four photocells around it.
//!
//! A preamp feeds four transistors in a row. Each offers its signal twice, once
//! upright through a photocell and once inverted through a capacitor, and where
//! the two meet the phase turns by an amount that depends on the light. Unlike
//! in later phasers the four capacitors are far apart in value. Circuit and
//! values: R. G. Keen, "The Technology of the Univibe",
//! geofex.com/Article_Folders/univibe/univtech.htm (read December 2026), whose
//! schematics the tests rebuild. Where its text and drawings differ (3.9k and
//! 3.3k in the preamp) the drawing counts.
//!
//! The lamp's light lags behind the oscillator. Keen gives its rating, 28 V and
//! 40 mA, and its cold resistance of 100 ohms. That settles the size of a
//! tungsten wire at an assumed 2400 K, and with it how fast it heats and cools.
//! The photocells were made to order and no data exist. Keen speaks of 500 ohms
//! in the light, taken here as that of the lamp at its rating, and a megohm in
//! the dark; the curve between them (resistance
//! falling as light to the power 0.7) and their speed are assumed, with values
//! common for cadmium sulphide. The four are taken to be equal.
//!
//! Left out: hum, the second input, and the loss of treble that the original's
//! low input resistance causes with some pickups.

use std::array::from_fn;

use crate::control::Controls;
use crate::drive::{VOLTS, knob};
use crate::lfo::Lfo;
use crate::one_pole::OnePole;
use crate::oversample::{Frame, Oversampler};
use crate::part::VT;
use crate::shaper::Shaper;
use crate::{Descriptor, Effect, Kind, ParamSpec, Taper};

static PARAMS: [ParamSpec; 4] = [
    knob("volume", "Volume", 6.6),
    knob("intensity", "Intensity", 9.0),
    // Of the schematic's oscillator, simulated with the pedal up and down.
    ParamSpec {
        id: "speed",
        name: "Speed",
        unit: "Hz",
        min: 0.86,
        max: 4.0,
        default: 1.8,
        taper: Taper::Log,
    },
    ParamSpec {
        id: "vibrato",
        name: "Vibrato",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        taper: Taper::Linear,
    },
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "moonrise",
    name: "Moonrise",
    kind: Kind::Phaser,
    about: "A lamp glows and fades between four photocells, and the sound swirls and throbs with \
            it. Slow and watery, or a warble as vibrato.",
    inspired_by: Some("Shin-ei Uni-Vibe (1968)"),
    params: &PARAMS,
    create: |rate| Box::new(Moonrise::new(rate)),
};

/// Supply of the signal path, and of oscillator and lamp.
const SUPPLY: f64 = 16.0;
const LAMP_SUPPLY: f64 = 22.0;

/// 22k into 47k at the input.
const INPUT_GAIN: f64 = 47.0 / 69.0;
/// Set by 3.3k over 1.2k, a little less than their ratio.
const PREAMP_GAIN: f64 = 3.70;
/// How far the preamp's last transistor can swing around its resting point,
/// from the simulated schematic.
const PREAMP_RAILS: [f64; 2] = [-2.92, 4.22];
/// Its collector resistor over its emitter resistors.
const PREAMP_INVERSE: f64 = 4.7 / 4.5;

const CAPACITORS: [f64; 4] = [15e-9, 220e-9, 470e-12, 4.7e-9];
/// In series with every photocell, together with 1 uF.
const SERIES: f64 = 4.7e3;
const COUPLING: f64 = 1e-6;
/// The base of every stage sits on 100k, whose other end follows the emitter
/// through 1 uF and is held by 100k and 47k.
const BASE: f64 = 100e3;
const HOLD: f64 = 1.0 / (1.0 / 100e3 + 1.0 / 47e3);

/// Collector resistor over the emitter's load in the stages, which is 4.7k and
/// what holds the next base.
const INVERSE: f64 = 1.0 + 4.7e3 / HOLD;

/// What the pair of transistors in each of the first three stages lets through,
/// on top of the change of their junctions' voltages: they load each other, and
/// the next stage loads them. Simulated with a current gain of 300.
const PAIR: f64 = 0.988;

/// Mixes for "chorus", two 100k into the 100k volume control, and for
/// "vibrato", 47k into the control and 220k.
const CHORUS: f64 = 1.0 / 3.0;
const VIBRATO: f64 = 68.75 / (68.75 + 47.0);

/// The original is quieter than the bypassed signal even at full volume. This
/// leaves the control something to spare.
const MAKEUP: f64 = 1.43 / VOLTS as f64;

/// Frames between calculations of lamp and photocells.
const INTERVAL: u32 = 16;

/// Speeds in Hz, and the oscillator's peak voltage there, from its simulated
/// schematic. As Keen notes, it swings further the faster it goes.
const SWINGS: [(f64, f64); 5] = [
    (0.863, 1.357),
    (1.202, 2.244),
    (1.751, 3.560),
    (2.555, 4.836),
    (4.016, 5.764),
];

fn swing(hz: f64) -> f64 {
    let place = SWINGS[1..4].partition_point(|(f, _)| *f < hz);
    let [(f0, v0), (f1, v1)] = [SWINGS[place], SWINGS[place + 1]];
    let t = (hz / f0).ln() / (f1 / f0).ln();
    v0 + (v1 - v0) * t.clamp(0.0, 1.0)
}

/// The filament, its driver transistor and the photocells' answer.
#[derive(Clone, Copy, Debug)]
struct Lamp {
    lfo: Lfo,
    /// The 10 uF before the driver.
    coupling: f64,
    kelvin: f64,
    /// Conductance of a photocell in siemens.
    cell: f64,
}

impl Lamp {
    /// Nominal power in watts, at the nominal temperature.
    const WATTS: f64 = 28.0 * 0.04;
    const NOMINAL: f64 = 2400.0;
    /// Joules per kelvin: tungsten wire of 4.7 um radius and 68 mm length,
    /// which has 700 ohms and radiates the nominal power with an emissivity of
    /// 0.3 at the nominal temperature.
    const HEAT: f64 = 1.46e-5;
    const ROOM: f64 = 300.0;

    fn new() -> Self {
        let mut lamp = Self {
            lfo: Lfo::default(),
            coupling: 0.0,
            kelvin: 1600.0,
            cell: 1e-4,
        };
        // Lets it warm up.
        for _ in 0..2000 {
            lamp.tick(0.0, 1.0, 1e-3);
        }
        lamp.lfo = Lfo::default();
        lamp
    }

    /// 100 ohms cold, 700 hot.
    fn ohms(kelvin: f64) -> f64 {
        100.0 * (kelvin / Self::ROOM).powf(0.936)
    }

    /// Current for the voltage that the oscillator adds at the driver's base.
    fn current(volts: f64, ohms: f64) -> f64 {
        /// The emitter resistor. Some units have a trimmer on top.
        const EMITTER: f64 = 150.0;
        /// The base takes its bias from the collector through 100k over 47k.
        const SHARE: f64 = 47.0 / 147.0;
        let open = (SHARE * LAMP_SUPPLY + volts - 0.65) / (EMITTER + SHARE * ohms);
        open.clamp(0.0, (LAMP_SUPPLY - 0.1) / (EMITTER + ohms))
    }

    /// Conductance in the light of a filament, once it has settled.
    fn answer(kelvin: f64) -> f64 {
        /// Second radiation constant over 600 nm, where the cells see best.
        const COLOUR: f64 = 0.014_388 / 600e-9;
        let light = (COLOUR * (1.0 / Self::NOMINAL - 1.0 / kelvin)).exp();
        1e-6 + light.powf(0.7) / 1200.0
    }

    /// Advances by `step` seconds.
    fn tick(&mut self, hz: f32, intensity: f64, step: f64) {
        self.lfo.tick(hz, (1.0 / step) as f32);
        let wave = f64::from(self.lfo.sine(0.0)) * swing(f64::from(hz)) * intensity;
        // 10 uF into 4.7k and the bias resistors.
        let base = 1.0 / (1.0 / 100e3 + 1.0 / 47e3);
        self.coupling += (wave - self.coupling) * step / (10e-6 * (4.7e3 + base));
        let volts = (wave - self.coupling) * base / (4.7e3 + base);

        let ohms = Self::ohms(self.kelvin);
        let power = Self::current(volts, ohms).powi(2) * ohms;
        let radiated = Self::WATTS * (self.kelvin / Self::NOMINAL).powi(4);
        self.kelvin += (power - radiated) / Self::HEAT * step;
        self.kelvin = self.kelvin.clamp(Self::ROOM, Self::NOMINAL);

        let goal = Self::answer(self.kelvin);
        let seconds = if goal > self.cell { 0.010 } else { 0.035 };
        self.cell += (goal - self.cell) * (step / seconds).min(1.0);
    }
}

/// A capacitor's past as a current, left and right.
type Past = [f64; 2];

/// One phase-shifting stage up to the base of its transistor.
#[derive(Clone, Copy, Debug)]
struct Stage {
    /// Inverted input relative to the upright one.
    inverse: f64,
    capacitor: f64,
    past: Past,
    coupling: Past,
    bootstrap: Past,
}

/// What the stages have in common.
#[derive(Clone, Copy, Debug)]
struct Bias {
    /// Conductance of 1 uF over one time step.
    micro: f64,
    /// The far end of the base resistor, for a volt at the base and for an amp
    /// from the capacitor's past.
    follow: f64,
    push: f64,
}

impl Bias {
    fn new(rate: f64) -> Self {
        let micro = 2.0 * COUPLING * rate;
        let push = 1.0 / (micro + 1.0 / BASE + 1.0 / HOLD);
        Self {
            micro,
            follow: (micro + 1.0 / BASE) * push,
            push,
        }
    }
}

impl Stage {
    /// Voltage at the base, for `x` at the emitter before and the conductance
    /// of the photocell with 4.7k and 1 uF.
    #[inline(always)]
    fn tick(&mut self, x: [f64; 2], light: f64, bias: &Bias) -> [f64; 2] {
        let total = 1.0 / (light + self.capacitor + (1.0 - bias.follow) / BASE);
        let v: [f64; 2] = from_fn(|i| {
            let through_cell = light * (x[i] + self.coupling[i] / bias.micro);
            let through_capacitor = self.past[i] - self.capacitor * self.inverse * x[i];
            let from_bias = bias.push * self.bootstrap[i] / BASE;
            (through_cell + through_capacitor + from_bias) * total
        });
        for i in 0..2 {
            let across = v[i] + self.inverse * x[i];
            self.past[i] = 2.0 * self.capacitor * across - self.past[i];
            let current = light * (x[i] + self.coupling[i] / bias.micro - v[i]);
            // `coupling` pushes back what the capacitor has charged to.
            self.coupling[i] -= 2.0 * current;
            let far = bias.follow * v[i] + bias.push * self.bootstrap[i];
            self.bootstrap[i] = 2.0 * bias.micro * (far - v[i]) - self.bootstrap[i];
        }
        v
    }
}

/// Emitter voltage around its resting point for one at the base, where the
/// transistors stand `standing` volts above ground.
fn follower(base: f64, standing: f64, junctions: f64, highest: f64) -> f64 {
    // Bisection of base = emitter + the change of the junctions' voltages.
    let (mut low, mut high) = (-standing, highest);
    for _ in 0..60 {
        let e = 0.5 * (low + high);
        let junction = junctions * VT * ((e + standing) / standing).max(1e-12).ln();
        if e + junction > base {
            high = e;
        } else {
            low = e;
        }
    }
    0.5 * (low + high)
}

/// Everything between input and volume control, at the inner rate.
struct Circuitry {
    bias: Bias,
    stages: [Stage; 4],
    preamp: Shaper,
    middle: Shaper,
    last: Shaper,
}

impl Circuitry {
    fn new(rate: f64) -> Self {
        // The base divider less two junctions, and less one.
        let standing = SUPPLY * 47.0 / 147.0 - 1.2;
        let last = SUPPLY * 47.0 / 115.0 - 0.6;
        Self {
            bias: Bias::new(rate),
            stages: from_fn(|n| Stage {
                inverse: if n == 0 { PREAMP_INVERSE } else { INVERSE },
                capacitor: 2.0 * CAPACITORS[n] * rate,
                past: [0.0; 2],
                coupling: [0.0; 2],
                bootstrap: [0.0; 2],
            }),
            preamp: Shaper::new(8.0, |x| x.clamp(PREAMP_RAILS[0], PREAMP_RAILS[1])),
            // The current runs out at the bottom, and at the top the collector
            // meets the emitter.
            middle: Shaper::new(12.0, |x| {
                let highest = (SUPPLY - 2.0 * standing - 0.1) / (1.0 + INVERSE);
                PAIR * follower(x, standing / INVERSE, 2.0, highest)
            }),
            last: Shaper::new(12.0, |x| follower(x, last, 1.0, SUPPLY - last - 0.6)),
        }
    }

    /// Dry and wet signals for one in volts at the input jack.
    #[inline(always)]
    fn tick(&mut self, input: Frame, light: f64) -> [[f64; 2]; 2] {
        let dry = self
            .preamp
            .value(input.map(|x| f64::from(x) * INPUT_GAIN * PREAMP_GAIN));
        let mut x = dry;
        for (n, stage) in self.stages.iter_mut().enumerate() {
            let base = stage.tick(x, light, &self.bias);
            x = if n == 3 { &self.last } else { &self.middle }.value(base);
        }
        [dry, x]
    }

    fn reset(&mut self) {
        for stage in &mut self.stages {
            stage.past = [0.0; 2];
            stage.coupling = [0.0; 2];
            stage.bootstrap = [0.0; 2];
        }
    }
}

struct Moonrise {
    seconds: f64,
    controls: Controls<4, 5>,
    lamp: Lamp,
    until_update: u32,
    /// Conductance of a photocell branch, and its change per frame.
    light: f64,
    step: f64,
    oversampler: Oversampler,
    circuitry: Circuitry,
    input: OnePole,
    input_coefficient: f32,
}

/// Gains of the dry and the wet signal, volume, intensity and speed.
fn map([volume, intensity, speed, vibrato]: [f32; 4]) -> [f32; 5] {
    let (chorus, wet) = (CHORUS as f32, VIBRATO as f32);
    [
        chorus * (1.0 - vibrato),
        chorus + (wet - chorus) * vibrato,
        volume / 10.0,
        intensity / 10.0,
        speed,
    ]
}

impl Moonrise {
    fn new(rate: f32) -> Self {
        let oversampler = Oversampler::new(2.0 * rate);
        let inner = f64::from(rate * oversampler.factor());
        Self {
            seconds: f64::from(INTERVAL) / f64::from(rate),
            controls: Controls::new(&PARAMS, rate, map),
            lamp: Lamp::new(),
            until_update: 0,
            light: 0.0,
            step: 0.0,
            circuitry: Circuitry::new(inner),
            oversampler,
            input: OnePole::default(),
            // 1 uF into the preamp's input resistance, which feedback raises to
            // a few hundred kilohms.
            input_coefficient: OnePole::coefficient(1.0, rate),
        }
    }

    /// Conductance of a photocell with what is in series with it.
    fn branch(&self, cell: f64) -> f64 {
        1.0 / (1.0 / cell + SERIES + 1.0 / self.circuitry.bias.micro)
    }

    /// One frame in volts, before the volume control.
    #[inline(always)]
    fn frame(&mut self, input: Frame, light: f64, dry: f64, wet: f64) -> Frame {
        let input = self.input.high(self.input_coefficient, input);
        let circuitry = &mut self.circuitry;
        self.oversampler.process(input, |x| {
            let [straight, turned] = circuitry.tick(x, light);
            from_fn(|i| (straight[i] * dry + turned[i] * wet) as f32)
        })
    }
}

impl Effect for Moonrise {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap(map);
        self.lamp = Lamp::new();
        self.until_update = 0;
        self.light = self.branch(self.lamp.cell);
        self.step = 0.0;
        self.oversampler.reset();
        self.circuitry.reset();
        self.input = OnePole::default();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            let &[dry, wet, volume, intensity, speed] = self.controls.tick(map);
            if self.until_update == 0 {
                self.until_update = INTERVAL;
                self.lamp.tick(speed, f64::from(intensity), self.seconds);
                let goal = self.branch(self.lamp.cell);
                if self.light == 0.0 {
                    self.light = goal;
                }
                self.step = (goal - self.light) / f64::from(INTERVAL);
            }
            self.until_update -= 1;
            self.light += self.step;
            let input = [*l * VOLTS, *r * VOLTS];
            let output = self.frame(input, self.light, f64::from(dry), f64::from(wet));
            [*l, *r] = output.map(|y| y * volume * MAKEUP as f32);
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

    fn npn(collector: Node, base: Node, emitter: Node) -> Part {
        Part::Transistor {
            collector,
            base,
            emitter,
            saturation: 1e-14,
            forward: 300.0,
            reverse: 4.0,
            pnp: false,
        }
    }

    const DRY: Node = 9;
    const WET: Node = 35;

    /// Preamp and four stages, with every photocell at `cell` ohms.
    fn schematic(cell: f64) -> Vec<Part> {
        const PLUS: Node = 1;
        let mut parts = vec![
            Part::Supply(PLUS, SUPPLY),
            Part::Input(2),
            Part::Resistor(2, 3, 22e3),
            Part::Resistor(3, 0, 47e3),
            Part::Capacitor(3, 4, 1e-6),
            // Preamp: 1.2M from the second emitter back to the first base.
            Part::Resistor(4, 6, 1.2e6),
            Part::Resistor(PLUS, 40, 100e3),
            Part::Capacitor(40, 0, 1e-6),
            Part::Resistor(40, 5, 1.2e6),
            npn(5, 4, 10),
            npn(7, 5, 6),
            Part::Resistor(6, 0, 6.8e3),
            Part::Capacitor(6, 0, 1e-6),
            Part::Resistor(PLUS, 7, 47e3),
            Part::Capacitor(7, 0, 330e-12),
            Part::Resistor(PLUS, 8, 4.7e3),
            npn(8, 7, DRY),
            Part::Resistor(DRY, 10, 3.3e3),
            Part::Resistor(10, 0, 1.2e3),
        ];
        // Nodes of a stage: base, middle, collector, emitter, bias, and two in
        // the photocell's branch.
        let (mut collector, mut emitter) = (8, DRY);
        for (n, farads) in CAPACITORS.iter().enumerate() {
            let at = 11 + 7 * n;
            let (base, middle, bias) = (at, at + 1, at + 4);
            parts.extend([
                Part::Capacitor(collector, base, *farads),
                Part::Capacitor(emitter, at + 5, 1e-6),
                Part::Resistor(at + 5, base, cell + SERIES),
                Part::Resistor(base, bias, 100e3),
                Part::Resistor(bias, 0, 47e3),
            ]);
            if n < 3 {
                (collector, emitter) = (at + 2, at + 3);
                parts.extend([
                    npn(PLUS, base, middle),
                    npn(collector, middle, emitter),
                    Part::Resistor(PLUS, collector, 4.7e3),
                    Part::Resistor(emitter, 0, 4.7e3),
                    Part::Resistor(PLUS, bias, 100e3),
                    Part::Capacitor(bias, emitter, 1e-6),
                ]);
            } else {
                parts.extend([
                    npn(PLUS, base, WET),
                    Part::Resistor(WET, 0, 22e3),
                    Part::Resistor(PLUS, bias, 68e3),
                    Part::Capacitor(bias, WET, 1e-6),
                ]);
            }
        }
        parts
    }

    /// Dry signal, wet one and their sum in volts, by the model at [`RATE`] and
    /// by the schematic at [`FINE`].
    fn signals(cell: f64, hz: f32, volts: f32) -> [[Vec<f32>; 3]; 2] {
        let seconds = 0.2;
        let mut fx = Moonrise::new(RATE);
        let light = fx.branch(1.0 / cell);
        let input = sine(hz, volts, RATE, (seconds * RATE) as usize);
        let ours = [(1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(|(dry, wet)| {
            fx.reset();
            let frame = |x: &f32| fx.frame([*x; 2], light, dry, wet)[0];
            input.iter().map(frame).collect()
        });
        let mut circuit = Circuit::new(&schematic(cell), f64::from(FINE));
        let rest = [DRY, WET].map(|n| circuit.voltage(n));
        let input = sine(hz, volts, FINE, (seconds * FINE) as usize);
        let (dry, wet): (Vec<f32>, Vec<f32>) = input
            .iter()
            .map(|x| {
                let dry = circuit.tick(f64::from(*x), DRY) - rest[0];
                (dry as f32, (circuit.voltage(WET) - rest[1]) as f32)
            })
            .unzip();
        let sum = dry.iter().zip(&wet).map(|(a, b)| a + b).collect();
        [ours, [dry, wet, sum]]
    }

    #[test]
    fn response_follows_the_schematic() {
        let mut worst = 0.0_f32;
        for cell in [1e3, 10e3, 100e3] {
            for hz in [85.0, 200.0, 440.0, 900.0, 1_500.0, 2_500.0, 5_000.0] {
                let [ours, real] = signals(cell, hz, 0.02);
                for i in 0..3 {
                    let ours = db(tone_level(&ours[i], hz, RATE) / 0.02);
                    let real = db(tone_level(&real[i], hz, FINE) / 0.02);
                    let error = (ours - real).abs();
                    // Three decibels up at the input is where a notch begins.
                    let limit = if real < 3.0 { 1.0 } else { 0.5 };
                    assert!(
                        error < limit,
                        "{cell} ohms, {hz} Hz, {i}: {ours} for {real}"
                    );
                    worst = worst.max(error);
                }
            }
        }
        println!("off by {worst:.2} dB at most");
    }

    #[test]
    fn distortion_follows_the_schematic() {
        // The stages bend a little before they or the preamp clip.
        for (cell, hz, volts, limit) in [
            (10e3, 220.0, 0.5, 1.0),
            (50e3, 440.0, 0.9, 4.0),
            (10e3, 330.0, 1.5, 1.0),
        ] {
            let [ours, real] = signals(cell, hz, volts);
            // Clipped twice, the wet signal is too strongly bent to compare.
            let i = usize::from(volts < 1.0);
            for n in 2..=5_u8 {
                let level = |y: &[f32], rate| {
                    db(tone_level(y, hz * f32::from(n), rate) / tone_level(y, hz, rate))
                };
                let (ours, real) = (level(&ours[i], RATE), level(&real[i], FINE));
                assert!(
                    real < -55.0 || (ours - real).abs() < limit,
                    "{volts} V, harmonic {n}: {ours} for {real} dB"
                );
            }
        }
    }

    /// Lowest and highest resistance of the photocells while the lamp swings.
    fn range(hz: f32, intensity: f64) -> [f64; 2] {
        let mut lamp = Lamp::new();
        let mut range = [f64::MAX, 0.0_f64];
        for i in 0..20_000 {
            lamp.tick(hz, intensity, 5e-4);
            if i > 10_000 {
                let ohms = 1.0 / lamp.cell;
                range = [range[0].min(ohms), range[1].max(ohms)];
            }
        }
        range
    }

    #[test]
    fn the_lamp_swings_between_glowing_and_bright() {
        let [low, high] = range(1.2, 0.0);
        assert!(high / low < 1.001, "{low} to {high}");
        let mut widths = Vec::new();
        for hz in [0.87, 1.2, 2.0, 4.0] {
            let [low, high] = range(hz, 1.0);
            println!("{hz} Hz: {low:.0} to {high:.0} ohms");
            assert!(low > 500.0 && high < 1e6, "{hz} Hz: {low} to {high}");
            widths.push(high / low);
        }
        // The original's cells are said to go from 10k to 250k. If they were brighter,
        // both notches would keep clear of the guitar's middle.
        let [low, high] = range(1.2, 1.0);
        assert!((5e3..20e3).contains(&low) && (150e3..350e3).contains(&high));
        // Deeper with speed, until the filament can no longer follow.
        assert!(widths[0] < widths[1] && widths[1] < widths[2], "{widths:?}");
        assert!(widths[3] < widths[2], "{widths:?}");
    }

    #[test]
    fn the_oscillator_follows_its_schematic() {
        for pot in [100e3, 15e3, 0.0] {
            let leg = 1.0 / (1.0 / 220e3 + 1.0 / (4.7e3 + pot));
            let diode = |from, to| Part::Diode {
                from,
                to,
                saturation: 2.5e-9,
                ideality: 1.75,
            };
            let parts = [
                Part::Supply(1, 20.0),
                Part::Resistor(1, 7, 3.3e3),
                Part::Resistor(7, 0, 4.7e3),
                Part::Resistor(7, 2, 2.2e6),
                npn(1, 2, 6),
                npn(1, 6, 3),
                Part::Resistor(3, 0, 4.7e3),
                Part::Capacitor(2, 4, 1e-6),
                Part::Capacitor(4, 5, 1e-6),
                Part::Capacitor(5, 0, 1e-6),
                diode(4, 5),
                diode(5, 4),
                Part::Resistor(4, 3, leg),
                Part::Resistor(5, 3, leg),
                // Something to push it off its balance.
                Part::Input(8),
                Part::Resistor(8, 2, 1e8),
            ];
            let rate = 2_000.0;
            let mut circuit = Circuit::new(&parts, rate);
            let volts: Vec<f64> = (0..70_000)
                .map(|i| circuit.tick(if i < 200 { 9.0 } else { 0.0 }, 3))
                .skip(50_000)
                .collect();
            let high = volts.iter().copied().fold(f64::MIN, f64::max);
            let low = volts.iter().copied().fold(f64::MAX, f64::min);
            let middle = 0.5 * (low + high);
            let rises: Vec<usize> = (1..volts.len())
                .filter(|i| volts[i - 1] < middle && volts[*i] >= middle)
                .collect();
            let cycles = (rises.len() - 1) as f64;
            let hz = cycles * rate / (rises[rises.len() - 1] - rises[0]) as f64;
            let (ours, real) = (swing(hz), 0.5 * (high - low));
            assert!(
                (ours / real - 1.0).abs() < 0.06,
                "{hz} Hz: {ours} for {real} V"
            );
            assert!((0.85..4.05).contains(&hz), "{hz}");
        }
    }

    #[test]
    fn behaves_well() {
        let strum = chord(0.3, RATE).repeat(4);
        let output = run(&mut *effect("moonrise", RATE, &[]), &strum);
        let change = loudness(&output, RATE) - loudness(&strum, RATE);
        assert!(change.abs() < 0.5, "{change} dB");

        let silence = run(&mut *effect("moonrise", RATE, &[]), &[0.0; 4800]);
        assert!(silence.iter().all(|x| x.abs() < 1e-7));

        let level = roughness_while_moving("moonrise", 3e-3);
        assert!(level < -80.0, "{level} dB");

        for rate in [44_100.0, 48_000.0] {
            let mut fx = Moonrise::new(rate);
            let light = fx.branch(1e-4);
            let output: Vec<f32> = sine(1318.5, VOLTS, rate, 40_000)
                .iter()
                .map(|x| fx.frame([*x; 2], light, 1.0, 1.0)[0])
                .collect();
            let level = alias_level(&output, 1318.5, rate);
            assert!(level < -75.0, "{level} dB at {rate}");
        }
    }

    #[test]
    fn sounds_the_same_at_every_rate() {
        let level = |rate: f32| {
            let mut fx = Moonrise::new(rate);
            let light = fx.branch(2e-5);
            let tone = sine(3_000.0, 0.1, rate, (rate * 0.1) as usize);
            let frame = |x: &f32| fx.frame([*x; 2], light, 1.0, 1.0)[0];
            let output: Vec<f32> = tone.iter().map(frame).collect();
            db(tone_level(&output, 3_000.0, rate))
        };
        let expected = level(48_000.0);
        for rate in [44_100.0, 96_000.0, 192_000.0] {
            assert!((level(rate) - expected).abs() < 0.1, "{rate}");
        }
    }

    #[test]
    #[ignore = "a measurement"]
    fn cost() {
        print_cost("moonrise", &[]);
    }
}
