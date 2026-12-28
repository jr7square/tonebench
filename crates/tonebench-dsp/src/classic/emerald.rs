//! The mid-hump overdrive of 1979: an op-amp with diodes in its feedback loop
//! between two transistor buffers.
//!
//! Follows the schematic of the Ibanez TS808 as published by ElectroSmash,
//! "Tube Screamer Analysis" (the version without electronic bypass switching),
//! part by part. The solution of the clipping stage is that of Yeh, Abel and
//! Smith (DAFx-07), see `diode.rs`.
//!
//! Not from the schematic: the diodes are the common 1N914 of Yeh's paper in
//! place of the MA150; the tapers are read off the published curve for the
//! tone pot and taken as the usual 15 % at half travel for the drive pot; the
//! op-amp's swing is typical for its type on 9 V. Recordings of a TS808HW at every
//! mark of its tone knob confirm that taper. The article calls the level
//! pot linear in its parts list and audio taper in its text; it is linear here,
//! as in the parts list and schematic.
//!
//! The model's op-amps are infinitely fast. Real ones of 3 MHz take 0.7 dB off
//! the top octaves at full drive.

use super::parts::{Capacitor, Coupling, Pair, Rails};
use crate::control::Controls;
use crate::diode::{DiodePair, Omega, conduction};
use crate::drive::{VOLTS, knob};
use crate::oversample::Oversampler;
use crate::shaper::Shaper;
use crate::{Descriptor, Effect, Kind, ParamSpec};

static PARAMS: [ParamSpec; 3] = [
    knob("drive", "Drive", 5.0),
    knob("tone", "Tone", 5.0),
    knob("level", "Level", 4.5),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "emerald",
    name: "Emerald",
    kind: Kind::Overdrive,
    about: "The mid-heavy overdrive that tightens an amp and carries solos. Turn the drive down and the level up to push a cranked amp.",
    inspired_by: Some("Ibanez TS808 Tube Screamer (1979)"),
    params: &PARAMS,
    create: |rate| Box::new(Emerald::new(rate)),
};

const R1: f64 = 1e3;
const R2: f64 = 510e3;
const R3: f64 = 10e3;
const R4: f64 = 4.7e3;
const R5: f64 = 10e3;
const R6: f64 = 51e3;
const R8: f64 = 1e3;
const R9: f64 = 10e3;
const R10: f64 = 220.0;
const R11: f64 = 1e3;
const R12: f64 = 1e3;
const R13: f64 = 510e3;
const R14: f64 = 10e3;
const RB: f64 = 100.0;
const RC: f64 = 10e3;
const DRIVE: f64 = 500e3;
const TONE: f64 = 20e3;
const LEVEL: f64 = 100e3;
const C1: f64 = 20e-9;
const C2: f64 = 1e-6;
const C3: f64 = 47e-9;
const C4: f64 = 51e-12;
const C5: f64 = 220e-9;
const C6: f64 = 220e-9;
const C7: f64 = 1e-6;
const C8: f64 = 100e-9;
const C9: f64 = 10e-6;

const BIAS: f64 = 4.5;
/// Current gain and saturation current of the buffers' transistors.
const BETA: f64 = 350.0;
const TRANSISTOR_SATURATION: f64 = 1e-14;
const THERMAL: f64 = 0.02585;
/// How far the op-amp swings from the bias, a volt short of its supply.
const RAILS: Rails = Rails(-3.5, 3.5);
/// Small-signal conductance of the diode that `DiodePair` leaves out.
const DIODE_LEAK: f64 = 2.52e-9 / 0.0453;

/// Makes a strummed chord as loud as the bypassed signal with all knobs at 5.
const OUTPUT_GAIN: f64 = 1.474;

/// An emitter follower biased through 510k. What drives it and what it drives
/// is coupled by capacitors, which count as shorts here.
#[derive(Debug)]
struct Buffer {
    /// Input impedance.
    input: f64,
    /// Emitter over base voltage, both from their resting points.
    curve: Shaper,
}

impl Buffer {
    fn new(bias_resistor: f64, emitter_resistor: f64, load: f64) -> Self {
        let mut emitter = 3.4;
        let mut base = BIAS;
        for _ in 0..50 {
            let current = emitter / emitter_resistor;
            base = BIAS - bias_resistor * current / (BETA + 1.0);
            emitter = base - THERMAL * (current / TRANSISTOR_SATURATION).ln();
        }
        // The emitter current is that through both resistors, less what the
        // charged coupling capacitor supplies.
        let conductance = 1.0 / emitter_resistor + 1.0 / load;
        let supplied = emitter / load / conductance;
        let threshold = supplied - THERMAL * (TRANSISTOR_SATURATION / (conductance * THERMAL)).ln();
        let curve = Shaper::new(4.0, |v| {
            conduction(base + v - threshold, THERMAL) + supplied - emitter
        });
        Self {
            input: 1.0 / (1.0 / bias_resistor + conductance / (BETA + 1.0)),
            curve,
        }
    }

    #[inline(always)]
    fn tick(&self, base: Pair) -> Pair {
        Pair(self.curve.value(base.0))
    }
}

/// What depends on the knobs.
#[derive(Clone, Copy, Debug)]
struct Settings {
    knobs: [f32; 3],
    diodes: DiodePair,
    /// Weights of what drives the positive input of the second op-amp: the first
    /// op-amp, and the voltages behind C5 and C6.
    tone_node: [f64; 3],
    /// Conductance of the tone pot's branch to ground, and the gain that its
    /// share of the feedback current gives the second op-amp.
    branch: f64,
    boost: f64,
    /// Weights at the level pot's wiper, for the voltage past C7 and the voltage
    /// behind C8, and the conductance from C7 to the wiper.
    wiper: [f64; 2],
    level_top: f64,
}

/// Share of the drive pot's resistance in use.
fn drive_taper(knob: f64) -> f64 {
    const BASE: f64 = 32.1;
    (BASE.powf(knob / 10.0) - 1.0) / (BASE - 1.0)
}

/// Share of the tone pot between the op-amp's positive input and the wiper. The
/// "G" taper does most of its work in the middle and little at the ends.
fn tone_taper(knob: f64) -> f64 {
    /// Where the knob is at each tenth of the resistance.
    const MARKS: [f64; 11] = [0.0, 2.7, 3.7, 4.1, 4.5, 4.9, 5.3, 5.7, 6.1, 7.1, 10.0];
    let index = MARKS[1..10].partition_point(|&mark| mark <= knob);
    let [from, to] = [MARKS[index], MARKS[index + 1]];
    (index as f64 + (knob - from) / (to - from)) / 10.0
}

struct Emerald {
    controls: Controls<3, 3>,
    oversampler: Oversampler,
    circuit: Circuit,
}

struct Circuit {
    settings: Settings,
    omega: Omega,
    input: Buffer,
    output: Buffer,
    diodes: [f64; 2],
    /// The first op-amp's last output, before its limits.
    wanted: Pair,
    /// Outputs of the first two stages, on their way to the next one.
    buffered: Pair,
    clipped: Pair,
    /// Each with what is in series with it.
    c1: Coupling,
    c2: Coupling,
    c3: Coupling,
    c8: Coupling,
    c9: Coupling,
    c5: Capacitor,
    c6: Capacitor,
    c7: Capacitor,
    rate: f32,
}

impl Emerald {
    fn new(rate: f32) -> Self {
        let oversampler = Oversampler::new(rate);
        let controls = Controls::new(&PARAMS, rate, |p| p);
        Self {
            circuit: Circuit::new(*controls.current(), rate * oversampler.factor()),
            controls,
            oversampler,
        }
    }
}

impl Circuit {
    fn new(knobs: [f32; 3], rate: f32) -> Self {
        let input = Buffer::new(R2, R3, R5);
        let output = Buffer::new(R13, R14, RB + RC);
        let mut circuit = Self {
            settings: Settings {
                knobs,
                diodes: DiodePair::new(R6, C4, f64::from(rate)),
                tone_node: [0.0; 3],
                branch: 0.0,
                boost: 0.0,
                wiper: [0.0; 2],
                level_top: 0.0,
            },
            omega: Omega::new(),
            diodes: [0.0; 2],
            wanted: Pair::default(),
            buffered: Pair::default(),
            clipped: Pair::default(),
            c1: Coupling::new(C1, R1 + input.input, rate),
            c2: Coupling::new(C2, R5, rate),
            c3: Coupling::new(C3, R4, rate),
            c8: Coupling::new(C8, output.input, rate),
            c9: Coupling::new(C9, RB + RC, rate),
            c5: Capacitor::new(C5, rate),
            c6: Capacitor::new(C6, rate),
            c7: Capacitor::new(C7, rate),
            input,
            output,
            rate,
        };
        circuit.settings = circuit.settings(knobs);
        circuit
    }

    fn settings(&self, knobs: [f32; 3]) -> Settings {
        let [drive, tone, level] = knobs.map(f64::from);
        let feedback = R6 + DRIVE * drive_taper(drive);

        // Both ends of the tone pot are at the same voltage, as the op-amp sees
        // to it, so it is one resistance to its wiper that splits the current.
        let wiper = tone_taper(tone);
        let branch = 1.0 / (TONE * wiper * (1.0 - wiper) + R10 + self.c6.z);
        let from_plus = (1.0 - wiper) * branch;
        let node = 1.0 / (1.0 / R8 + 1.0 / R9 + 1.0 / self.c5.z + from_plus);

        // Never quite zero ohms, like the end of a real pot.
        let below = LEVEL * level / 10.0 + 1.0;
        let level_top = 1.0 / (LEVEL + 1.0 - below + R12 + self.c7.z);
        let level_node = 1.0 / (level_top + 1.0 / below + self.c8.y);
        Settings {
            knobs,
            diodes: DiodePair::new(
                1.0 / (1.0 / feedback + DIODE_LEAK),
                C4,
                f64::from(self.rate),
            ),
            tone_node: [node / R8, node / self.c5.z, node * from_plus],
            branch,
            boost: R11 * wiper * branch,
            wiper: [level_top * level_node, self.c8.y * level_node],
            level_top,
        }
    }

    fn turn(&mut self, knobs: [f32; 3]) {
        if knobs != self.settings.knobs {
            self.settings = self.settings(knobs);
        }
    }

    fn reset(&mut self) {
        self.diodes = [0.0; 2];
        self.wanted = Pair::default();
        self.buffered = Pair::default();
        self.clipped = Pair::default();
        let Self {
            c1, c2, c3, c8, c9, ..
        } = self;
        [c1, c2, c3, c8, c9].into_iter().for_each(Coupling::reset);
        [&mut self.c5, &mut self.c6, &mut self.c7]
            .into_iter()
            .for_each(Capacitor::reset);
    }

    #[inline(always)]
    fn flush(&mut self) {
        let Self {
            c1, c2, c3, c8, c9, ..
        } = self;
        [c1, c2, c3, c8, c9].into_iter().for_each(Coupling::flush);
        [&mut self.c5, &mut self.c6, &mut self.c7]
            .into_iter()
            .for_each(Capacitor::flush);
    }

    /// One time step of the whole circuit, in volts from the resting points.
    ///
    /// Each of the three stages works on what the one before it made of the last
    /// sample. The delay of a few microseconds is inaudible, and the processor
    /// can work on all of them at once.
    #[inline(always)]
    fn tick(&mut self, x: Pair) -> Pair {
        let out = self.voice(self.clipped);
        self.clipped = self.clip(self.buffered);
        let base = self.c1.voltage(x) * (self.c1.y * self.input.input);
        self.buffered = self.input.tick(base);
        out
    }

    /// C2 and the clipping amplifier.
    #[inline(always)]
    fn clip(&mut self, buffered: Pair) -> Pair {
        let plus = self.c2.voltage(buffered) * (self.c2.y * R5);
        // The op-amp sends the current through R4 and C3 through its feedback.
        let current = self.c3.voltage(plus) * self.c3.y;
        let diodes = &self.settings.diodes;
        diodes.tick(&self.omega, &mut self.diodes, current.0);
        RAILS.tick(&mut self.wanted, plus + Pair(self.diodes))
    }

    /// Tone and level controls and the second buffer.
    #[inline(always)]
    fn voice(&mut self, clipped: Pair) -> Pair {
        let s = &self.settings;
        let [a, b, c] = s.tone_node;
        let node = clipped * a + self.c5.e * b + self.c6.e * c;
        self.c5.voltage(node);
        let across = node - self.c6.e;
        self.c6.current(across * s.branch);
        let toned = node + across * s.boost;

        let top = toned - self.c7.e;
        let [a, b] = s.wiper;
        let wiper = top * a + self.c8.e * b;
        self.c7.current((top - wiper) * s.level_top);
        let base = self.c8.voltage(wiper) * (self.c8.y * self.output.input);
        self.c9.voltage(self.output.tick(base)) * (self.c9.y * RC)
    }
}

impl Effect for Emerald {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap(|p| p);
        self.oversampler.reset();
        self.circuit.reset();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            self.circuit.turn(*self.controls.tick(|p| p));
            self.circuit.flush();
            [*l, *r] = self.oversampler.process([*l, *r], |x| {
                let volts = Pair(x.map(|x| f64::from(x * VOLTS)));
                self.circuit
                    .tick(volts)
                    .0
                    .map(|v| (v * OUTPUT_GAIN) as f32 / VOLTS)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit::Part::{self, Capacitor as C, Diode, OpAmp, Resistor as R};
    use crate::classic::reference::{Comparison, gain_between};

    /// The whole schematic, and the node of its output.
    fn schematic([drive, tone, level]: [f32; 3]) -> (Vec<Part>, usize) {
        let drive = DRIVE * drive_taper(f64::from(drive));
        let tone = tone_taper(f64::from(tone));
        let level = f64::from(level) / 10.0;
        let transistor = |base, emitter| Part::Transistor {
            collector: 2,
            base,
            emitter,
            saturation: TRANSISTOR_SATURATION,
            forward: BETA,
            reverse: 4.0,
            pnp: false,
        };
        let op_amp = |plus, minus, out| OpAmp {
            plus,
            minus,
            out,
            bandwidth: 3e6,
            slew: 1.7e6,
            low: BIAS + RAILS.0,
            high: BIAS + RAILS.1,
        };
        let diode = |from, to| Diode {
            from,
            to,
            saturation: 2.52e-9,
            ideality: 0.0453 / THERMAL,
        };
        let parts = vec![
            Part::Input(1),
            Part::Supply(2, 9.0),
            Part::Supply(3, BIAS),
            C(1, 4, C1),
            R(4, 5, R1),
            R(3, 5, R2),
            transistor(5, 6),
            R(6, 0, R3),
            C(6, 7, C2),
            R(7, 3, R5),
            op_amp(7, 8, 9),
            C(8, 10, C3),
            R(10, 0, R4),
            C(8, 9, C4),
            R(8, 9, R6 + drive),
            diode(8, 9),
            diode(9, 8),
            R(9, 11, R8),
            C(11, 0, C5),
            R(11, 3, R9),
            R(11, 12, (TONE * tone).max(1.0)),
            R(12, 13, (TONE * (1.0 - tone)).max(1.0)),
            C(12, 14, C6),
            R(14, 0, R10),
            op_amp(11, 13, 15),
            R(13, 15, R11),
            C(15, 16, C7),
            R(16, 17, R12),
            R(17, 18, (LEVEL * (1.0 - level)).max(1.0)),
            R(18, 0, (LEVEL * level).max(1.0)),
            C(18, 19, C8),
            R(19, 3, R13),
            transistor(19, 20),
            R(20, 0, R14),
            R(20, 21, RB),
            C(21, 22, C9),
            R(22, 0, RC),
        ];
        (parts, 22)
    }

    fn compare(knobs: [f32; 3], test: impl Fn(&Comparison)) {
        let (parts, output) = schematic(knobs);
        test(&Comparison {
            id: "emerald",
            settings: &[("drive", knobs[0]), ("tone", knobs[1]), ("level", knobs[2])],
            gain: OUTPUT_GAIN,
            parts: &parts,
            output,
        });
    }

    #[test]
    fn matches_the_schematic() {
        let notes = [(110.0, 0.6), (220.0, 0.15), (440.0, 0.03)];
        for (knobs, notes) in [
            ([0.0, 5.0, 5.0], &notes[..1]),
            ([5.0, 5.0, 5.0], &notes[..]),
            ([5.0, 0.0, 10.0], &notes[1..2]),
            ([10.0, 10.0, 2.0], &notes[..]),
        ] {
            compare(knobs, |c| c.check(notes));
        }
    }

    /// As fitted to recordings of a TS808HW (<https://zenodo.org/records/24165365>).
    #[test]
    fn tone_knob_turns_like_the_real_one() {
        let real = [
            0.0, 0.02, 0.05, 0.13, 0.45, 0.55, 0.70, 0.92, 0.96, 0.99, 1.0,
        ];
        for (mark, real) in real.into_iter().enumerate() {
            // The recordings leave the fourth mark open between 0.3 and 0.6.
            let limit = if mark == 4 { 0.2 } else { 0.08 };
            let ours = tone_taper(mark as f64);
            assert!((ours - real).abs() < limit, "{mark}: {ours}");
        }
    }

    /// The published analysis: the clipping amplifier has a gain of 12 to 118,
    /// 3 dB less at 720 Hz.
    #[test]
    fn schematic_has_the_published_gain() {
        let gain = |drive, hz| {
            let (parts, _) = schematic([drive, 5.0, 5.0]);
            gain_between(&parts, (7, 9), hz)
        };
        assert!(
            (gain(0.0, 8000.0) - 21.5).abs() < 0.5,
            "{}",
            gain(0.0, 8000.0)
        );
        assert!(
            (gain(0.0, 720.0) - 18.5).abs() < 0.5,
            "{}",
            gain(0.0, 720.0)
        );
        // The capacitor over the diodes keeps it from quite reaching 41 dB.
        assert!(
            (36.0..41.5).contains(&gain(10.0, 2000.0)),
            "{}",
            gain(10.0, 2000.0)
        );
    }

    #[test]
    #[ignore = "slow and only prints"]
    fn survey() {
        for knobs in [
            [0.0, 5.0, 5.0],
            [5.0; 3],
            [5.0, 0.0, 10.0],
            [8.0, 7.0, 2.0],
            [10.0, 10.0, 5.0],
        ] {
            compare(knobs, |c| c.survey());
        }
    }
}
