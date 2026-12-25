//! Mammoth: a sustaining fuzz of four transistor stages, two of which clip.
//!
//! Follows the third version of the Electro-Harmonix Big Muff Pi (USA, about
//! 1977) as drawn and analysed by ElectroSmash, "Big Muff Pi Analysis". All
//! component values are from its schematic (R7 is missing in the parts list
//! there). It gives no transistor data; see [`SATURATION`].
//!
//! The first three stages are the same shunt-feedback amplifier. Writing the
//! currents at its base and collector, with the transistor replaced by its
//! tangent, leaves one equation: a conductance in parallel with diodes, which
//! the Wright omega function solves exactly. What remains to be iterated is
//! the mild curve of a transistor with an emitter resistor, itself an omega
//! function (see `diode.rs`), so one round per step is enough.
//!
//! The parts between the stages load the stage before them and are part of its
//! equations. Between stages, voltages are taken from the previous oversampled
//! step, so that all three can be calculated side by side. Going forwards that
//! is only a tiny delay; going backwards it concerns the voltage at a base,
//! which hardly moves, through 10k or more.
//!
//! Only while the diodes switch does this need the full oversampled rate:
//! collectors then cross their range in little more than a microsecond. In
//! between, one step does the work of two.

use std::array::from_fn;

use crate::control::Controls;
use crate::diode::Omega;
use crate::drive::{VOLTS, knob};
use crate::one_pole::OnePole;
use crate::oversample::Oversampler;
use crate::wide::Wide;
use crate::{Descriptor, Effect, Kind, ParamSpec};

static PARAMS: [ParamSpec; 3] = [
    knob("sustain", "Sustain", 5.0),
    knob("tone", "Tone", 5.0),
    knob("volume", "Volume", 5.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "mammoth",
    name: "Mammoth",
    kind: Kind::Fuzz,
    about: "Endless, violin-like sustain from four transistors in a row, with a deep scoop in the middle of its tone control.",
    inspired_by: Some("Electro-Harmonix Big Muff Pi, third version (1977)"),
    params: &PARAMS,
    create: |rate| Box::new(Mammoth::new(rate)),
};

/// Output volts to samples: unity loudness with every knob at 5.
const OUTPUT: f32 = 1.5 / VOLTS;

const SUPPLY: f64 = 9.0;
/// All three pots, all linear.
const POT: f64 = 100e3;
/// What is left of a pot's track at the end of its travel.
const POT_END: f64 = 1.0;

/// Thermal voltage at room temperature.
const THERMAL: f64 = 0.02585;
/// The schematic only asks for high-gain silicon transistors (BC239 and
/// others). These are round typical values, not measured ones. They give the
/// published resting voltages, and resistors set the gain.
const SATURATION: f64 = 1e-14;
const BETA: f64 = 400.0;
/// Emitter current per collector current.
const EMITTER: f64 = 1.0 + 1.0 / BETA;
/// 1N914, as in `diode.rs`: saturation current and thermal voltage times
/// ideality.
const DIODE_SATURATION: f64 = 2.52e-9;
const DIODE_THERMAL: f64 = 0.0453;

/// The three amplifying stages: emitter resistors R22, R21, R10, resistors from
/// base to ground R14, R20, R16, collector resistors R13, R18, R11, and the
/// feedback R9 with C10 and so on.
const EMITTER_RESISTORS: [f64; 3] = [100.0, 150.0, 150.0];
const BASE_RESISTORS: [f64; 3] = [47e3, 100e3, 100e3];
const COLLECTOR_RESISTOR: f64 = 10e3;
const FEEDBACK_RESISTOR: f64 = 470e3;
const FEEDBACK_CAPACITOR: f64 = 470e-12;
/// In series with the diodes, C6 and C7.
const DIODE_CAPACITOR: f64 = 1e-6;

/// Input, R2 and C1.
const INPUT_RESISTOR: f64 = 39e3;
const INPUT_CAPACITOR: f64 = 1e-6;
/// C4 before the sustain control and R23 below it.
const SUSTAIN_CAPACITOR: f64 = 1e-6;
const SUSTAIN_FOOT: f64 = 1e3;
/// Into both clipping stages: R19 with C5, R12 with C13.
const SERIES_RESISTOR: f64 = 10e3;
const SERIES_CAPACITOR: f64 = 100e-9;

/// Tone control: C9 and R5 pass the highs, R8 and C8 the lows, the pot blends.
const HIGH_CAPACITOR: f64 = 4e-9;
const HIGH_RESISTOR: f64 = 22e3;
const LOW_RESISTOR: f64 = 39e3;
const LOW_CAPACITOR: f64 = 10e-9;
/// C3, into the last stage.
const LAST_CAPACITOR: f64 = 100e-9;

/// Last stage: R7, R3, R4, R6 and C2.
const BIAS_TOP: f64 = 430e3;
const BIAS_BOTTOM: f64 = 100e3;
const LAST_EMITTER: f64 = 3.3e3;
const LAST_COLLECTOR: f64 = 15e3;
const OUTPUT_CAPACITOR: f64 = 100e-9;

/// Integration of the feedback capacitors. 0.5 is the trapezoidal rule, exact
/// but ringing after a jump; 1 is backward Euler, calm but a little dull. The
/// other capacitors use the latter.
const THETA: f64 = 0.65;

/// Oversampled steps are taken two at a time while no collector moves more
/// than this many volts.
const JUMP: f64 = 0.04;

/// Left and right.
type Pair = Wide;
/// The same for each of the three stages.
type Lanes = [Wide; 3];

/// A transistor with a resistor in its emitter.
#[derive(Clone, Copy, Debug)]
struct Transistor {
    /// Inverse of the emitter resistor as seen by the collector current.
    conductance: f64,
    offset: f64,
}

impl Transistor {
    fn new(emitter: f64) -> Self {
        let conductance = 1.0 / (emitter * EMITTER);
        Self {
            conductance,
            offset: (SATURATION / (conductance * THERMAL)).ln(),
        }
    }

    /// Collector current for a base voltage.
    #[inline(always)]
    fn current(&self, omega: &Omega, base: Pair) -> Pair {
        omega.wide(self.offset + base * (1.0 / THERMAL)) * (THERMAL * self.conductance)
    }

    /// Base and collector voltage of one of the three stages without a signal,
    /// for a load of `load` siemens to ground.
    fn rest(&self, omega: &Omega, base_resistor: f64, load: f64) -> [f64; 2] {
        let (supply, feedback) = (1.0 / COLLECTOR_RESISTOR, 1.0 / FEEDBACK_RESISTOR);
        let (mut low, mut high) = (0.0, 1.0);
        let mut collector = 0.0;
        for _ in 0..50 {
            let base = 0.5 * (low + high);
            let [current, _] = self.current(omega, Wide::splat(base)).get();
            collector = (SUPPLY * supply + base * feedback - current) / (supply + load + feedback);
            let spare = (collector - base) * feedback - base / base_resistor - current / BETA;
            if spare > 0.0 {
                low = base;
            } else {
                high = base;
            }
        }
        [low, collector]
    }
}

/// Conductances of everything but the feedback at each stage's base and
/// collector. They only change with the knobs.
#[derive(Clone, Copy, Debug)]
struct Around {
    base: [f64; 3],
    collector: [f64; 3],
}

/// The stages' equations with the transistors' curves replaced by tangents.
#[derive(Clone, Copy, Debug, Default)]
struct Tangents {
    /// Collector current where the tangent meets a base at 0 V.
    foot: Lanes,
    /// Resistance at the base with the collector tied to it.
    share: Lanes,
    /// Part of a current into both that leaves through the collector.
    ratio: Lanes,
    /// In parallel with the diodes.
    conductance: Lanes,
    /// Inverse of the conductance times the diodes' thermal voltage, and the
    /// logarithm of that times their saturation current.
    scale: Lanes,
    offset: Lanes,
}

/// The first stage has no diodes. There, the junction from base to collector
/// conducts when the transistor saturates. In truth part of that current takes
/// the emitter; with the base fed through 39k the difference is a few hundredths
/// of a volt.
const JUNCTIONS: [f64; 3] = [SATURATION, DIODE_SATURATION, DIODE_SATURATION];
const JUNCTION_THERMAL: [f64; 3] = [THERMAL, DIODE_THERMAL, DIODE_THERMAL];

/// The three amplifying stages.
#[derive(Clone, Copy, Debug)]
struct Stages {
    transistors: [Transistor; 3],
    /// Conductances of the feedback capacitor, and of all the feedback.
    capacitor: f64,
    feedback: f64,
    /// Volts the diodes' capacitor gains per amp in one step.
    charge: f64,
}

#[derive(Clone, Copy, Debug, Default)]
struct StagesState {
    base: Lanes,
    /// From base to collector.
    across: Lanes,
    /// Over the capacitors in series with the diodes; zero in the first stage.
    held: Lanes,
    /// Current through the feedback capacitors.
    displaced: Lanes,
}

impl StagesState {
    #[inline(always)]
    fn collector(&self, stage: usize) -> Pair {
        self.base[stage] + self.across[stage]
    }
}

impl Stages {
    fn new(inner: f64) -> Self {
        let capacitor = FEEDBACK_CAPACITOR * inner / THETA;
        Self {
            transistors: EMITTER_RESISTORS.map(Transistor::new),
            capacitor,
            feedback: capacitor + 1.0 / FEEDBACK_RESISTOR,
            charge: 1.0 / (DIODE_CAPACITOR * inner),
        }
    }

    /// The transistors' tangents around some base voltages.
    #[inline(always)]
    fn tangents(&self, omega: &Omega, base: Lanes, around: &Around) -> Tangents {
        const THERMALS: [f64; 3] = [1.0 / THERMAL, 1.0 / DIODE_THERMAL, 1.0 / DIODE_THERMAL];
        let t = &self.transistors;
        let (gb, gc) = (around.base, around.collector);
        let w: Lanes = from_fn(|i| omega.wide(t[i].offset + base[i] * (1.0 / THERMAL)));
        // The slope is c / n.
        let n = w.map(|w| 1.0 + w);
        let c: Lanes = from_fn(|i| w[i] * t[i].conductance);
        // `share` is n / d and `conductance` is e / d. One division does for all.
        let d: Lanes = from_fn(|i| n[i] * (gb[i] + gc[i]) + c[i] * EMITTER);
        let e: Lanes =
            from_fn(|i| (n[i] * gb[i] + c[i] * (1.0 / BETA)) * gc[i] + d[i] * self.feedback);
        let ne: Lanes = from_fn(|i| n[i] * e[i]);
        let inverse: Lanes = from_fn(|i| 1.0 / (ne[i] * d[i]));
        let below_d: Lanes = from_fn(|i| ne[i] * inverse[i]);
        let scale: Lanes = from_fn(|i| d[i] * d[i] * n[i] * inverse[i] * THERMALS[i]);
        Tangents {
            foot: from_fn(|i| c[i] * (THERMAL - d[i] * e[i] * inverse[i] * base[i])),
            share: from_fn(|i| n[i] * below_d[i]),
            ratio: from_fn(|i| (n[i] * gc[i] + c[i]) * below_d[i]),
            conductance: from_fn(|i| e[i] * below_d[i]),
            scale,
            offset: from_fn(|i| ln(scale[i] * JUNCTIONS[i])),
        }
    }

    /// Advances one step. `sources` flow into the bases, `loads` out of the
    /// collectors, both as if those were at 0 V; `around` has the rest.
    #[inline(always)]
    fn tick(
        &self,
        omega: &Omega,
        state: &mut StagesState,
        t: &Tangents,
        around: &Around,
        sources: Lanes,
        loads: Lanes,
    ) {
        /// Part of its previous current that a feedback capacitor keeps.
        const MEMORY: f64 = 1.0 / THETA - 1.0;
        let held = state.held;

        // Eliminating the base leaves a total current for the feedback path.
        let stored: Lanes =
            from_fn(|i| state.across[i] * self.capacitor + state.displaced[i] * MEMORY);
        let into_collector: Lanes =
            from_fn(|i| SUPPLY / COLLECTOR_RESISTOR - loads[i] + stored[i] - t.foot[i]);
        let sum: Lanes =
            from_fn(|i| sources[i] - stored[i] - t.foot[i] * (1.0 / BETA) + into_collector[i]);
        // The diodes start to conduct around `held`.
        let current: Lanes =
            from_fn(|i| into_collector[i] - t.ratio[i] * sum[i] - t.conductance[i] * held[i]);
        let sign: Lanes = from_fn(|i| match i {
            0 => Wide::splat(-1.0),
            _ => current[i].sign(),
        });
        let p: Lanes = from_fn(|i| (current[i] * sign[i] + JUNCTIONS[i]) * t.scale[i]);
        let w: Lanes = from_fn(|i| omega.wide(t.offset[i] + p[i]));
        let v: Lanes = from_fn(|i| (p[i] - w[i]) * JUNCTION_THERMAL[i] * sign[i]);

        state.across = from_fn(|i| held[i] + v[i]);
        state.displaced = from_fn(|i| state.across[i] * self.capacitor - stored[i]);
        state.base = from_fn(|i| (sum[i] - around.collector[i] * state.across[i]) * t.share[i]);
        for i in 1..3 {
            state.held[i] = held[i] + (current[i] - t.conductance[i] * v[i]) * self.charge;
        }
    }
}

/// Natural logarithm of positive, normal numbers, to about 1e-7. Unlike the
/// library's it needs no calls, so it does not hold up the rest.
#[inline(always)]
fn ln(x: Wide) -> Wide {
    /// Bits of 1 and of √½.
    const ONE: u64 = 1023 << 52;
    const ROOT: u64 = 0x3FE6_A09E_667F_3BCD;
    const MANTISSA: u64 = (1 << 52) - 1;
    /// 2^52, whose last bits count ones.
    const SHIFT: f64 = 4_503_599_627_370_496.0;
    // Splits x into 2^exponent times a number between √½ and √2.
    let bits = x.get().map(|x| x.to_bits().wrapping_add(ONE - ROOT));
    let exponent = Wide::new(bits.map(|b| f64::from_bits(SHIFT.to_bits() | (b >> 52))));
    let m = Wide::new(bits.map(|b| f64::from_bits((b & MANTISSA) + ROOT)));
    let s = (m - 1.0) / (m + 1.0);
    let q = s * s;
    let series = 2.0 + q * (2.0 / 3.0 + q * (2.0 / 5.0 + q * (2.0 / 7.0)));
    (exponent - (SHIFT + 1023.0)) * std::f64::consts::LN_2 + s * series
}

/// A resistor and capacitor in series. `held` is the capacitor's voltage.
#[derive(Clone, Copy, Debug)]
struct Series {
    conductance: f64,
    charge: f64,
}

impl Series {
    fn new(resistor: f64, capacitor: f64, inner: f64) -> Self {
        let charge = 1.0 / (capacitor * inner);
        Self {
            conductance: 1.0 / (resistor + charge),
            charge,
        }
    }

    /// Moves `held` one step and returns the current for `volts` over both.
    #[inline(always)]
    fn tick(&self, held: &mut Pair, volts: Pair) -> Pair {
        let current = (volts - *held) * self.conductance;
        *held = *held + current * self.charge;
        current
    }
}

/// The last stage, which never comes near either end of its range.
#[derive(Clone, Copy, Debug)]
struct Last {
    transistor: Transistor,
    /// Base voltage and collector current without a signal.
    rest: f64,
    current: f64,
    /// Input resistance.
    load: f64,
}

impl Last {
    fn new(omega: &Omega) -> Self {
        let transistor = Transistor::new(LAST_EMITTER);
        let divider = 1.0 / (1.0 / BIAS_TOP + 1.0 / BIAS_BOTTOM);
        let open = SUPPLY * divider / BIAS_TOP;
        // The base current pulls the divider down a little.
        let mut rest = open;
        for _ in 0..20 {
            rest = open - transistor.current(omega, Wide::splat(rest)).get()[0] / BETA * divider;
        }
        let [current, more] = transistor
            .current(omega, Wide::new([rest, rest + 1e-3]))
            .get();
        Self {
            transistor,
            rest,
            current,
            load: 1.0 / (1.0 / divider + (more - current) / 1e-3 / BETA),
        }
    }
}

/// Everything that does not depend on the knobs.
#[derive(Clone, Copy, Debug)]
struct Parts {
    stages: Stages,
    input: Series,
    /// C5 and R19, or C13 and R12.
    series: Series,
    sustain_charge: f64,
    /// Conductances of the tone control's capacitors, C9 and C8.
    high: f64,
    low: f64,
    into_last: Series,
    last: Last,
}

impl Parts {
    fn new(omega: &Omega, inner: f64) -> Self {
        let last = Last::new(omega);
        Self {
            stages: Stages::new(inner),
            input: Series::new(INPUT_RESISTOR, INPUT_CAPACITOR, inner),
            series: Series::new(SERIES_RESISTOR, SERIES_CAPACITOR, inner),
            sustain_charge: 1.0 / (SUSTAIN_CAPACITOR * inner),
            high: HIGH_CAPACITOR * inner,
            low: LOW_CAPACITOR * inner,
            into_last: Series::new(last.load, LAST_CAPACITOR, inner),
            last,
        }
    }

    /// Volts at the high end, the low end and the wiper of the tone pot per amp
    /// fed into each: the inverse of a symmetric matrix, as hh, hl, hw, ll, lw,
    /// ww. Any mixture of two of these is as stable as they are, so they may be
    /// interpolated.
    fn tone(&self, knob: f64) -> [f64; 6] {
        let up = 1.0 / (POT * (1.0 - knob) + POT_END);
        let down = 1.0 / (POT * knob + POT_END);
        let h = self.high + 1.0 / HIGH_RESISTOR + up;
        let l = self.low + 1.0 / LOW_RESISTOR + down;
        let w = self.into_last.conductance + up + down;
        let scale = 1.0 / (h * l * w - up * up * l - down * down * h);
        [
            (l * w - down * down) * scale,
            up * down * scale,
            up * l * scale,
            (h * w - up * up) * scale,
            down * h * scale,
            h * l * scale,
        ]
    }
}

/// What the knobs set, for one frame.
struct Knobs {
    /// Conductance from the first collector to the sustain wiper.
    up: f64,
    /// Inverse of everything connected to that wiper.
    share: f64,
    tone: [f64; 6],
    /// Volts at the high and low end of the tone pot per volt at the collector.
    high_slope: f64,
    low_slope: f64,
    around: Around,
}

impl Knobs {
    /// From the first eight of [`coefficients`].
    #[inline(always)]
    fn new(parts: &Parts, c: [f64; 8]) -> Self {
        let [up, down, hh, hl, hw, ll, lw, ww] = c;
        let series = parts.series.conductance;
        let share = 1.0 / (up + down + series);
        let high_slope = hh * parts.high + hl / LOW_RESISTOR;
        let low_slope = hl * parts.high + ll / LOW_RESISTOR;
        let loads = [
            up * (1.0 - up * share),
            series,
            parts.high * (1.0 - high_slope) + (1.0 - low_slope) / LOW_RESISTOR,
        ];
        let sources = [
            parts.input.conductance,
            series * (1.0 - series * share),
            series,
        ];
        Self {
            up,
            share,
            tone: [hh, hl, hw, ll, lw, ww],
            high_slope,
            low_slope,
            around: Around {
                base: from_fn(|i| sources[i] + 1.0 / BASE_RESISTORS[i]),
                collector: loads.map(|g| g + 1.0 / COLLECTOR_RESISTOR),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct State {
    stages: StagesState,
    /// Voltages over the coupling capacitors, in signal order.
    input: Pair,
    sustain: Pair,
    into_second: Pair,
    into_third: Pair,
    high: Pair,
    low: Pair,
    into_last: Pair,
}

impl State {
    /// Everything settled, no signal.
    fn rest(stages: &Stages, omega: &Omega, tone: f64) -> Self {
        // R8, the pot and R5 lead from the third collector to ground.
        let path = LOW_RESISTOR + POT + 2.0 * POT_END + HIGH_RESISTOR;
        let loads = [0.0, 0.0, 1.0 / path];
        let rest: [[f64; 2]; 3] =
            from_fn(|i| stages.transistors[i].rest(omega, BASE_RESISTORS[i], loads[i]));
        let [first, second, third] = rest;
        let current = third[1] / path;
        let high = current * HIGH_RESISTOR;
        let bases = rest.map(|[base, _]| Wide::splat(base));
        let across = rest.map(|[base, collector]| collector - base);
        Self {
            stages: StagesState {
                base: bases,
                across: across.map(Wide::splat),
                held: [0.0, across[1], across[2]].map(Wide::splat),
                displaced: Lanes::default(),
            },
            input: Wide::splat(-first[0]),
            sustain: Wide::splat(first[1]),
            into_second: Wide::splat(-second[0]),
            into_third: Wide::splat(second[1] - third[0]),
            high: Wide::splat(third[1] - high),
            low: Wide::splat(third[1] - current * LOW_RESISTOR),
            into_last: Wide::splat(high + current * (POT * (1.0 - tone) + POT_END)),
        }
    }

    /// One step from volts at the input to the last collector.
    #[inline(always)]
    fn tick(
        &mut self,
        parts: &Parts,
        omega: &Omega,
        knobs: &Knobs,
        tangents: &Tangents,
        input: Pair,
    ) -> Pair {
        let &Knobs {
            up,
            share,
            tone,
            high_slope,
            low_slope,
            ..
        } = knobs;
        let [hh, hl, hw, ll, lw, ww] = tone;
        let series = parts.series.conductance;
        let r8 = 1.0 / LOW_RESISTOR;
        let first = self.stages.collector(0);
        let second = self.stages.collector(1);
        let bases = self.stages.base;

        // The sustain wiper, but for what the second base adds, and the current
        // into the control, but for what the first collector adds.
        let driven = (first - self.sustain) * up;
        let wiper = (driven + self.into_second * series) * share;
        let sustain_load = {
            let lower = (bases[1] + self.into_second) * series;
            up * ((up * self.sustain - lower) * share - self.sustain)
        };
        // The ends of the tone pot, but for what the third collector adds.
        let last = self.into_last * parts.into_last.conductance;
        let high = hl * parts.low * self.low - hh * parts.high * self.high + hw * last;
        let low = ll * parts.low * self.low - hl * parts.high * self.high + lw * last;

        let from_input = (input - self.input) * parts.input.conductance;
        let from_sustain = (wiper - self.into_second) * series;
        let from_second = (second - self.into_third) * series;
        let second_load = -(self.into_third + bases[2]) * series;
        let tone_load = -parts.high * (high + self.high) - r8 * low;
        let sources = [from_input, from_sustain, from_second];
        let loads = [sustain_load, second_load, tone_load];
        parts.stages.tick(
            omega,
            &mut self.stages,
            tangents,
            &knobs.around,
            sources,
            loads,
        );

        // Now the coupling capacitors.
        let bases = self.stages.base;
        let third = self.stages.collector(2);
        parts.input.tick(&mut self.input, input - bases[0]);
        let wiper = wiper + bases[1] * series * share;
        self.sustain = self.sustain + (driven - wiper * up) * parts.sustain_charge;
        parts.series.tick(&mut self.into_second, wiper - bases[1]);
        parts.series.tick(&mut self.into_third, second - bases[2]);
        let wiper = hw * parts.high * (third - self.high)
            + lw * (r8 * third + parts.low * self.low)
            + ww * last;
        self.high = third - high - high_slope * third;
        self.low = low + low_slope * third;
        let into_last = parts.into_last.tick(&mut self.into_last, wiper);

        let base = parts.last.rest + into_last * parts.last.load;
        let current = parts.last.transistor.current(omega, base);
        (parts.last.current - current) * LAST_COLLECTOR
    }

    /// Whether a collector has moved far since `before`.
    #[inline(always)]
    fn jumped(&self, before: &Self) -> bool {
        (0..3).any(|i| {
            let [l, r] = (self.stages.collector(i) - before.stages.collector(i)).get();
            (l.abs() > JUMP) | (r.abs() > JUMP)
        })
    }
}

/// The circuit at the oversampled rate, two samples at a time.
#[derive(Clone, Copy, Debug, Default)]
struct Stepper {
    state: State,
    /// Whether no collector is jumping.
    calm: bool,
    /// For long steps; good for two of them, as little changes meanwhile.
    tangents: Tangents,
    fresh: bool,
    /// First input of a pair, if it is waiting for the second.
    waiting: Option<Pair>,
    /// Outputs of the last pair.
    output: [Pair; 2],
}

impl Stepper {
    /// `long` and `short` are the parts and knobs for steps of two samples and
    /// of one. The output is two samples late.
    #[inline(always)]
    fn tick(
        &mut self,
        omega: &Omega,
        long: (&Parts, &Knobs),
        short: (&Parts, &Knobs),
        input: Pair,
    ) -> Pair {
        let Some(first) = self.waiting.take() else {
            self.waiting = Some(input);
            return self.output[0];
        };
        let late = self.output[1];
        let start = self.state;
        if self.calm {
            let (parts, knobs) = long;
            if !self.fresh {
                let bases = start.stages.base;
                self.tangents = parts.stages.tangents(omega, bases, &knobs.around);
            }
            self.fresh = !self.fresh;
            let end = self.state.tick(parts, omega, knobs, &self.tangents, input);
            self.output = [(late + end) * 0.5, end];
            self.calm = !self.state.jumped(&start);
            if self.calm {
                return late;
            }
            self.state = start;
        }
        let (parts, knobs) = short;
        self.output = [first, input].map(|x| {
            let bases = self.state.stages.base;
            let tangents = parts.stages.tangents(omega, bases, &knobs.around);
            self.state.tick(parts, omega, knobs, &tangents, x)
        });
        self.calm = !self.state.jumped(&start);
        self.fresh = false;
        late
    }
}

struct Mammoth {
    omega: Omega,
    /// For steps of two oversampled samples and of one.
    parts: [Parts; 2],
    controls: Controls<3, 17>,
    oversampler: Oversampler,
    stepper: Stepper,
    output: OnePole,
    output_coefficient: f32,
}

impl Mammoth {
    fn new(rate: f32) -> Self {
        let oversampler = Oversampler::new(rate);
        let omega = Omega::new();
        let inner = f64::from(rate * oversampler.factor());
        let parts = [0.5, 1.0].map(|n| Parts::new(&omega, inner * n));
        let output_hz = 1.0 / (std::f64::consts::TAU * (LAST_COLLECTOR + POT) * OUTPUT_CAPACITOR);
        let mut mammoth = Self {
            controls: Controls::new(&PARAMS, rate, |p| coefficients(p, &parts)),
            stepper: Stepper::default(),
            omega,
            parts,
            oversampler,
            output: OnePole::default(),
            output_coefficient: OnePole::coefficient(output_hz as f32, rate),
        };
        mammoth.reset();
        mammoth
    }
}

/// Eight values each for [`Knobs::new`] for both lengths of step, then the
/// output gain.
fn coefficients([sustain, tone, volume]: [f32; 3], parts: &[Parts; 2]) -> [f32; 17] {
    let sustain = f64::from(sustain) / 10.0;
    let [long, short] = parts.map(|parts| {
        let up = 1.0 / (POT * (1.0 - sustain) + POT_END + parts.sustain_charge);
        let down = 1.0 / (POT * sustain + POT_END + SUSTAIN_FOOT);
        let [hh, hl, hw, ll, lw, ww] = parts.tone(f64::from(tone) / 10.0);
        [up, down, hh, hl, hw, ll, lw, ww].map(|c| c as f32)
    });
    let loaded = (POT / (POT + LAST_COLLECTOR)) as f32;
    from_fn(|i| match i {
        0..8 => long[i],
        8..16 => short[i - 8],
        _ => volume / 10.0 * loaded * OUTPUT,
    })
}

impl Effect for Mammoth {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap(|p| coefficients(p, &self.parts));
        self.oversampler.reset();
        let tone = f64::from(self.controls.values()[1]) / 10.0;
        self.stepper = Stepper {
            state: State::rest(&self.parts[0].stages, &self.omega, tone),
            ..Stepper::default()
        };
        self.output = OnePole::default();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            let c = self.controls.tick(|p| coefficients(p, &self.parts));
            let volume = c[16];
            let [long, short] = &self.parts;
            let knobs = Knobs::new(long, from_fn(|i| f64::from(c[i])));
            let short_knobs = Knobs::new(short, from_fn(|i| f64::from(c[8 + i])));
            let amplified = self.oversampler.process([*l * VOLTS, *r * VOLTS], |x| {
                self.stepper
                    .tick(
                        &self.omega,
                        (long, &knobs),
                        (short, &short_knobs),
                        Wide::new(x.map(f64::from)),
                    )
                    .get()
                    .map(|v| v as f32)
            });
            let out = self.output.high(self.output_coefficient, amplified);
            [*l, *r] = out.map(|v| v * volume);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::Comparison;
    use super::*;
    use crate::circuit::{Circuit, Node, Part};
    use crate::measure::{alias_level, chord, db, effect, loudness, run, sine, tone_level};

    const RATE: f32 = 48_000.0;
    const OUT: Node = 24;
    /// Collectors of the first three stages.
    const COLLECTORS: [Node; 3] = [4, 10, 16];

    /// The whole schematic, with the pots split at their wipers.
    fn schematic([sustain, tone, volume]: [f64; 3]) -> Vec<Part> {
        let mut parts = vec![Part::Supply(1, SUPPLY), Part::Input(2)];
        // Base, collector, emitter and the far side of the diodes' capacitor.
        let mut stage = |[b, c, e, d]: [Node; 4], emitter: f64, collector: f64| {
            parts.extend([
                Part::Resistor(1, c, collector),
                Part::Resistor(e, 0, emitter),
                Part::Transistor {
                    collector: c,
                    base: b,
                    emitter: e,
                    saturation: SATURATION,
                    forward: BETA,
                    reverse: 4.0,
                    pnp: false,
                },
            ]);
            if emitter < 1e3 {
                parts.extend([Part::Resistor(c, b, 470e3), Part::Capacitor(c, b, 470e-12)]);
            }
            if d > 0 {
                parts.push(Part::Capacitor(d, b, 1e-6));
                for (from, to) in [(c, d), (d, c)] {
                    parts.push(Part::Diode {
                        from,
                        to,
                        saturation: DIODE_SATURATION,
                        ideality: DIODE_THERMAL / THERMAL,
                    });
                }
            }
        };
        stage([3, 4, 5, 0], 100.0, 10e3);
        stage([9, 10, 11, 12], 150.0, 10e3);
        stage([15, 16, 17, 18], 150.0, 10e3);
        stage([21, 22, 23, 0], 3.3e3, 15e3);
        let up = |knob: f64| POT * (1.0 - knob / 10.0) + POT_END;
        let down = |knob: f64| POT * knob / 10.0 + POT_END;
        parts.extend([
            // Input.
            Part::Resistor(2, 6, 39e3),
            Part::Capacitor(6, 3, 1e-6),
            Part::Resistor(3, 0, 47e3),
            // Sustain.
            Part::Capacitor(4, 7, 1e-6),
            Part::Resistor(7, 8, up(sustain)),
            Part::Resistor(8, 0, down(sustain) + 1e3),
            Part::Capacitor(8, 13, 100e-9),
            Part::Resistor(13, 9, 10e3),
            Part::Resistor(9, 0, 100e3),
            // Between the clipping stages.
            Part::Capacitor(10, 14, 100e-9),
            Part::Resistor(14, 15, 10e3),
            Part::Resistor(15, 0, 100e3),
            // Tone.
            Part::Capacitor(16, 19, 4e-9),
            Part::Resistor(19, 0, 22e3),
            Part::Resistor(16, 20, 39e3),
            Part::Capacitor(20, 0, 10e-9),
            Part::Resistor(19, 25, up(tone)),
            Part::Resistor(25, 20, down(tone)),
            Part::Capacitor(25, 21, 100e-9),
            // Output.
            Part::Resistor(1, 21, 430e3),
            Part::Resistor(21, 0, 100e3),
            Part::Capacitor(22, 26, 100e-9),
            Part::Resistor(26, OUT, up(volume)),
            Part::Resistor(OUT, 0, down(volume)),
        ]);
        parts
    }

    fn compare(knobs: [f32; 3], mut check: impl FnMut(&Comparison)) {
        let [sustain, tone, volume] = knobs;
        check(&Comparison {
            id: "mammoth",
            settings: &[("sustain", sustain), ("tone", tone), ("volume", volume)],
            parts: &schematic(knobs.map(f64::from)),
            output: OUT,
            volts: [1.0 / OUTPUT, VOLTS],
        });
    }

    #[test]
    fn logarithm_is_accurate() {
        for i in -120..120 {
            let x = 1.21_f64.powi(i);
            assert!((ln(Wide::splat(x)).get()[0] - x.ln()).abs() < 2e-7, "{x}");
        }
    }

    /// Resting voltages printed on the schematic, and this model's own.
    #[test]
    fn rests_where_the_schematic_says() {
        let circuit = Circuit::new(&schematic([5.0; 3]), 384e3);
        let near = |node: Node, volts: f64, within: f64| {
            let v = circuit.voltage(node);
            println!("node {node}: {v:.3} V, published {volts}");
            assert!(
                (v - volts).abs() < within,
                "node {node}: {v} V, not {volts}"
            );
        };
        for (node, volts) in COLLECTORS.into_iter().zip([7.0, 4.4, 4.4]) {
            near(node, volts, 0.5);
        }
        for (node, volts) in [(3, 0.6), (9, 0.7), (15, 0.7), (21, 1.6), (22, 4.4)] {
            near(node, volts, 0.3);
        }
        let mammoth = Mammoth::new(RATE);
        let state = mammoth.stepper.state;
        for (stage, node) in COLLECTORS.into_iter().enumerate() {
            let own = state.stages.collector(stage).get()[0];
            let v = circuit.voltage(node);
            assert!((own - v).abs() < 0.02, "node {node}: {own}, not {v}");
        }
    }

    /// Gains of the clipping and last stages in the middle of the band, and of
    /// the tone control on its own at its dip, as the analysis gives them. This
    /// checks the simulation, not the model. The published figures are rounded
    /// hand calculations; the last stage's leaves out the volume knob's load.
    #[test]
    fn schematic_has_the_published_gains() {
        let stack = [
            Part::Input(1),
            Part::Capacitor(1, 2, HIGH_CAPACITOR),
            Part::Resistor(2, 0, HIGH_RESISTOR),
            Part::Resistor(1, 3, LOW_RESISTOR),
            Part::Capacitor(3, 0, LOW_CAPACITOR),
            Part::Resistor(2, 4, 50e3),
            Part::Resistor(4, 3, 50e3),
        ];
        let whole = schematic([10.0, 5.0, 5.0]);
        for (parts, from, to, hz, published) in [
            (&whole[..], 8, 10, 300.0, 23.4),
            (&whole, 10, 16, 300.0, 25.2),
            (&whole, 25, 22, 300.0, 13.0),
            (&stack, 1, 4, 1000.0, -13.5),
        ] {
            let mut circuit = Circuit::new(parts, 192e3);
            let rest = [from, to].map(|node| circuit.voltage(node));
            let mut seen = [Vec::new(), Vec::new()];
            for x in sine(hz, 1e-5, 192e3, 20_000) {
                circuit.tick(f64::from(x), to);
                seen[0].push((circuit.voltage(from) - rest[0]) as f32);
                seen[1].push((circuit.voltage(to) - rest[1]) as f32);
            }
            let [before, after] = seen.map(|v| db(tone_level(&v, hz, 192e3)));
            let gain = after - before;
            println!("node {from} to {to}: {gain:.1} dB, published {published}");
            assert!((gain - published).abs() < 1.5, "{from} to {to}: {gain}");
        }
    }

    #[test]
    fn response_matches_the_schematic() {
        for knobs in [[5.0, 5.0, 5.0], [0.0, 0.0, 10.0], [10.0, 10.0, 3.0]] {
            compare(knobs, |c| {
                let error = c.response_error(2e-6);
                assert!(error < 1.0, "{knobs:?}: {error} dB");
            });
        }
    }

    #[test]
    fn harmonics_match_the_schematic() {
        for (knobs, hz, volts) in [
            ([5.0, 5.0, 5.0], 110.0, 0.03),
            ([5.0, 5.0, 5.0], 220.0, 0.15),
            ([0.0, 5.0, 5.0], 220.0, 0.6),
            ([10.0, 10.0, 5.0], 440.0, 0.6),
            ([10.0, 0.0, 5.0], 440.0, 0.15),
        ] {
            compare(knobs, |c| {
                let error = c.harmonics_error(hz, volts);
                assert!(error < 2.0, "{knobs:?}, {hz} Hz, {volts} V: {error} dB");
            });
        }
    }

    /// Every combination; too slow to run each time.
    #[test]
    #[ignore = "takes a minute"]
    fn everything_matches_the_schematic() {
        let mut worst = [0.0_f32; 2];
        for sustain in [0.0, 5.0, 10.0] {
            for tone in [0.0, 5.0, 10.0] {
                compare([sustain, tone, 5.0], |c| {
                    worst[0] = worst[0].max(c.response_error(2e-6));
                    for hz in [110.0, 220.0, 440.0] {
                        for volts in [0.03, 0.15, 0.6] {
                            worst[1] = worst[1].max(c.harmonics_error(hz, volts));
                        }
                    }
                });
            }
        }
        println!("worst response and harmonics: {worst:?} dB");
        assert!(worst[0] < 1.0 && worst[1] < 2.0);
    }

    #[test]
    fn aliases_are_60_db_below_the_note() {
        for rate in [44_100.0, 48_000.0] {
            for (hz, amplitude) in [(659.3, 1.0), (1318.5, 1.0), (1318.5, 0.2)] {
                let settings = [("sustain", 10.0), ("tone", 10.0)];
                let input = sine(hz, amplitude, rate, 60_000);
                let output = run(&mut *effect("mammoth", rate, &settings), &input);
                let level = alias_level(&output, hz, rate);
                println!("{level} dB, {hz} Hz at {rate}");
                assert!(level < -60.0, "{level} dB, {hz} Hz at {rate}");
            }
        }
    }

    #[test]
    fn defaults_keep_the_loudness() {
        let input = chord(0.3, RATE);
        let output = run(&mut *effect("mammoth", RATE, &[]), &input);
        let change = loudness(&output, RATE) - loudness(&input, RATE);
        println!("{change} dB");
        assert!(change.abs() < 1.0, "{change} dB");
    }

    #[test]
    fn silence_stays_silent() {
        let settings = [("sustain", 10.0), ("volume", 10.0)];
        let output = run(&mut *effect("mammoth", RATE, &settings), &[0.0; 9600]);
        let peak = output.iter().fold(0.0_f32, |m, x| m.max(x.abs()));
        assert!(peak < 1e-5, "{peak}");
    }

    /// For comparison, `overdrive` takes about a third of this.
    #[test]
    #[ignore = "prints the time it takes; use --release"]
    fn cost() {
        crate::classic::testing::print_cost("mammoth", &[("sustain", 10.0)]);
    }
}
