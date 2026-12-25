//! Hard-clipping distortion after the ProCo RAT of 1978, with an LM308.
//!
//! One op-amp makes all the gain, up to 67 dB on paper. Two resistors towards
//! ground set it: one passes everything above 60 Hz, the other adds more above
//! 1.5 kHz. The op-amp is slow, so at high gain it runs out of bandwidth and its
//! output can only ramp between the supply rails. Silicon diodes clip those
//! ramps, a low-pass whose knob turns the treble *down* follows, and a JFET
//! drives the volume control.
//!
//! The model solves the published schematic step by step without iteration.
//! Left out: the low-pass at 170 kHz in front of the op-amp, supply ripple, and
//! the capacitances and saturation of the JFET.
//!
//! Sources: component values from the ElectroSmash analysis of the circuit
//! (archived February 2020), whose gain and filter corners agree with N. Reilly,
//! "Simulating the ProCo RAT Distortion Pedal in LTSpice", 2020; LM308 from the
//! curves in National Semiconductor's LM108/LM208/LM308 data sheet.

use super::audio_taper;
use super::stages::{Branch, OpAmp, Two};
use crate::control::Controls;
use crate::diode::{DiodePair, Omega};
use crate::drive::{VOLTS, knob};
use crate::one_pole::OnePole;
use crate::oversample::Oversampler;
use crate::{Descriptor, Effect, Kind, ParamSpec};

static PARAMS: [ParamSpec; 3] = [
    knob("distortion", "Distortion", 5.0),
    knob("filter", "Filter", 4.0),
    knob("volume", "Volume", 4.75),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "monolith",
    name: "Monolith",
    kind: Kind::Distortion,
    about: "One very hard-driven chip that goes from gritty overdrive to a thick wall of distortion. The filter works backwards: up is darker.",
    inspired_by: Some("ProCo RAT (1978)"),
    params: &PARAMS,
    create: |rate| Box::new(Monolith::new(rate)),
};

/// All three pots.
const POT: f64 = 100e3;
/// What remains of a pot turned all the way down.
const POT_END: f64 = 10.0;
/// The input capacitor (22 nF) and the one at the op-amp's input (1 nF) divide
/// the signal, and make a high-pass with the bias resistor (1 MΩ).
const INPUT_GAIN: f32 = 22.0 / 23.0;
const INPUT_HZ: f32 = 6.92;

const FEEDBACK_CAPACITOR: f64 = 100e-12;
const HIGH_LEG: (f64, f64) = (47.0, 2.2e-6);
const LOW_LEG: (f64, f64) = (560.0, 4.7e-6);
/// From the open-loop curve for a compensation capacitor of 30 pF: 52 dB at
/// 1 kHz.
const BANDWIDTH: f64 = 400e3;
/// From the pulse response in the same data sheet: 10 V in 35 µs.
const SLEW: f64 = 0.3e6;
/// The output stops 1.2 V short of the supplies at the 3 mA the diodes draw.
const RAIL: f64 = 3.3;

const CLIPPER: (f64, f64) = (1e3, 4.7e-6);
const FILTER_RESISTOR: f64 = 1.5e3;
const FILTER_CAPACITOR: f64 = 3.3e-9;
const GATE: (f64, f64) = (1e6, 22e-9);

/// 2N5458: 5.5 mA at zero gate voltage and a cutoff of -4 V, both in the middle
/// of the data sheet's wide limits.
const BETA: f64 = 5.5e-3 / 16.0;
const CUTOFF: f64 = -4.0;
const SOURCE_RESISTOR: f64 = 10e3;
const OUTPUT_CAPACITOR: f64 = 1e-6;

/// Makes the default settings about as loud as the bypassed signal.
const OUTPUT: f32 = 3.21;

/// The parts of the schematic that never change.
struct Fixed {
    op_amp: OpAmp,
    feedback: Branch,
    high_leg: Branch,
    low_leg: Branch,
    clipper: Branch,
    filter: Branch,
    gate: Branch,
    output: Branch,
}

impl Fixed {
    fn new(rate: f64) -> Self {
        let branch = |(ohms, farads)| Branch::new(ohms, farads, rate);
        Self {
            op_amp: OpAmp::new(BANDWIDTH, SLEW, [-RAIL, RAIL], rate),
            feedback: branch((0.0, FEEDBACK_CAPACITOR)),
            high_leg: branch(HIGH_LEG),
            low_leg: branch(LOW_LEG),
            clipper: branch(CLIPPER),
            filter: branch((0.0, FILTER_CAPACITOR)),
            gate: branch(GATE),
            output: branch((POT, OUTPUT_CAPACITOR)),
        }
    }
}

/// What follows from the positions of the first two pots.
struct Pots {
    distortion: f32,
    filter: f32,
    /// Conductance of the distortion pot.
    feedback: f64,
    /// Inverse of all conductances at the inverting input.
    minus: f64,
    damping: f64,
    /// Conductance of the filter pot with its resistor.
    series: f64,
    /// Inverse of all conductances after it.
    filtered: f64,
    diodes: DiodePair,
}

impl Pots {
    fn new(fixed: &Fixed, distortion: f32, filter: f32) -> Self {
        let feedback = 1.0 / f64::from(distortion);
        let through = feedback + fixed.feedback.g;
        let minus = 1.0 / (through + fixed.high_leg.g + fixed.low_leg.g);
        let series = 1.0 / (FILTER_RESISTOR + f64::from(filter));
        let filtered = 1.0 / (series + fixed.filter.g + fixed.gate.g);
        let load = series * (1.0 - series * filtered);
        Self {
            distortion,
            filter,
            feedback,
            minus,
            damping: fixed.op_amp.damping(through * minus),
            series,
            filtered,
            diodes: DiodePair::new(1.0 / (fixed.clipper.g + load), 0.0, 1.0),
        }
    }
}

/// Voltages against their resting points, except at the output, where it is
/// against ground.
#[derive(Clone, Copy, Default)]
struct State {
    amplified: Two,
    feedback: Two,
    high_leg: Two,
    low_leg: Two,
    clipper: Two,
    filter: Two,
    gate: Two,
    output: Two,
}

impl State {
    fn resting() -> Self {
        Self {
            output: follower(Two::default(), 1.0 / SOURCE_RESISTOR, Two::default()),
            ..Self::default()
        }
    }
}

struct Monolith {
    controls: Controls<3, 3>,
    oversampler: Oversampler,
    omega: Omega,
    input: OnePole,
    input_coefficient: f32,
    fixed: Fixed,
    pots: Pots,
    state: State,
}

impl Monolith {
    fn new(rate: f32) -> Self {
        let oversampler = Oversampler::new(rate);
        let fixed = Fixed::new(f64::from(rate * oversampler.factor()));
        let controls = Controls::new(&PARAMS, rate, coefficients);
        let &[distortion, filter, _] = controls.current();
        Self {
            controls,
            oversampler,
            omega: Omega::new(),
            input: OnePole::default(),
            input_coefficient: OnePole::coefficient(INPUT_HZ, rate),
            pots: Pots::new(&fixed, distortion, filter),
            fixed,
            state: State::resting(),
        }
    }
}

fn coefficients([distortion, filter, volume]: [f32; 3]) -> [f32; 3] {
    let pot = |knob| POT_END as f32 + POT as f32 * audio_taper(knob);
    [
        pot(distortion),
        pot(filter),
        audio_taper(volume) * OUTPUT / VOLTS,
    ]
}

/// One step, from the op-amp's input to the top of the volume pot.
#[inline(always)]
fn step(fixed: &Fixed, pots: &Pots, omega: &Omega, s: &mut State, input: Two) -> Two {
    // Kirchhoff's current law at the inverting input.
    let known =
        s.high_leg * fixed.high_leg.g + s.low_leg * fixed.low_leg.g - s.feedback * fixed.feedback.g;
    let out = fixed
        .op_amp
        .tick(input, known * pots.minus, pots.damping, s.amplified);
    let through = pots.feedback + fixed.feedback.g;
    let minus = (known + out * through) * pots.minus;
    fixed.feedback.pass(&mut s.feedback, out - minus);
    fixed.high_leg.pass(&mut s.high_leg, minus);
    fixed.low_leg.pass(&mut s.low_leg, minus);
    s.amplified = out;

    // The diodes, loaded by the filter.
    let stored = (s.filter * fixed.filter.g + s.gate * fixed.gate.g) * pots.filtered;
    let current = (out - s.clipper) * fixed.clipper.g + stored * pots.series;
    let mut clipped = Two::default();
    pots.diodes.tick(omega, &mut clipped.0, current.0);
    fixed.clipper.pass(&mut s.clipper, out - clipped);
    let filtered = clipped * (pots.series * pots.filtered) + stored;
    fixed.filter.pass(&mut s.filter, filtered);
    let gate = (filtered - s.gate) * (fixed.gate.g * GATE.0);
    fixed.gate.pass(&mut s.gate, filtered);

    let load = 1.0 / SOURCE_RESISTOR + fixed.output.g;
    let source = follower(gate, load, s.output * fixed.output.g);
    let output = (source - s.output) * (fixed.output.g * POT);
    fixed.output.pass(&mut s.output, source);
    output
}

/// Voltage at the JFET's source with a load of `conductance` that pushes
/// `current` back: its square law makes this a quadratic equation.
#[inline(always)]
fn follower(gate: Two, conductance: f64, current: Two) -> Two {
    let highest = gate + Two::both(-CUTOFF);
    let square = (highest * conductance - current) * (4.0 * BETA) + Two::both(conductance.powi(2));
    let open = square.map(|x| (x.max(0.0).sqrt() - conductance) / (2.0 * BETA));
    highest - open
}

impl Effect for Monolith {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap(coefficients);
        let &[distortion, filter, _] = self.controls.current();
        self.pots = Pots::new(&self.fixed, distortion, filter);
        self.oversampler.reset();
        self.input = OnePole::default();
        self.state = State::resting();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            let &[distortion, filter, volume] = self.controls.tick(coefficients);
            if [distortion, filter] != [self.pots.distortion, self.pots.filter] {
                self.pots = Pots::new(&self.fixed, distortion, filter);
            }
            let input = self.input.high(
                self.input_coefficient,
                [*l, *r].map(|x| x * VOLTS * INPUT_GAIN),
            );
            let output = self.oversampler.process(input, |x| {
                step(
                    &self.fixed,
                    &self.pots,
                    &self.omega,
                    &mut self.state,
                    x.into(),
                )
                .frame()
            });
            [*l, *r] = output.map(|x| x * volume);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit::Part;
    use crate::classic::schematic::{Reference, diode, series};

    fn schematic([distortion, filter, volume]: [f32; 3]) -> Reference {
        let pot = |knob| POT_END + POT * f64::from(audio_taper(knob));
        let (upper, lower) = (POT - pot(volume), pot(volume));
        let mut parts = vec![
            Part::Supply(1, 9.0),
            Part::Supply(2, 4.5),
            Part::Input(3),
            Part::Resistor(3, 0, 1e6),
            Part::Capacitor(3, 4, 22e-9),
            Part::Resistor(4, 2, 1e6),
            Part::Resistor(4, 5, 1e3),
            Part::Capacitor(5, 0, 1e-9),
            Part::OpAmp {
                plus: 5,
                minus: 6,
                out: 7,
                bandwidth: BANDWIDTH,
                slew: SLEW,
                low: 4.5 - RAIL,
                high: 4.5 + RAIL,
            },
            Part::Resistor(7, 6, pot(distortion)),
            Part::Capacitor(7, 6, FEEDBACK_CAPACITOR),
        ];
        parts.extend(series(6, 8, 0, HIGH_LEG));
        parts.extend(series(6, 9, 0, LOW_LEG));
        parts.extend(series(10, 11, 7, CLIPPER));
        parts.extend([
            diode(10, 0),
            diode(0, 10),
            Part::Resistor(10, 12, FILTER_RESISTOR + pot(filter)),
            Part::Capacitor(12, 0, FILTER_CAPACITOR),
            Part::Capacitor(12, 13, GATE.1),
            Part::Resistor(13, 0, GATE.0),
            Part::Jfet {
                drain: 1,
                gate: 13,
                source: 14,
                beta: BETA,
                pinch: CUTOFF,
                lambda: 0.0,
            },
            Part::Resistor(14, 0, SOURCE_RESISTOR),
            Part::Capacitor(14, 15, OUTPUT_CAPACITOR),
            Part::Resistor(15, 16, upper),
            Part::Resistor(16, 0, lower),
        ]);
        Reference {
            id: "monolith",
            settings: vec![
                ("distortion", distortion),
                ("filter", filter),
                ("volume", volume),
            ],
            parts,
            output: 16,
            gain: f64::from(OUTPUT),
        }
    }

    /// The published corners and gain, to know that the simulated schematic
    /// itself is right.
    #[test]
    fn schematic_has_the_published_response() {
        // 1 + 100k over both legs, 67 dB on paper; the op-amp allows 52 dB at 1 kHz.
        let full = schematic([10.0, 0.0, 10.0]).response(&[1000.0])[0];
        assert!((full - 51.0).abs() < 2.0, "{full}");
        // The filter turns down from 32 kHz to 475 Hz.
        let [low, corner] = [100.0, 475.0].map(|hz| {
            let open = schematic([0.0, 0.0, 10.0]).response(&[hz])[0];
            schematic([0.0, 10.0, 10.0]).response(&[hz])[0] - open
        });
        // The diodes' 1k and the JFET's 1M shift the corner a little.
        assert!((corner - low + 3.0).abs() < 0.6, "{low} {corner}");
    }

    #[test]
    fn response_follows_the_schematic() {
        for knobs in [[0.0, 0.0, 5.0], [5.0, 5.0, 10.0], [10.0, 10.0, 2.0]] {
            schematic(knobs).assert_response(1.0);
        }
    }

    #[test]
    fn harmonics_follow_the_schematic() {
        for (knobs, level, period) in [
            ([2.0, 0.0, 8.0], 0.6, 109),
            ([5.0, 5.0, 5.0], 0.15, 218),
            ([10.0, 2.0, 5.0], 0.03, 436),
            ([10.0, 0.0, 10.0], 0.6, 218),
        ] {
            schematic(knobs).assert_harmonics(level, period, 2.0);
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
                .flat_map(|&d| [0.0, 5.0, 10.0].map(|f| schematic([d, f, 6.0]))),
        );
    }
}
