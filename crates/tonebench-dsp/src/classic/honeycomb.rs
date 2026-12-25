//! Honeycomb: a fuzz of two germanium transistors that share one feedback loop.
//!
//! Follows the Arbiter Fuzz Face (London, 1966) with AC128 transistors, as
//! drawn and analysed by ElectroSmash, "Fuzz Face Analysis"; all component
//! values are from its schematic. B. Holmes, "Guitar effects-pedal emulation
//! and identification" (thesis, Queen's University Belfast, 2019), chapter 4,
//! traces a later reissue with other resistors and measures four AC128s. Those
//! leak so much (a saturation current of 32 µA) that this circuit would leave
//! its second transistor nearly switched off, so the transistors are the two in
//! ElectroSmash's simulation, which rest at its published voltages.
//!
//! Each transistor's collector feeds the other's base, so all four nodes are
//! solved together: Newton's method on the four junctions of the Ebers-Moll
//! equations, starting from the previous step, with steps into conduction held
//! back as in SPICE (see `circuit.rs`). The linear part of each round is
//! eliminated by hand. One round is nearly always enough.
//!
//! The input is only about 5 to 10 kΩ, far less than a guitar expects, and
//! this is much of the sound: the pickup becomes a current source, softer and
//! darker. An audio interface has already isolated the guitar, so a typical
//! single coil is put back in front, see [`PICKUP_RESISTANCE`]. Turning down
//! the guitar still cleans up the sound, as its signal shrinks, but the extra
//! resistance of its volume control cannot be known here.
//!
//! Left out, as measured with `effect_of_what_is_left_out` below: leakage, base
//! losses at weak currents and the Early effect. Together with the figures of
//! ElectroSmash's transistor models they move the fundamental by at most 0.4 dB
//! and, at full fuzz, harmonics by about 1 dB. At half fuzz the weak even
//! harmonics (about 28 dB and more below the note) do change, by up to 12 dB.
//!
//! The transistors are PNP on a negative supply. Everything here is mirrored
//! to NPN, and the signal with it.

use std::array::from_fn;
use std::f64::consts::TAU;

use crate::control::Controls;
use crate::drive::{VOLTS, knob};
use crate::one_pole::OnePole;
use crate::oversample::{Frame, Oversampler};
use crate::wide::Wide;
use crate::{Descriptor, Effect, Kind, ParamSpec};

static PARAMS: [ParamSpec; 2] = [knob("fuzz", "Fuzz", 7.0), knob("volume", "Volume", 7.0)];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "honeycomb",
    name: "Honeycomb",
    kind: Kind::Fuzz,
    about: "Two germanium transistors, warm and round. Cleans up beautifully when you turn down the guitar.",
    inspired_by: Some("Arbiter Fuzz Face (1966)"),
    params: &PARAMS,
    create: |rate| Box::new(Honeycomb::new(rate)),
};

/// Output volts to samples: unity loudness at the default settings.
const OUTPUT: f32 = 5.3 / VOLTS;

const SUPPLY: f64 = 9.0;
/// A typical single-coil pickup: Fender lists 5.6 to 6.9 kΩ and 2.4 to 3.0 H for
/// its vintage-style ones.
const PICKUP_RESISTANCE: f64 = 6e3;
const PICKUP_INDUCTANCE: f64 = 2.5;
/// C1.
const INPUT_CAPACITOR: f64 = 2.2e-6;
/// R1, the first collector's.
const FIRST_COLLECTOR: f64 = 33e3;
/// R3 and R2, the second collector's. The output is taken between them.
const SECOND_COLLECTOR: f64 = 8.2e3;
const TAP: f64 = 470.0;
/// R4, from the second emitter to the first base.
const FEEDBACK: f64 = 100e3;
/// The fuzz pot, linear, and C2 from its wiper to ground.
const FUZZ_POT: f64 = 1e3;
const FUZZ_CAPACITOR: f64 = 20e-6;
/// What is left of a pot's track at the end of its travel.
const POT_END: f64 = 1.0;
/// C3 and the volume pot, logarithmic.
const OUTPUT_CAPACITOR: f64 = 10e-9;
const VOLUME_POT: f64 = 500e3;

const THERMAL: f64 = 0.02585;
/// Saturation currents and forward gains of the two transistors.
const SATURATION: [f64; 2] = [85.8e-9, 120.8e-9];
const FORWARD: [f64; 2] = [85.0, 120.0];
const REVERSE: f64 = 20.0;
/// Between collector and base, from the AC128 datasheet as quoted by Holmes.
/// Multiplied by the gain it takes the edge off the treble.
const JUNCTION_CAPACITOR: f64 = 100e-12;

/// Newton rounds at most.
const ROUNDS: usize = 12;
/// A round is the last if no junction moves further than this, in volts. The
/// current is then off by less than one part in a thousand.
const TOLERANCE: f64 = 1e-3;
/// Junctions above the first of these voltages rise by at most the second in
/// one round, or the exponential would overshoot.
const CONDUCTING: f64 = 0.1;
const MAX_RISE: f64 = 3.0 * THERMAL;

/// Oversampled steps are taken two at a time while the second collector moves
/// less than this many volts, and otherwise each is split in this many.
const JUMP: f64 = 0.1;
const SPLIT: usize = 2;

/// Left and right.
type Pair = Wide;

/// Everything that only depends on the length of a step.
#[derive(Clone, Copy, Debug)]
struct Parts {
    /// Pickup and input capacitor in series: conductance, resistance of the
    /// inductor, and volts the capacitor gains per amp.
    input: f64,
    inductor: f64,
    input_charge: f64,
    /// Conductances of the junctions' and the fuzz control's capacitors.
    junction: f64,
    fuzz: f64,
}

impl Parts {
    fn new(inner: f64) -> Self {
        let inductor = 2.0 * PICKUP_INDUCTANCE * inner;
        let input_charge = 1.0 / (INPUT_CAPACITOR * inner);
        Self {
            input: 1.0 / (PICKUP_RESISTANCE + inductor + input_charge),
            inductor,
            input_charge,
            junction: JUNCTION_CAPACITOR * inner,
            fuzz: FUZZ_CAPACITOR * inner,
        }
    }
}

/// The path from the second emitter to ground, for one setting of the fuzz pot:
/// its conductance, and the resistance of the lower part of the pot with the
/// capacitor across it.
#[derive(Clone, Copy, Debug)]
struct Emitter {
    conductance: f64,
    lower: f64,
}

impl Emitter {
    /// `below` is the resistance between wiper and ground.
    #[inline(always)]
    fn new(parts: &Parts, below: f64) -> Self {
        let lower = below / (1.0 + below * parts.fuzz);
        Self {
            conductance: 1.0 / (FUZZ_POT + 2.0 * POT_END - below + lower),
            lower,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct State {
    /// Voltages over the junctions: base to emitter and base to collector of
    /// the first transistor, then of the second.
    junctions: [Pair; 4],
    /// Through the pickup, over its inductance and over the input capacitor.
    input_current: Pair,
    inductor: Pair,
    input: Pair,
    /// Over the capacitor at the fuzz pot.
    fuzz: Pair,
}

impl State {
    /// One step from volts at the input to volts at the output tap.
    #[inline(always)]
    fn tick(&mut self, parts: &Parts, emitter: &Emitter, input: Pair) -> Pair {
        const KF: f64 = 1.0 + 1.0 / FORWARD[1];
        const KR: f64 = 1.0 + 1.0 / REVERSE;
        const FEED: f64 = 1.0 / FEEDBACK;
        const FIRST: f64 = 1.0 / FIRST_COLLECTOR;
        const SECOND: f64 = 1.0 / (SECOND_COLLECTOR + TAP);
        let cap = parts.junction;

        // What the capacitors and the coil contribute from the last step.
        let pushed = self.input_current * parts.inductor + self.inductor;
        let source = input + pushed - self.input;
        let below = self.fuzz * (parts.fuzz * emitter.lower);
        let stored = [self.junctions[1] * cap, self.junctions[3] * cap];

        let mut first_base = Pair::default();
        let mut second_emitter = Pair::default();
        let mut second_collector = Pair::default();
        for _ in 0..ROUNDS {
            // Each junction as a conductance g and a current j.
            let e: [Pair; 4] = from_fn(|i| exp(self.junctions[i] * (1.0 / THERMAL)));
            let g: [Pair; 4] = from_fn(|i| e[i] * (SATURATION[i / 2] / THERMAL));
            let j: [Pair; 4] =
                from_fn(|i| (e[i] - 1.0) * SATURATION[i / 2] - g[i] * self.junctions[i]);
            let [gf1, gr1, gf2, gr2] = g;
            let [jf1, jr1, jf2, jr2] = j;

            // Currents into the second collector, second emitter, first collector
            // (which is the second base) and first base add up to zero. The
            // unknowns are eliminated in that order.
            let c = 1.0 / (gr2 * KR + (SECOND + cap));
            let c_e = gf2 * c;
            let c_b = (gr2 * KR - gf2 + cap) * c;
            let c_0 = (SUPPLY * SECOND - jf2 + jr2 * KR - stored[1]) * c;

            let e = 1.0 / (gf2 * KF + (FEED + emitter.conductance) - gr2 * c_e);
            let e_b = (gf2 * KF - gr2 + gr2 * c_b) * e;
            let e_i = FEED * e;
            let e_0 = (below * emitter.conductance + jf2 * KF - jr2 + gr2 * c_0) * e;

            // The second transistor's base current, as a function of these two.
            let to_e = gf2 * (1.0 / FORWARD[1]);
            let to_c = gr2 * (1.0 / REVERSE) + cap;
            let via_e = to_e + to_c * c_e;
            let b_b = gr1 * KR + to_e + to_c + (FIRST + cap) - to_c * c_b - via_e * e_b;
            let b_i = gr1 * KR - gf1 + cap + via_e * e_i;
            let b_0 = SUPPLY * FIRST - jf1 + jr1 * KR
                - jf2 * (1.0 / FORWARD[1])
                - jr2 * (1.0 / REVERSE)
                - stored[0]
                + stored[1]
                + to_c * c_0
                + via_e * e_0;

            let i_b = gr1 * (1.0 / REVERSE) + cap + FEED * e_b;
            let i_i = gf1 * (1.0 / FORWARD[0]) + gr1 * (1.0 / REVERSE) + (parts.input + FEED + cap)
                - FEED * e_i;
            let i_0 = source * parts.input - jf1 * (1.0 / FORWARD[0]) - jr1 * (1.0 / REVERSE)
                + stored[0]
                + FEED * e_0;

            // Two equations are left: b_b b = b_i i + b_0 and i_i i = i_b b + i_0.
            let scale = 1.0 / (b_b * i_i - b_i * i_b);
            first_base = (i_0 * b_b + i_b * b_0) * scale;
            let second_base = (b_0 * i_i + b_i * i_0) * scale;
            second_emitter = e_0 + e_b * second_base + e_i * first_base;
            second_collector = c_0 + c_b * second_base + c_e * second_emitter;

            let new = [
                first_base,
                first_base - second_base,
                second_base - second_emitter,
                second_base - second_collector,
            ];
            let mut change = Pair::default();
            for (old, new) in self.junctions.iter_mut().zip(new) {
                let held = new.min(old.max(Wide::splat(CONDUCTING)) + MAX_RISE);
                change = change.max((held - *old).abs());
                *old = held;
            }
            let [l, r] = change.get();
            if (l < TOLERANCE) & (r < TOLERANCE) {
                break;
            }
        }

        self.input_current = (source - first_base) * parts.input;
        self.inductor = self.input_current * parts.inductor - pushed;
        self.input = self.input + self.input_current * parts.input_charge;
        self.fuzz = below + (second_emitter - below) * (emitter.conductance * emitter.lower);
        (second_collector - SUPPLY) * (TAP * SECOND)
    }

    /// Everything settled, no signal: steps so long that capacitors and coil
    /// have no say.
    fn rest(below: f64) -> (Self, Pair) {
        let parts = Parts::new(1e-6);
        let emitter = Emitter::new(&parts, below);
        let mut state = Self::default();
        let mut output = Pair::default();
        for _ in 0..40 {
            output = state.tick(&parts, &emitter, Pair::default());
        }
        (state, output)
    }
}

/// The circuit at the oversampled rate, two samples at a time.
#[derive(Clone, Copy, Debug, Default)]
struct Stepper {
    state: State,
    /// Whether the output is not jumping.
    calm: bool,
    /// First input of a pair, if it is waiting for the second.
    waiting: Option<Pair>,
    /// Input at the end of the last pair, and the outputs of that pair.
    input: Pair,
    output: [Pair; 2],
    /// Output at the very end of the last pair.
    end: Pair,
}

impl Stepper {
    fn new(below: f64) -> Self {
        let (state, output) = State::rest(below);
        Self {
            state,
            output: [output; 2],
            end: output,
            ..Self::default()
        }
    }

    /// `long` is for steps of two samples, `short` for parts of one. The output
    /// is two samples late. It is the average over each sample, which softens
    /// jumps that are shorter than one.
    #[inline(always)]
    fn tick(&mut self, long: (&Parts, &Emitter), short: (&Parts, &Emitter), input: Pair) -> Pair {
        const FAR: f64 = JUMP * TAP / (SECOND_COLLECTOR + TAP);
        let Some(first) = self.waiting.take() else {
            self.waiting = Some(input);
            return self.output[0];
        };
        let late = self.output[1];
        let (start, before) = (self.state, self.end);
        if self.calm {
            let end = self.state.tick(long.0, long.1, input);
            let [l, r] = (end - before).abs().get();
            if (l < FAR) & (r < FAR) {
                self.output = [before * 0.75 + end * 0.25, before * 0.25 + end * 0.75];
                self.end = end;
                self.input = input;
                return late;
            }
            self.state = start;
        }
        self.output = [first, input].map(|x| {
            let mut sum = self.end * 0.5;
            for n in 1..=SPLIT {
                let part = n as f64 / SPLIT as f64;
                let x = self.input * (1.0 - part) + x * part;
                self.end = self.state.tick(short.0, short.1, x);
                sum = sum + self.end;
            }
            self.input = x;
            (sum - self.end * 0.5) * (1.0 / SPLIT as f64)
        });
        let [l, r] = (self.end - before).abs().get();
        self.calm = (l < FAR) & (r < FAR);
        late
    }
}

/// e to the power of `x`, to about 2e-7 of it, for -600 to 600.
#[inline(always)]
fn exp(x: Wide) -> Wide {
    /// Adding this leaves the nearest integer in the last bits.
    const SHIFT: f64 = 6_755_399_441_055_744.0;
    let x = x.limit(-600.0, 600.0) * std::f64::consts::LOG2_E;
    let shifted = x + SHIFT;
    let r = (x - (shifted - SHIFT)) * std::f64::consts::LN_2;
    let power = Wide::new(
        shifted
            .get()
            .map(|s| f64::from_bits(s.to_bits().wrapping_add(1023) << 52)),
    );
    let tail = 1.0 / 6.0 + r * (1.0 / 24.0 + r * (1.0 / 120.0 + r * (1.0 / 720.0)));
    (1.0 + r * (1.0 + r * (0.5 + r * tail))) * power
}

struct Honeycomb {
    /// For long and for short steps.
    parts: [Parts; 2],
    controls: Controls<2, 2>,
    oversampler: Oversampler,
    stepper: Stepper,
    /// The output tap without a signal.
    rest: Frame,
    output: OnePole,
    output_coefficient: f32,
}

impl Honeycomb {
    fn new(rate: f32) -> Self {
        let oversampler = Oversampler::new(rate);
        let inner = f64::from(rate * oversampler.factor());
        let output_hz = 1.0 / (TAU * (VOLUME_POT + TAP) * OUTPUT_CAPACITOR);
        let mut honeycomb = Self {
            parts: [0.5, SPLIT as f64].map(|n| Parts::new(inner * n)),
            controls: Controls::new(&PARAMS, rate, coefficients),
            oversampler,
            stepper: Stepper::default(),
            rest: [0.0; 2],
            output: OnePole::default(),
            output_coefficient: OnePole::coefficient(output_hz as f32, rate),
        };
        honeycomb.reset();
        honeycomb
    }
}

/// Resistance between the fuzz pot's wiper and ground, and the output gain.
fn coefficients([fuzz, volume]: [f32; 2]) -> [f32; 2] {
    let below = fuzz / 10.0 * FUZZ_POT as f32 + POT_END as f32;
    [below, audio_taper(volume / 10.0) * OUTPUT]
}

/// A usual logarithmic pot, which lets a tenth through at half its travel.
fn audio_taper(travel: f32) -> f32 {
    (81.0_f32.powf(travel) - 1.0) / 80.0
}

impl Effect for Honeycomb {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap(coefficients);
        self.oversampler.reset();
        self.stepper = Stepper::new(f64::from(self.controls.current()[0]));
        self.rest = self.stepper.end.get().map(|v| v as f32);
        self.output = OnePole::default();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            let &[below, volume] = self.controls.tick(coefficients);
            let [long, short] = &self.parts;
            let emitters = [long, short].map(|p| Emitter::new(p, f64::from(below)));
            // Both signs are turned: the real transistors are PNP.
            let tapped = self.oversampler.process([*l * -VOLTS, *r * -VOLTS], |x| {
                let x = Wide::new(x.map(f64::from));
                let y = self
                    .stepper
                    .tick((long, &emitters[0]), (short, &emitters[1]), x)
                    .get();
                from_fn(|i| self.rest[i] - y[i] as f32)
            });
            let out = self.output.high(self.output_coefficient, tapped);
            [*l, *r] = out.map(|v| v * volume);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Comparison, print_cost};
    use super::*;
    use crate::circuit::{Circuit, Node, Part};
    use crate::measure::{alias_level, chord, db, effect, loudness, run, sine, tone_level};

    const RATE: f32 = 48_000.0;
    /// Both bases and collectors, the second emitter, and the output.
    const B1: Node = 2;
    const C1: Node = 3;
    const E2: Node = 4;
    const C2: Node = 5;
    const OUT: Node = 9;

    /// The whole schematic, with the pots split at their wipers.
    fn schematic([fuzz, volume]: [f64; 2]) -> Vec<Part> {
        let transistor = |collector, base, emitter, i: usize| Part::Transistor {
            collector,
            base,
            emitter,
            saturation: SATURATION[i],
            forward: FORWARD[i],
            reverse: REVERSE,
            pnp: true,
        };
        let level = f64::from(audio_taper(volume as f32 / 10.0));
        vec![
            Part::Supply(1, -9.0),
            Part::Input(10),
            Part::Resistor(10, 11, 6e3),
            Part::Inductor(11, 12, 2.5),
            Part::Capacitor(12, B1, 2.2e-6),
            transistor(C1, B1, 0, 0),
            Part::Capacitor(C1, B1, 100e-12),
            Part::Resistor(1, C1, 33e3),
            transistor(C2, C1, E2, 1),
            Part::Capacitor(C2, C1, 100e-12),
            Part::Resistor(E2, B1, 100e3),
            Part::Resistor(E2, 6, 1e3 * (1.0 - fuzz / 10.0) + POT_END),
            Part::Resistor(6, 0, 1e3 * fuzz / 10.0 + POT_END),
            Part::Capacitor(6, 0, 20e-6),
            Part::Resistor(1, 7, 470.0),
            Part::Resistor(7, C2, 8.2e3),
            Part::Capacitor(7, 8, 10e-9),
            Part::Resistor(8, OUT, 500e3 * (1.0 - level) + POT_END),
            Part::Resistor(OUT, 0, 500e3 * level + POT_END),
        ]
    }

    fn compare(knobs: [f32; 2], mut check: impl FnMut(&Comparison)) {
        check(&Comparison {
            id: "honeycomb",
            settings: &[("fuzz", knobs[0]), ("volume", knobs[1])],
            parts: &schematic(knobs.map(f64::from)),
            output: OUT,
            volts: [1.0 / OUTPUT, VOLTS],
        });
    }

    #[test]
    fn exponential_is_accurate() {
        for i in -400..400 {
            let x = f64::from(i) * 0.773;
            let [y, _] = exp(Wide::splat(x)).get();
            assert!((y / x.exp() - 1.0).abs() < 3e-7, "{x}");
        }
    }

    /// Resting voltages printed on the schematic, with the fuzz at its middle.
    #[test]
    fn rests_where_the_schematic_says() {
        let circuit = Circuit::new(&schematic([5.0, 5.0]), 384e3);
        for (node, volts, within) in [
            (B1, -0.2, 0.05),
            (C1, -0.7, 0.05),
            (E2, -0.5, 0.05),
            (C2, -4.5, 0.4),
        ] {
            let v = circuit.voltage(node);
            println!("node {node}: {v:.3} V, published {volts}");
            assert!(
                (v - volts).abs() < within,
                "node {node}: {v} V, not {volts}"
            );
        }
        let (state, _) = State::rest(501.0);
        let [b1, b1_c1, c1_e2, c1_c2] = state.junctions.map(|v| v.get()[0]);
        let c1 = b1 - b1_c1;
        for (node, own) in [(B1, b1), (C1, c1), (E2, c1 - c1_e2), (C2, c1 - c1_c2)] {
            let v = -circuit.voltage(node);
            assert!((own - v).abs() < 1e-3, "node {node}: {own}, not {v}");
        }
    }

    #[test]
    fn response_matches_the_schematic() {
        for knobs in [[7.0, 6.0], [0.0, 10.0], [10.0, 3.0]] {
            compare(knobs, |c| {
                let error = c.response_error(2e-5);
                assert!(error < 1.0, "{knobs:?}: {error} dB");
            });
        }
    }

    #[test]
    fn harmonics_match_the_schematic() {
        for (knobs, hz, volts) in [
            ([7.0, 6.0], 110.0, 0.03),
            ([7.0, 6.0], 220.0, 0.15),
            ([0.0, 6.0], 220.0, 0.6),
            ([10.0, 6.0], 440.0, 0.6),
            ([10.0, 6.0], 440.0, 0.03),
        ] {
            compare(knobs, |c| {
                let error = c.harmonics_error(hz, volts);
                assert!(error < 2.0, "{knobs:?}, {hz} Hz, {volts} V: {error} dB");
            });
        }
    }

    /// What the model leaves out: leakage and the weak-current base losses, with
    /// the figures of ElectroSmash's transistor models, and the dependence on
    /// the collector voltage as a resistor. Prints how little they change.
    #[test]
    #[ignore = "a measurement, not a test"]
    fn effect_of_what_is_left_out() {
        let diode = |from, to, saturation| Part::Diode {
            from,
            to,
            saturation,
            ideality: 1.2,
        };
        // PNP: from emitter or collector to base. The Early voltage is 102 V.
        let groups = [
            (
                "base losses",
                vec![diode(0, B1, 0.435e-9), diode(E2, C1, 0.435e-9)],
            ),
            (
                "leakage",
                vec![diode(C1, B1, 120.8e-9), diode(C2, C1, 120.8e-9)],
            ),
            (
                "early effect",
                vec![
                    Part::Resistor(C1, 0, 102.0 / 0.25e-3),
                    Part::Resistor(C2, E2, 102.0 / 0.49e-3),
                ],
            ),
        ];
        let rate = 384e3_f32;
        let run = |extra: &[Part], fuzz: f64, volts: f32| {
            let mut parts = schematic([fuzz, 7.0]);
            parts.extend_from_slice(extra);
            let mut circuit = Circuit::new(&parts, f64::from(rate));
            let collector = circuit.voltage(C2);
            let out = circuit.run(&sine(220.0, volts, rate, 60_000), OUT);
            let levels: [f32; 5] = from_fn(|n| db(tone_level(&out, 220.0 * (n + 1) as f32, rate)));
            (collector, levels)
        };
        for (fuzz, volts) in [(5.0, 0.03), (10.0, 0.15)] {
            let plain = run(&[], fuzz, volts);
            println!("fuzz {fuzz}, {volts} V: {plain:.2?}");
            for (name, parts) in &groups {
                println!("  {name}: {:.2?}", run(parts, fuzz, volts));
            }
        }
    }

    /// Every combination; too slow to run each time.
    #[test]
    #[ignore = "takes a minute"]
    fn everything_matches_the_schematic() {
        let mut worst = [0.0_f32; 2];
        for fuzz in [0.0, 3.0, 5.0, 7.0, 10.0] {
            compare([fuzz, 6.0], |c| {
                worst[0] = worst[0].max(c.response_error(2e-5));
                for hz in [110.0, 220.0, 440.0] {
                    for volts in [0.03, 0.15, 0.6] {
                        worst[1] = worst[1].max(c.harmonics_error(hz, volts));
                    }
                }
            });
        }
        println!("worst response and harmonics: {worst:?} dB");
        assert!(worst[0] < 1.0 && worst[1] < 2.0);
    }

    #[test]
    fn aliases_are_60_db_below_the_note() {
        for rate in [44_100.0, 48_000.0] {
            for (hz, amplitude) in [(659.3, 1.0), (1318.5, 1.0), (1318.5, 0.2)] {
                let input = sine(hz, amplitude, rate, 60_000);
                let output = run(&mut *effect("honeycomb", rate, &[("fuzz", 10.0)]), &input);
                let level = alias_level(&output, hz, rate);
                println!("{level} dB, {hz} Hz at {rate}");
                assert!(level < -60.0, "{level} dB, {hz} Hz at {rate}");
            }
        }
    }

    #[test]
    fn defaults_keep_the_loudness() {
        let input = chord(0.3, RATE);
        let output = run(&mut *effect("honeycomb", RATE, &[]), &input);
        let change = loudness(&output, RATE) - loudness(&input, RATE);
        println!("{change} dB");
        assert!(change.abs() < 1.0, "{change} dB");
    }

    #[test]
    fn silence_stays_silent() {
        for fuzz in [0.0, 7.0, 10.0] {
            let settings = [("fuzz", fuzz), ("volume", 10.0)];
            let output = run(&mut *effect("honeycomb", RATE, &settings), &[0.0; 9600]);
            let peak = output.iter().fold(0.0_f32, |m, x| m.max(x.abs()));
            assert!(peak < 1e-5, "{peak} at {fuzz}");
        }
    }

    #[test]
    #[ignore = "prints the time it takes; use --release"]
    fn cost() {
        print_cost("honeycomb", &[("fuzz", 10.0)]);
    }
}
