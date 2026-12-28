//! Two-stage distortion after the Boss DS-1 of 1978, in its later version with
//! a standard op-amp.
//!
//! A transistor amplifies 57 times and already clips against its supply,
//! differently on either side. An op-amp adds up to 27 dB and ramps between its
//! own rails, silicon diodes clip what is left, and a passive tone control
//! blends a low-pass with a high-pass that leave a dip at 500 Hz between them.
//!
//! The model solves the published schematic step by step. Only the transistor
//! needs iteration. Left out: the small distortion of the input and output
//! followers, and the bandwidth of the first op-amp, which only buffers.
//!
//! Sources: component values from the ElectroSmash analysis of the DS-1
//! (archived January 2024); topology and transistor parameters from D. T. Yeh,
//! "Digital implementation of musical distortion circuits by analysis and
//! simulation", Stanford, 2009, sections 2.3 and 5.3. Where the two disagree on
//! the gain stage (Yeh: 250 pF and 1 µF, ElectroSmash: 100 pF and 0.47 µF) the
//! values are ElectroSmash's, which belong to this version. Op-amp figures are
//! from the data sheet of New Japan Radio's NJM2904.
//!
//! Most values below are not the printed ones, which the comments give. They were found
//! by comparing the model with two captures of a real pedal, neural networks that do not
//! state their own error (DS-1 by Keith B,
//! <https://github.com/pelennor2170/NAM_models>). The error on guitar playing that was
//! not used for it went from 25 to 3 %, half of it above 12 kHz, where such captures
//! are least to be trusted. The values stand for the tolerances of the parts and for
//! what the schematic leaves out, so a single one of them need not be what that pedal
//! has inside.

use std::array::from_fn;

use super::stages::{Branch, OpAmp, Two, damped};
use crate::control::Controls;
use crate::diode::{DiodePair, Omega};
use crate::drive::{VOLTS, knob};
use crate::one_pole::OnePole;
use crate::oversample::Oversampler;
use crate::table::limit;
use crate::{Descriptor, Effect, Kind, ParamSpec};

static PARAMS: [ParamSpec; 3] = [
    knob("tone", "Tone", 5.0),
    knob("level", "Level", 3.25),
    knob("dist", "Dist", 4.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "summit",
    name: "Summit",
    kind: Kind::Distortion,
    about: "Bright, hard-edged distortion with a scooped tone control. Made for a clean amp.",
    inspired_by: Some("Boss DS-1 Distortion (1978)"),
    params: &PARAMS,
    create: |rate| Box::new(Summit::new(rate)),
};

const SUPPLY: f64 = 9.0;
/// The virtual ground of everything after the transistor. 4.5 V printed.
const BIAS: f64 = 6.17;

/// Input capacitor (47 nF) with the bias resistor (470 kΩ) and the follower.
const INPUT_HZ: f32 = 8.8;
/// Gain and output resistance of the input follower. 92 ohms by the data sheet.
const FOLLOWER_GAIN: f32 = 0.991;
const FOLLOWER_RESISTANCE: f64 = 329.0;

/// Two capacitors in series lead to the transistor, with a resistor to the bias
/// between them that only matters below 10 Hz. 0.47 uF and 47 nF printed.
const COUPLING: [f64; 2] = [0.47e-6, 34.3e-9];
const COUPLING_HZ: f32 = 3.4;
const BASE_RESISTOR: f64 = 100e3;
/// Printed: 470 kilohms and 250 pF, 10 kilohms, and 22 ohms.
const SHUNT: (f64, f64) = (679e3, 255e-12);
const COLLECTOR_RESISTOR: f64 = 8.49e3;
const EMITTER_RESISTOR: f64 = 14.0;
const SATURATION: f64 = 1.27e-14;
const FORWARD: f64 = 129.0;
const REVERSE: f64 = 0.1;
const THERMAL: f64 = 0.02585;

/// Printed: 100 kilohms and 68 nF.
const NEXT: (f64, f64) = (210e3, 72.7e-9);
/// In series with a diode that keeps the op-amp's input above ground. Its
/// current charges the capacitor, which makes loud notes more lopsided. 47 kilohms printed.
const PROTECTION: f64 = 53.8e3;

const POT: f64 = 100e3;
const POT_END: f64 = 10.0;
/// Printed: 100 pF, then 4.7 kilohms and 0.47 uF.
const FEEDBACK_CAPACITOR: f64 = 45.1e-12;
const LEG: (f64, f64) = (2.67e3, 595e-9);
/// By the data sheet: 0.6 MHz and 0.5 V/us.
const BANDWIDTH: f64 = 863e3;
const SLEW: f64 = 1.05e6;
/// How far the output swings around the virtual ground.
const RAILS: [f64; 2] = [-3.28, 3.88];

/// Printed: 2.2 kilohms and 0.47 uF, then 10 nF.
const CLIPPER: (f64, f64) = (4.28e3, 242e-9);
const CLIPPER_CAPACITOR: f64 = 17.6e-9;

/// Printed: 2.2 kilohms and 22 nF, twice 6.8 kilohms, and 0.1 uF.
const TREBLE: (f64, f64) = (3.12e3, 20.9e-9);
const TREBLE_LOAD: f64 = 8.58e3;
const BASS_RESISTOR: f64 = 6.24e3;
const BASS_CAPACITOR: f64 = 110e-9;
const TONE_POT: f64 = 20e3;

/// Bias resistors of the output follower with its base, and the 10k before it.
const OUTPUT_LOAD: f64 = 391e3;
const OUTPUT_RESISTOR: f64 = 10e3;
const OUTPUT_HZ: f32 = 8.4;
/// The output follower, then 1k into 100k.
const OUTPUT_GAIN: f64 = 0.992 * 100.0 / 101.0;

/// Makes the default settings about as loud as the bypassed signal.
const OUTPUT: f32 = 3.9;

/// The booster: a common-emitter transistor with feedback from collector to
/// base. Voltages are against ground.
struct Booster {
    /// Resting voltages of base and collector.
    rest: [f64; 2],
    coupling: Branch,
    /// Conductance over a step of the capacitor from collector to base.
    shunt: f64,
    next: Branch,
    /// Current into the collector from the supply and the bias.
    supply: f64,
    protection: DiodePair,
    /// Voltages of base and collector per amp into either.
    transfer: [[f64; 2]; 2],
    /// Falls of the same voltages per amp of forward and reverse transport
    /// current.
    drop: [[f64; 2]; 2],
    /// Falls of the base-emitter and base-collector voltages per amp of
    /// forward and reverse transport current.
    fall: [[f64; 2]; 2],
    /// ln(Is a / Vt), where `a` is the first of those falls.
    offset: f64,
}

#[derive(Clone, Copy)]
struct BoosterState {
    coupling: Two,
    shunt: Two,
    next: Two,
    /// By how much the protection diode lifted the output in the last step.
    /// The capacitor is far too large to notice the delay.
    lift: Two,
    /// Base-emitter and base-collector voltages.
    junctions: [Two; 2],
}

impl Booster {
    /// Most Newton steps for each time step. One or two are enough except on the
    /// edges of clipped waves.
    const ROUNDS: usize = 6;
    /// Volts by which a step may still move a junction, a small part of the
    /// thermal voltage.
    const SETTLED: f64 = 2e-3;

    fn new(rate: f64) -> Self {
        let [first, second] = COUPLING;
        let farads = first * second / (first + second);
        let coupling = Branch::new(FOLLOWER_RESISTANCE, farads, rate);
        let shunt = damped(SHUNT.1, rate);
        let next = Branch::new(NEXT.0, NEXT.1, rate);

        let through = shunt + 1.0 / SHUNT.0;
        let at_base = coupling.g + 1.0 / BASE_RESISTOR + through;
        let at_collector = 1.0 / COLLECTOR_RESISTOR + next.g + through;
        let scale = 1.0 / (at_base * at_collector - through * through);
        let transfer = [
            [at_collector * scale, through * scale],
            [through * scale, at_base * scale],
        ];
        // Currents into base and collector per amp of transport current.
        let into = [[1.0 / FORWARD, 1.0 / REVERSE], [1.0, -1.0 - 1.0 / REVERSE]];
        let drop: [[f64; 2]; 2] = from_fn(|node| {
            from_fn(|k| transfer[node][0] * into[0][k] + transfer[node][1] * into[1][k])
        });
        let fall = [
            from_fn(|k| drop[0][k] + EMITTER_RESISTOR * (into[0][k] + into[1][k])),
            from_fn(|k| drop[0][k] - drop[1][k]),
        ];
        Self {
            rest: Self::rest(),
            coupling,
            shunt,
            next,
            supply: SUPPLY / COLLECTOR_RESISTOR + BIAS * next.g,
            protection: DiodePair::new(PROTECTION, 0.0, 1.0),
            transfer,
            drop,
            offset: (SATURATION * fall[0][0] / THERMAL).ln(),
            fall,
        }
    }

    /// Without a signal the transistor is not saturated, so its base-emitter
    /// voltage settles everything. Found by halving the interval.
    fn rest() -> [f64; 2] {
        let (mut low, mut high) = (0.0, 1.0);
        let mut nodes = [0.0; 2];
        for _ in 0..60 {
            let across = 0.5 * (low + high);
            let collector = SATURATION * ((across / THERMAL).exp() - 1.0);
            let base = across + EMITTER_RESISTOR * collector * (1.0 + 1.0 / FORWARD);
            let through = base / BASE_RESISTOR + collector / FORWARD;
            nodes = [base, base + SHUNT.0 * through];
            if nodes[1] > SUPPLY - COLLECTOR_RESISTOR * (collector + through) {
                high = across;
            } else {
                low = across;
            }
        }
        nodes
    }

    fn resting(&self) -> BoosterState {
        let [base, collector] = self.rest;
        let current = (SUPPLY - collector) / COLLECTOR_RESISTOR;
        BoosterState {
            coupling: Two::both(-base),
            shunt: Two::both(collector - base),
            next: Two::both(collector - BIAS),
            lift: Two::default(),
            junctions: [
                Two::both(base - EMITTER_RESISTOR * current),
                Two::both(base - collector),
            ],
        }
    }

    /// Voltage after the coupling capacitor to the op-amp, against the bias.
    #[inline(always)]
    fn tick(&self, omega: &Omega, s: &mut BoosterState, input: Two) -> Two {
        // The linear part of the circuit without the transistor's currents.
        let shunt = s.shunt * self.shunt;
        let into = [
            (input - s.coupling) * self.coupling.g - shunt,
            Two::both(self.supply) + (s.next + s.lift) * self.next.g + shunt,
        ];
        let node = |n: usize| into[0] * self.transfer[n][0] + into[1] * self.transfer[n][1];
        let (base, collector) = (node(0), node(1));
        let free = [base, base - collector];
        let [f, r] = self.transport(omega, &mut s.junctions, free);

        let base = base - f * self.drop[0][0] - r * self.drop[0][1];
        let collector = collector - f * self.drop[1][0] - r * self.drop[1][1];

        self.coupling.pass(&mut s.coupling, input - base);
        s.shunt = collector - base;
        let across = collector - Two::both(BIAS) - s.lift;
        let output = (across - s.next) * (self.next.g * NEXT.0) + s.lift;
        self.next.pass(&mut s.next, across);

        let below = output.map(|v| limit(-BIAS - v, 0.0, SUPPLY));
        s.lift = Two::default();
        if below != Two::default() {
            let current = below * (1.0 / PROTECTION);
            let diode = Two(self.protection.settle(omega, current.0));
            s.lift = (below - diode) * (NEXT.0 / PROTECTION);
        }
        output
    }

    /// Forward and reverse transport currents. `free` is what the junction
    /// voltages would be without any current.
    #[inline(always)]
    fn transport(&self, omega: &Omega, junctions: &mut [Two; 2], free: [Two; 2]) -> [Two; 2] {
        // As long as only the base-emitter junction conducts, there is a closed
        // form, as for the diodes.
        if highest(junctions[1]) < OFF {
            let [[a, _], [c, _]] = self.fall;
            let p = free[0].map(|x| x * (1.0 / THERMAL) + self.offset);
            let forward = Two(omega.up_to_max(p.0)) * (THERMAL / a) - Two::both(SATURATION);
            let reverse = free[1] - forward * c;
            if highest(reverse) < OFF {
                *junctions = [free[0] - forward * a, reverse];
                return [forward, Two::default()];
            }
        }
        self.saturated(junctions, free)
    }

    /// The same by Newton's method, for when the transistor is out of voltage.
    #[inline(always)]
    fn saturated(&self, junctions: &mut [Two; 2], free: [Two; 2]) -> [Two; 2] {
        let mut x = *junctions;
        let mut currents = [Two::default(); 2];
        let [[a, b], [c, d]] = self.fall;
        for _ in 0..Self::ROUNDS {
            let e = x.map(|x| x.map(|x| SATURATION * exp(x * (1.0 / THERMAL))));
            let slope = e.map(|e| e * (1.0 / THERMAL));
            currents = e.map(|e| e - Two::both(SATURATION));
            let [f, r] = currents;
            let error = [
                x[0] + f * a + r * b - free[0],
                x[1] + f * c + r * d - free[1],
            ];
            let one = Two::both(1.0);
            let (m00, m01) = (one + slope[0] * a, slope[1] * b);
            let (m10, m11) = (slope[0] * c, one + slope[1] * d);
            let scale = (m00 * m11 - m01 * m10).map(|x| 1.0 / x);
            let change = [
                (m11 * error[0] - m01 * error[1]) * scale,
                (m00 * error[1] - m10 * error[0]) * scale,
            ];
            for i in 0..2 {
                // A tangent that overshoots the knee would take many steps back.
                let top = x[i].map(|x| if x > KNEE { x } else { KNEE } + 2.0 * THERMAL);
                x[i] = (x[i] - change[i]).limit(Two::both(-20.0), top);
            }
            // To first order, the currents at the new voltages.
            currents = from_fn(|i| currents[i] - slope[i] * change[i]);
            let [a, b] = change.map(|c| c.0[0].abs().max(c.0[1].abs()));
            if a.max(b) < Self::SETTLED {
                break;
            }
        }
        *junctions = x;
        currents
    }
}

#[inline(always)]
fn highest(x: Two) -> f64 {
    x.0[0].max(x.0[1])
}

/// Junctions below this voltage carry next to nothing.
const KNEE: f64 = 0.55;
/// And below this one nothing at all.
const OFF: f64 = 0.35;

/// e^x to seven digits, for `x` within -800 and 40, without a branch.
#[inline(always)]
fn exp(x: f64) -> f64 {
    const SHIFT: f64 = 6_755_399_441_055_744.0;
    let x = limit(x, -700.0, 40.0) * std::f64::consts::LOG2_E;
    let shifted = x + SHIFT;
    let t = (x - (shifted - SHIFT)) * std::f64::consts::LN_2;
    // The Taylor series in pairs, which a processor can calculate side by side.
    let t2 = t * t;
    let low = 1.0 + t + t2 * (0.5 + t * (1.0 / 6.0));
    let high = 1.0 / 24.0 + t * (1.0 / 120.0) + t2 * (1.0 / 720.0);
    let series = low + t2 * t2 * high;
    // The integer sits in the low bits; move it into the exponent.
    series * f64::from_bits(shifted.to_bits().wrapping_add(1023) << 52)
}

/// Steps of the op-amp for each one of the booster. Its ramps have corners that
/// make aliases when they snap to coarse steps.
const RAMP_STEPS: f64 = 2.0;
/// Steps of the clipper for each one of the booster. Behind the slow op-amp
/// nothing is fast enough to need more.
const CLIP_STEPS: f64 = 0.5;

/// Parts after the transistor.
struct Fixed {
    op_amp: OpAmp,
    /// Conductance over a step.
    feedback: f64,
    clipper: Branch,
    clipper_capacitor: Branch,
    treble: Branch,
    bass: Branch,
    ramp_rate: f64,
}

impl Fixed {
    fn new(rate: f64) -> Self {
        let ramp_rate = rate * RAMP_STEPS;
        let rate = rate * CLIP_STEPS;
        Self {
            op_amp: OpAmp::new(BANDWIDTH, SLEW, RAILS, ramp_rate),
            feedback: damped(FEEDBACK_CAPACITOR, ramp_rate),
            clipper: Branch::new(CLIPPER.0, CLIPPER.1, rate),
            clipper_capacitor: Branch::new(0.0, CLIPPER_CAPACITOR, rate),
            treble: Branch::new(TREBLE.0, TREBLE.1, rate),
            bass: Branch::new(0.0, BASS_CAPACITOR, rate),
            ramp_rate,
        }
    }
}

/// Travel of the dist pot. The capture with the knob at 6 has it at 0.87.
fn dist_taper(knob: f64) -> f64 {
    1.0 - (1.0 - knob / 10.0).powf(2.2)
}

/// What follows from the positions of the pots.
struct Pots {
    knobs: [f32; 3],
    leg: Branch,
    /// Shares in the op-amp's inverting input of its output and of the voltages
    /// stored in the capacitor to ground and the one across the pot.
    minus: [f64; 3],
    damping: f64,
    diodes: DiodePair,
    /// Voltages at the ends per volt at the diodes, and per volt stored in the
    /// bass and the treble capacitor.
    ends_from: [[f64; 3]; 2],
    /// Currents towards the diodes per volt stored in the same two capacitors.
    returned: [f64; 2],
    /// Shares of both ends in the output.
    blend: [f64; 2],
}

impl Pots {
    fn new(fixed: &Fixed, knobs: [f32; 3]) -> Self {
        let [tone, level, _] = knobs.map(|x| f64::from(x) / 10.0);
        let dist = dist_taper(f64::from(knobs[2]));
        let leg = Branch::new(LEG.0 + POT * (1.0 - dist), LEG.1, fixed.ramp_rate);
        let feedback = 1.0 / (POT * dist + POT_END) + fixed.feedback;
        let minus = 1.0 / (feedback + leg.g);

        // The level pot loads the wiper of the tone pot. This star of three
        // resistances is turned into a triangle.
        let follower = 1.0 / (OUTPUT_RESISTOR + OUTPUT_LOAD);
        let lower = POT * level / (1.0 + POT * level * follower);
        let load = POT * (1.0 - level) + lower;
        let (to_bass, to_treble) = (TONE_POT * tone, TONE_POT * (1.0 - tone));
        let scale = 1.0 / (to_bass * to_treble + (to_bass + to_treble) * load);
        let across = load * scale;
        let bass = 1.0 / BASS_RESISTOR + fixed.bass.g + to_treble * scale + across;
        let treble = 1.0 / TREBLE_LOAD + fixed.treble.g + to_bass * scale + across;
        let inverse = 1.0 / (bass * treble - across * across);
        let ends = [
            [treble * inverse, across * inverse],
            [across * inverse, bass * inverse],
        ];
        let output = lower * follower * OUTPUT_LOAD * scale * OUTPUT_GAIN;

        // What the diodes see of the tone control.
        let feeds = [1.0 / BASS_RESISTOR, fixed.treble.g];
        let ends_from = ends.map(|[a, b]| {
            [
                a * feeds[0] + b * feeds[1],
                a * fixed.bass.g,
                -b * fixed.treble.g,
            ]
        });
        let back = |n: usize| feeds[0] * ends_from[0][n] + feeds[1] * ends_from[1][n];
        let returned = [back(1), back(2) + fixed.treble.g];
        let conductance =
            fixed.clipper.g + fixed.clipper_capacitor.g + feeds[0] + feeds[1] - back(0);
        Self {
            knobs,
            leg,
            minus: [feedback, leg.g, -fixed.feedback].map(|g| g * minus),
            damping: fixed.op_amp.damping(feedback * minus),
            diodes: DiodePair::new(1.0 / conductance, 0.0, 1.0),
            ends_from,
            returned,
            blend: [to_treble * output, to_bass * output],
        }
    }
}

/// Voltages against the bias.
#[derive(Clone, Copy, Default)]
struct State {
    /// Output of the first op-amp, which only clips.
    buffered: Two,
    amplified: Two,
    feedback: Two,
    leg: Two,
    clipper: Two,
    clipper_capacitor: Two,
    treble: Two,
    bass: Two,
    /// What the clipper will average with the next step, and its last output.
    waiting: Option<Two>,
    output: Two,
}

/// One step of the booster's, from the first op-amp's input to the average
/// output of the second.
#[inline(always)]
fn amplify(fixed: &Fixed, pots: &Pots, s: &mut State, input: Two) -> Two {
    let from = s.buffered;
    s.buffered = input.limit(Two::both(RAILS[0]), Two::both(RAILS[1]));
    let mut sum = Two::default();
    for input in [(from + s.buffered) * 0.5, s.buffered] {
        let known = s.leg * pots.minus[1] + s.feedback * pots.minus[2];
        let out = fixed.op_amp.tick(input, known, pots.damping, s.amplified);
        let minus = known + out * pots.minus[0];
        s.feedback = out - minus;
        pots.leg.pass(&mut s.leg, minus);
        s.amplified = out;
        sum += out;
    }
    sum * 0.5
}

/// One step of the clipper with the tone and level controls.
#[inline(always)]
fn clip(fixed: &Fixed, pots: &Pots, omega: &Omega, s: &mut State, out: Two) -> Two {
    let current = (out - s.clipper) * fixed.clipper.g
        + s.clipper_capacitor * fixed.clipper_capacitor.g
        + s.bass * pots.returned[0]
        + s.treble * pots.returned[1];
    let mut clipped = Two::default();
    pots.diodes.tick(omega, &mut clipped.0, current.0);

    let [bass, treble] = pots
        .ends_from
        .map(|[x, b, t]| clipped * x + s.bass * b + s.treble * t);
    fixed.clipper.pass(&mut s.clipper, out - clipped);
    fixed
        .clipper_capacitor
        .pass(&mut s.clipper_capacitor, clipped);
    fixed.treble.pass(&mut s.treble, clipped - treble);
    fixed.bass.pass(&mut s.bass, bass);
    bass * pots.blend[0] + treble * pots.blend[1]
}

struct Summit {
    controls: Controls<3, 3>,
    oversampler: Oversampler,
    omega: Omega,
    input: [OnePole; 2],
    input_coefficients: [f32; 2],
    booster: Booster,
    booster_state: BoosterState,
    fixed: Fixed,
    pots: Pots,
    state: State,
    output: OnePole,
    output_coefficient: f32,
}

impl Summit {
    fn new(rate: f32) -> Self {
        let oversampler = Oversampler::new(rate);
        let inner = f64::from(rate * oversampler.factor());
        let fixed = Fixed::new(inner);
        let booster = Booster::new(inner);
        let controls = Controls::new(&PARAMS, rate, |p| p);
        Self {
            oversampler,
            omega: Omega::new(),
            input: Default::default(),
            input_coefficients: [INPUT_HZ, COUPLING_HZ].map(|hz| OnePole::coefficient(hz, rate)),
            booster_state: booster.resting(),
            booster,
            pots: Pots::new(&fixed, *controls.current()),
            controls,
            fixed,
            state: State::default(),
            output: OnePole::default(),
            output_coefficient: OnePole::coefficient(OUTPUT_HZ, rate),
        }
    }
}

impl Effect for Summit {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap(|p| p);
        self.pots = Pots::new(&self.fixed, *self.controls.current());
        self.oversampler.reset();
        self.input = Default::default();
        self.booster_state = self.booster.resting();
        self.state = State::default();
        self.output = OnePole::default();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            let knobs = *self.controls.tick(|p| p);
            if knobs != self.pots.knobs {
                self.pots = Pots::new(&self.fixed, knobs);
            }
            let volts = [*l, *r].map(|x| x * VOLTS * FOLLOWER_GAIN);
            let [first, second] = &mut self.input;
            let [a, b] = self.input_coefficients;
            let input = second.high(b, first.high(a, volts));
            let clipped = self.oversampler.process(input, |x| {
                let boosted = self
                    .booster
                    .tick(&self.omega, &mut self.booster_state, x.into());
                let s = &mut self.state;
                let out = amplify(&self.fixed, &self.pots, s, boosted);
                if let Some(first) = s.waiting.take() {
                    let mean = (first + out) * 0.5;
                    s.output = clip(&self.fixed, &self.pots, &self.omega, s, mean);
                } else {
                    s.waiting = Some(out);
                }
                s.output.frame()
            });
            let output = self.output.high(self.output_coefficient, clipped);
            [*l, *r] = output.map(|x| x * (OUTPUT / VOLTS));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit::{Circuit, Part};
    use crate::classic::schematic::{Reference, diode, series};

    fn transistor(collector: usize, base: usize, emitter: usize) -> Part {
        Part::Transistor {
            collector,
            base,
            emitter,
            saturation: SATURATION,
            forward: FORWARD,
            reverse: REVERSE,
            pnp: false,
        }
    }

    fn op_amp(plus: usize, minus: usize, out: usize) -> Part {
        Part::OpAmp {
            plus,
            minus,
            out,
            bandwidth: BANDWIDTH,
            slew: SLEW,
            low: BIAS + RAILS[0],
            high: BIAS + RAILS[1],
        }
    }

    fn schematic([tone, level, dist]: [f32; 3]) -> Reference {
        let pot = |knob: f32| (f64::from(knob) / 10.0).clamp(1e-6, 1.0 - 1e-6);
        let (t, l, d) = (pot(tone), pot(level), dist_taper(f64::from(dist)));
        let mut parts = vec![
            Part::Supply(1, SUPPLY),
            Part::Supply(2, BIAS),
            Part::Input(3),
        ];
        parts.extend(series(3, 4, 5, (1e3, 47e-9)));
        parts.extend([
            Part::Resistor(5, 2, 470e3),
            transistor(1, 5, 6),
            Part::Resistor(6, 0, 10e3),
            Part::Capacitor(6, 7, COUPLING[0]),
            Part::Resistor(7, 2, 100e3),
            Part::Capacitor(7, 8, COUPLING[1]),
            Part::Resistor(8, 0, BASE_RESISTOR),
            Part::Resistor(8, 9, SHUNT.0),
            Part::Capacitor(8, 9, SHUNT.1),
            Part::Resistor(1, 9, COLLECTOR_RESISTOR),
            transistor(9, 8, 10),
            Part::Resistor(10, 0, EMITTER_RESISTOR),
            Part::Capacitor(9, 11, NEXT.1),
            Part::Resistor(11, 2, NEXT.0),
            Part::Resistor(11, 12, PROTECTION),
            diode(0, 12),
            op_amp(12, 13, 13),
            op_amp(13, 14, 15),
            Part::Resistor(15, 14, POT * d + POT_END),
            Part::Capacitor(15, 14, FEEDBACK_CAPACITOR),
        ]);
        parts.extend(series(14, 16, 0, (LEG.0 + POT * (1.0 - d), LEG.1)));
        parts.extend(series(15, 17, 18, CLIPPER));
        parts.extend([
            diode(18, 2),
            diode(2, 18),
            Part::Capacitor(18, 0, CLIPPER_CAPACITOR),
            Part::Capacitor(18, 19, TREBLE.1),
            Part::Resistor(19, 20, TREBLE.0),
            Part::Resistor(20, 2, TREBLE_LOAD),
            Part::Resistor(18, 21, BASS_RESISTOR),
            Part::Capacitor(21, 2, BASS_CAPACITOR),
            Part::Resistor(21, 22, TONE_POT * t),
            Part::Resistor(20, 22, TONE_POT * (1.0 - t)),
            Part::Resistor(22, 23, POT * (1.0 - l)),
            Part::Resistor(23, 2, POT * l),
            Part::Resistor(23, 24, OUTPUT_RESISTOR),
            Part::Capacitor(24, 25, 47e-9),
            Part::Resistor(25, 2, 1e6),
            Part::Resistor(25, 2, 1e6),
            transistor(1, 25, 26),
            Part::Resistor(26, 0, 10e3),
            Part::Resistor(26, 27, 1e3),
            Part::Capacitor(27, 28, 1e-6),
            Part::Resistor(28, 0, 100e3),
        ]);
        Reference {
            id: "summit",
            settings: vec![("tone", tone), ("level", level), ("dist", dist)],
            parts,
            output: 28,
            gain: f64::from(OUTPUT),
        }
    }

    #[test]
    fn schematic_has_about_the_published_response() {
        // Yeh: 36 dB in the booster with a pole at 600 Hz. The fitted parts make 2 dB
        // less of it.
        let boosted = Reference {
            output: 9,
            ..schematic([5.0, 5.0, 0.0])
        };
        let [low, corner, high] = [100.0, 600.0, 5000.0].map(|hz| boosted.response(&[hz])[0]);
        assert!((high - 33.5).abs() < 1.0, "{high}");
        assert!((high - corner - 3.0).abs() < 1.0, "{corner}");
        assert!(high - low > 12.0, "{low}");
        // The collector rests half way.
        let rest = Circuit::new(&boosted.parts, 48e3).voltage(9);
        assert!((rest - Booster::rest()[1]).abs() < 0.01, "{rest}");
        // ElectroSmash: up to 26.5 dB in the gain stage; 1 + 100k over the fitted 2.67k
        // is 31.7.
        let [none, full] = [0.0, 10.0].map(|dist| {
            let all = Reference {
                output: 15,
                ..schematic([5.0, 5.0, dist])
            };
            all.response(&[1000.0])[0]
        });
        assert!((full - none - 31.7).abs() < 0.5, "{none} {full}");
        // ElectroSmash's plot of the tone control in the middle: a dip near
        // 570 Hz, 6.7 dB below the bass.
        let at = |output| {
            let part = Reference {
                output,
                ..schematic([5.0, 10.0, 0.0])
            };
            part.response(&[80.0, 350.0, 570.0, 900.0])
        };
        let tone: Vec<f32> = at(28).iter().zip(at(18)).map(|(a, b)| a - b).collect();
        assert!((tone[0] - tone[2] - 6.7).abs() < 0.7, "{tone:?}");
        assert!(tone[2] < tone[1] && tone[2] < tone[3], "{tone:?}");
    }

    #[test]
    fn response_follows_the_schematic() {
        for knobs in [[0.0, 10.0, 5.0], [5.0, 5.0, 0.0], [10.0, 2.0, 10.0]] {
            schematic(knobs).assert_response(1.0);
        }
    }

    #[test]
    fn harmonics_follow_the_schematic() {
        for (knobs, level, period) in [
            ([5.0, 5.0, 0.0], 0.03, 218),
            ([5.0, 10.0, 5.0], 0.15, 218),
            ([10.0, 5.0, 10.0], 0.6, 436),
            ([0.0, 5.0, 2.0], 0.6, 109),
        ] {
            schematic(knobs).assert_harmonics(level, period, 2.0);
        }
    }

    #[test]
    fn exponential_is_accurate() {
        for i in -7000..400 {
            let x = f64::from(i) * 0.1;
            assert!((exp(x) / x.exp() - 1.0).abs() < 2e-7, "{x}");
        }
    }

    /// All combinations. Takes a minute in a release build.
    #[test]
    #[ignore = "slow"]
    fn everything_follows_the_schematic() {
        let knobs = [0.0, 3.0, 6.0, 10.0];
        crate::classic::schematic::survey(
            knobs
                .iter()
                .flat_map(|&d| [0.0, 5.0, 10.0].map(|t| schematic([t, 5.0, d]))),
        );
    }
}
