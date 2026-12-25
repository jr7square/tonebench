//! Sustaining compressor after the MXR Dyna Comp of 1972.
//!
//! A transconductance amplifier (OTA) amplifies the guitar by as much as its
//! bias current allows. A phase splitter behind it drives two transistors, one
//! for each half of the wave, which discharge a 10 uF capacitor as soon as the
//! output passes about half a volt. That capacitor supplies the bias current, so
//! the loud start of a note turns the gain down within a cycle, and 150k let
//! it return over a second and more. Nothing holds back the very first peak,
//! which clips: that is the pedal's click at the start of a note.
//!
//! Component values: electrosmash.com/mxr-dyna-comp-analysis, whose schematic
//! the tests rebuild. OTA: the CA3080 datasheet (Harris, 1993). Transistors are
//! given a current gain of 200 and the 2N3904's usual saturation current. The
//! differences the ear has no use for are left out: the input resistance of the
//! OTA, and the trimmer, which is taken to be set right.
//!
//! One thing is changed on purpose. The OTA stays clean up to some 10 mV between
//! its inputs, and the original lets it see an eighth of the guitar: a loud
//! humbucker (0.85 V, sound-au.com/articles/guitar-voltage.htm) puts ten times
//! that there, and distorts by a tenth or more even when held; from 1.1 V the
//! input transistor cuts off as well. Later pedals of the family therefore have a
//! trimmer for the input level (aionfx.com, Aurora Compressor, after Keeley's).
//! [`PAD`] is such a trimmer, in front of everything. The OTA is given more current
//! to make up for it, so that soft notes, the threshold and the level of held notes
//! stay as they were. As the OTA no longer flattens loud notes itself, the capacitor
//! has to: their attack is a little shorter and their release a little longer.
//!
//! The original inverts the signal and this does not, so that it can be mixed
//! with an untreated one. Left and right have a circuit each, but share the
//! capacitor, so that the stereo image stays in place.

use std::array::from_fn;

use crate::control::Controls;
use crate::diode::Omega;
use crate::drive::VOLTS;
use crate::oversample::{Frame, Oversampler, flush};
use crate::shaper::Shaper;
use crate::{Descriptor, Effect, Kind, ParamSpec, Taper};

const fn knob(id: &'static str, name: &'static str, default: f32) -> ParamSpec {
    ParamSpec {
        id,
        name,
        unit: "",
        min: 0.0,
        max: 10.0,
        default,
        taper: Taper::Linear,
    }
}

static PARAMS: [ParamSpec; 2] = [
    knob("output", "Output", 6.25),
    knob("sensitivity", "Sensitivity", 5.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "keystone",
    name: "Keystone",
    kind: Kind::Compressor,
    about: "Squashes the start of each note and lets the rest bloom. The snappy sound of country and funk rhythm.",
    inspired_by: Some("MXR Dyna Comp (1972)"),
    params: &PARAMS,
    create: |rate| Box::new(Keystone::new(rate)),
};

const BATTERY: f64 = 9.0;
/// From 56k and 22k across the battery.
const BIAS: f64 = BATTERY * 22.0 / 78.0;

const THERMAL: f64 = 0.02585;
/// 2N3904.
const SATURATION: f64 = 6.734e-15;
const CURRENT_GAIN: f64 = 200.0;
/// Emitter current over base current.
const FOLLOWER: f64 = CURRENT_GAIN + 1.0;
/// 1N914, as in `diode.rs`.
const DIODE_SATURATION: f64 = 2.52e-9;
const DIODE_THERMAL: f64 = 0.0453;
/// The diode at the OTA's bias input, 0.71 V at 500 uA.
const BIAS_INPUT_SATURATION: f64 = 5.9e-16;

/// How far the OTA's output can go, 0.6 V from ground and 1.5 V from the
/// battery, less at the small currents used here.
const LOWEST: f64 = 0.6;
const HIGHEST: f64 = 7.6;

/// What the input trimmer lets through, 12 dB less than in the original. Held notes
/// of usual guitars then distort by 0.5 to 3 %. The OTA's output current makes up
/// for it, which leaves everything behind the OTA as it was.
const PAD: f64 = 0.25;

/// Input and coupling capacitors, and those around the OTA.
const INPUT_CAPACITOR: f64 = 10e-9;
const COUPLING: f64 = 1e-6;
const TREBLE_CAPACITOR: f64 = 10e-9;
const TREBLE_RESISTOR: f64 = 15e3;
/// Both halves of the trimmer. The OTA amplifies the voltage across it.
const TRIMMER: f64 = 2e3;
/// The bias resistors around the trimmer, 1M, 470k and 1M, as one.
const BIAS_RESISTORS: f64 = 242e3;
/// The share of the 470k's current that crosses half the trimmer.
const BIAS_BOOST: f64 = 1.018;
const LOAD_RESISTOR: f64 = 150e3;
const LOAD_CAPACITOR: f64 = 1e-9;

/// Resistors at the emitters and at the phase splitter's collector.
const EMITTER_RESISTOR: f64 = 10e3;
/// 10k in series with the 50k output control, behind 50 nF.
const OUTPUT_RESISTOR: f64 = 60e3;
const OUTPUT_CAPACITOR: f64 = 50e-9;
/// Output resistance of the phase splitter's emitter.
const EMITTER_SOURCE: f64 = 800.0;

const DETECTOR_CAPACITOR: f64 = 10e-9;
const DETECTOR_RESISTOR: f64 = 1e6;
const TIMING_CAPACITOR: f64 = 10e-6;
const TIMING_RESISTOR: f64 = 150e3;
/// In series with the sensitivity control, which is 500k and linear.
const SENSITIVITY_STOP: f32 = 27e3;
const SENSITIVITY: f32 = 500e3;

/// Makes the pedal about as loud as the bypassed signal at its default setting.
const MAKEUP: f32 = 3.15;

/// Share of the output that the logarithmic volume control lets through. A
/// usual one gives 15 % at half its travel.
fn volume(knob: f32) -> f32 {
    const STEEPNESS: f32 = 32.1;
    (STEEPNESS.powf(knob / 10.0) - 1.0) / (STEEPNESS - 1.0)
}

fn coefficients([output, sensitivity]: [f32; 2]) -> [f32; 2] {
    let resistance = SENSITIVITY_STOP + SENSITIVITY * (1.0 - sensitivity / 10.0);
    [resistance, volume(output)]
}

/// The voltage `base` drives through an emitter follower whose emitter passes
/// `current(voltage)`.
fn follower(base: f64, current: impl Fn(f64) -> f64) -> f64 {
    let (mut low, mut high) = (0.0, BATTERY);
    for _ in 0..50 {
        let v = 0.5 * (low + high);
        if current(v) > SATURATION * f64::exp(((base - v) / THERMAL).min(100.0)) {
            high = v;
        } else {
            low = v;
        }
    }
    low
}

/// A node behind a capacitor with a transistor's base and a diode to ground,
/// which conduct in opposite directions.
#[derive(Clone, Copy, Debug)]
struct Detector {
    /// Voltage per amp that the capacitor gains in a step.
    charge: f64,
    /// Conductance from the source through the capacitor.
    series: f64,
    /// Everything but the junctions, as one resistance.
    resistance: f64,
    /// Collector current per volt that the base takes off.
    gain: f64,
    /// Offsets of the omega function for the base and for the diode.
    base: f64,
    diode: f64,
    resting: f64,
    capacitor: [f64; 2],
}

impl Detector {
    fn new(source_resistance: f64, resting: f64, rate: f64) -> Self {
        let charge = 1.0 / (DETECTOR_CAPACITOR * rate);
        let series = 1.0 / (source_resistance + charge);
        let resistance = 1.0 / (series + 1.0 / DETECTOR_RESISTOR);
        Self {
            charge,
            series,
            resistance,
            gain: CURRENT_GAIN / resistance,
            base: (resistance * SATURATION / CURRENT_GAIN / THERMAL).ln(),
            diode: (resistance * DIODE_SATURATION / DIODE_THERMAL).ln(),
            resting,
            capacitor: [resting; 2],
        }
    }

    /// Takes the source's open voltage. Returns the current drawn from it and
    /// the transistor's collector current.
    #[inline(always)]
    fn tick(&mut self, omega: &Omega, source: [f64; 2]) -> ([f64; 2], [f64; 2]) {
        let across: [f64; 2] = from_fn(|i| source[i] - self.capacitor[i]);
        let open = across.map(|v| v * self.series * self.resistance);
        let w = omega.get(from_fn(|i| {
            if open[i] > 0.0 {
                self.base + open[i] * (1.0 / THERMAL)
            } else {
                self.diode - open[i] * (1.0 / DIODE_THERMAL)
            }
        }));
        // What the junction takes off the voltage at the node.
        let taken: [f64; 2] = from_fn(|i| {
            w[i] * if open[i] > 0.0 {
                THERMAL
            } else {
                -DIODE_THERMAL
            }
        });
        let current = from_fn(|i| (across[i] - open[i] + taken[i]) * self.series);
        self.capacitor = from_fn(|i| self.capacitor[i] + current[i] * self.charge);
        let collector = taken.map(|v| v.max(0.0) * self.gain);
        (current, collector)
    }
}

/// The input follower and the network that takes the voltage for the OTA.
#[derive(Clone, Copy, Debug)]
struct Input {
    /// Seconds per step.
    step: f64,
    /// Conductance of the treble capacitor over a step.
    treble: f64,
    /// The treble capacitor and its resistor, as one resistance.
    shelf: f64,
    /// Conductance through the trimmer to ground.
    branch: f64,
    /// Everything at the emitter, as one resistance.
    load: f64,
    offset: f64,
    capacitor: [f64; 2],
    base_current: [f64; 2],
    coupling: [f64; 2],
    ground: [f64; 2],
    past: [f64; 2],
}

/// 10k at the input, and 1M from the base to the bias voltage.
const SERIES_RESISTOR: f64 = 10e3;
const BASE_RESISTOR: f64 = 1e6;

impl Input {
    fn new(rate: f64) -> Self {
        let treble = 2.0 * TREBLE_CAPACITOR * rate;
        let shelf = 1.0 / (treble + 1.0 / TREBLE_RESISTOR);
        let branch = 1.0 / (TRIMMER + shelf);
        let load = 1.0 / (1.0 / EMITTER_RESISTOR + 1.0 / BIAS_RESISTORS + branch);
        // The base current's drop over the 1M sets the resting point.
        let (mut low, mut high) = (0.0, BIAS);
        for _ in 0..50 {
            let base = 0.5 * (low + high);
            let emitter = follower(base, |v| v / EMITTER_RESISTOR);
            if base + emitter / EMITTER_RESISTOR / FOLLOWER * BASE_RESISTOR > BIAS {
                high = base;
            } else {
                low = base;
            }
        }
        let emitter = follower(low, |v| v / EMITTER_RESISTOR);
        Self {
            step: 1.0 / rate,
            treble,
            shelf,
            branch,
            load,
            offset: (SATURATION * load / THERMAL).ln(),
            capacitor: [-low; 2],
            base_current: [emitter / EMITTER_RESISTOR / FOLLOWER; 2],
            coupling: [emitter; 2],
            ground: [0.0; 2],
            past: [0.0; 2],
        }
    }

    /// The voltage between the OTA's inputs.
    #[inline(always)]
    fn tick(&mut self, omega: &Omega, x: [f64; 2]) -> [f64; 2] {
        const INPUT: f64 = 1.0 / SERIES_RESISTOR;
        const TO_BIAS: f64 = 1.0 / BASE_RESISTOR;
        let base: [f64; 2] = from_fn(|i| {
            let current = (x[i] - self.capacitor[i]) * INPUT + BIAS * TO_BIAS;
            (current - self.base_current[i]) * (1.0 / (INPUT + TO_BIAS))
        });
        for i in 0..2 {
            let current = (x[i] - self.capacitor[i] - base[i]) * INPUT;
            self.capacitor[i] += current * self.step * (1.0 / INPUT_CAPACITOR);
        }
        // Current that the capacitors push back into the emitter.
        let history = self.past.map(|j| j * self.shelf);
        let pushed: [f64; 2] = from_fn(|i| {
            self.coupling[i] * (1.0 / BIAS_RESISTORS)
                + (self.coupling[i] + self.ground[i] + history[i]) * self.branch
        });
        let w = omega.get(from_fn(|i| {
            (base[i] - pushed[i] * self.load) * (1.0 / THERMAL) + self.offset
        }));
        from_fn(|i| {
            let drop = THERMAL * w[i];
            self.base_current[i] = drop * (1.0 / self.load) * (1.0 / FOLLOWER);
            let after = drop + pushed[i] * self.load - self.coupling[i];
            let through = (after - self.ground[i] - history[i]) * self.branch;
            let treble = through * self.shelf + history[i];
            self.past[i] = 2.0 * self.treble * treble - self.past[i];
            self.ground[i] += through * self.step * (1.0 / COUPLING);
            self.coupling[i] +=
                (after * (1.0 / BIAS_RESISTORS) + through) * self.step * (1.0 / COUPLING);
            through * TRIMMER * BIAS_BOOST
        })
    }
}

/// Everything from the input to the output control, at the inner rate.
struct Circuitry {
    step: f64,
    omega: Omega,
    input: Input,
    resting_input: Input,
    /// tanh, for the OTA.
    ota: Shaper,
    /// The phase splitter's emitter voltage over its base voltage, both less 4 V.
    splitter: Shaper,
    /// Resting voltages of the OTA's output and the splitter's emitter.
    rest: [f64; 2],
    /// Conductance of the capacitor at the OTA's output over a step.
    store: f64,
    /// Resistance at the OTA's output, and with the splitter saturated.
    free: f64,
    loaded: f64,
    output: [f64; 2],
    coupling: [f64; 2],
    upper: Detector,
    lower: Detector,
    /// Voltage over the timing capacitor.
    timing: f64,
    /// The OTA's bias current.
    current: f64,
}

/// Middle of the splitter's table.
const MIDDLE: f64 = 4.0;
/// The splitter's base draws like a resistor behind a diode.
const SPLITTER_LOAD: f64 = 1.0 / (FOLLOWER * 8.571e3);
const JUNCTION: f64 = 0.63;
/// Both of the splitter's 10k, side by side.
const BOTH: f64 = 2.0 / EMITTER_RESISTOR;

impl Circuitry {
    fn new(rate: f64) -> Self {
        let input = Input::new(rate);
        let load = 1.0 / LOAD_RESISTOR;
        let output = (BIAS * load + JUNCTION * SPLITTER_LOAD) / (load + SPLITTER_LOAD);
        let store = LOAD_CAPACITOR * rate;
        let total = store + load + SPLITTER_LOAD;
        let emitter = follower(output, |v| v / EMITTER_RESISTOR);
        let collector = BATTERY - emitter * CURRENT_GAIN / FOLLOWER;
        Self {
            step: 1.0 / rate,
            omega: Omega::new(),
            input,
            resting_input: input,
            ota: Shaper::new(8.0, f64::tanh),
            splitter: Shaper::new(MIDDLE, |base| {
                // The output capacitor keeps its charge.
                follower(base + MIDDLE, |v| {
                    v / EMITTER_RESISTOR + (v - emitter) / OUTPUT_RESISTOR
                }) - MIDDLE
            }),
            rest: [output, emitter],
            store,
            free: 1.0 / total,
            loaded: 1.0 / (total + BOTH),
            output: [output; 2],
            coupling: [emitter; 2],
            upper: Detector::new(EMITTER_RESISTOR, collector, rate),
            lower: Detector::new(EMITTER_SOURCE, emitter, rate),
            timing: BATTERY,
            current: 0.0,
        }
    }

    fn reset(&mut self, resistance: f64) {
        self.input = self.resting_input;
        let [output, emitter] = self.rest;
        self.output = [output; 2];
        self.coupling = [emitter; 2];
        for detector in [&mut self.upper, &mut self.lower] {
            detector.capacitor = [detector.resting; 2];
        }
        // Fully charged, less what the bias current draws.
        self.timing = BATTERY;
        for _ in 0..8 {
            self.set_bias(resistance);
            self.timing = BATTERY - self.current / FOLLOWER * TIMING_RESISTOR;
        }
    }

    /// Bias current through a transistor, `resistance` and the OTA's input.
    fn set_bias(&mut self, resistance: f64) {
        const THERMALS: f64 = 2.0 * THERMAL;
        let scale = THERMALS / resistance;
        let saturation = (SATURATION * BIAS_INPUT_SATURATION).sqrt();
        let x = self.timing / THERMALS + (saturation / scale).ln();
        self.current = scale * self.omega.get([x; 2])[0];
    }

    #[inline(always)]
    fn tick(&mut self, input: Frame) -> Frame {
        let across = self
            .input
            .tick(&self.omega, input.map(|x| PAD * f64::from(x)));
        let pull = self.ota.value(across.map(|v| v * (0.5 / THERMAL)));

        // The OTA pushes against 150k and 1 nF.
        const RESTING: f64 = BIAS / LOAD_RESISTOR + JUNCTION * SPLITTER_LOAD;
        let gain = self.current * (1.0 / PAD);
        self.output = from_fn(|i| {
            let current = self.store * self.output[i] + RESTING - gain * pull[i];
            let free = current * self.free;
            // Once the splitter saturates, both of its 10k load the OTA.
            const FULL: f64 = 0.5 * BATTERY + JUNCTION;
            let loaded = (current + BOTH * FULL) * self.loaded;
            let v = if free > FULL { loaded } else { free };
            v.clamp(LOWEST, HIGHEST)
        });

        let open = self.splitter.value(self.output.map(|v| v - MIDDLE));
        let open = open.map(|v| v + MIDDLE);
        let (drawn, lower) = self.lower.tick(&self.omega, open);
        let emitter: [f64; 2] = from_fn(|i| open[i] - EMITTER_SOURCE * drawn[i]);
        let out: [f64; 2] = from_fn(|i| emitter[i] - self.coupling[i]);
        let collector = from_fn(|i| {
            let current =
                emitter[i] * (1.0 / EMITTER_RESISTOR) + out[i] * (1.0 / OUTPUT_RESISTOR) + drawn[i];
            let v = BATTERY - current * EMITTER_RESISTOR * (CURRENT_GAIN / FOLLOWER);
            v.max(emitter[i] + 0.05)
        });
        let (_, upper) = self.upper.tick(&self.omega, collector);
        let share = self.step / (OUTPUT_RESISTOR * OUTPUT_CAPACITOR);
        self.coupling = from_fn(|i| self.coupling[i] + out[i] * share);

        // Each channel's transistors discharge the shared capacitor by half.
        // They let go of it when it is nearly empty.
        let discharge = 0.5 * (upper[0] + upper[1] + lower[0] + lower[1]);
        let discharge = discharge * (self.timing * 10.0).clamp(0.0, 1.0);
        let charge =
            (BATTERY - self.timing) * (1.0 / TIMING_RESISTOR) - self.current * (1.0 / FOLLOWER);
        self.timing += (charge - discharge) * self.step * (1.0 / TIMING_CAPACITOR);
        self.timing = self.timing.max(0.0);

        out.map(|v| flush((v * -50.0 / 60.0) as f32))
    }
}

struct Keystone {
    controls: Controls<2, 2>,
    oversampler: Oversampler,
    circuitry: Circuitry,
}

impl Keystone {
    fn new(rate: f32) -> Self {
        // Half the usual oversampling: with the pad there are few harmonics to fold
        // back, and aliases stay below -80 dB up to the highest notes.
        let oversampler = Oversampler::new(2.0 * rate);
        let mut keystone = Self {
            controls: Controls::new(&PARAMS, rate, coefficients),
            circuitry: Circuitry::new(f64::from(rate * oversampler.factor())),
            oversampler,
        };
        keystone.reset();
        keystone
    }

    /// One frame in volts.
    #[inline(always)]
    fn frame(&mut self, input: Frame) -> Frame {
        let &[resistance, volume] = self.controls.tick(coefficients);
        let circuitry = &mut self.circuitry;
        circuitry.set_bias(f64::from(resistance));
        let output = self.oversampler.process(input, |x| circuitry.tick(x));
        output.map(|y| y * volume)
    }
}

impl Effect for Keystone {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap(coefficients);
        self.oversampler.reset();
        self.circuitry.reset(f64::from(self.controls.current()[0]));
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            [*l, *r] = self
                .frame([*l * VOLTS, *r * VOLTS])
                .map(|y| y * MAKEUP / VOLTS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit::{Circuit, Node, Part};
    use crate::measure::{
        NORMAL, alias_level, boost, db, effect, roughness_while_moving, run, sine, tone_level,
    };

    const RATE: f32 = 48_000.0;

    /// The whole schematic, behind `pad`, which the OTA makes up for. The OTA's bias
    /// current goes through a diode at its input, is measured there, and sets the
    /// next step's.
    struct Schematic {
        circuit: Circuit,
        ota: usize,
        pad: f64,
    }

    const OUTPUT: Node = 19;
    const BIAS_INPUT: Node = 16;
    const TIMING: Node = 14;

    fn ota(bias: f64) -> Part {
        Part::Ota {
            plus: 7,
            minus: 5,
            out: 8,
            bias,
        }
    }

    impl Schematic {
        fn new(sensitivity: f32, rate: f32) -> Self {
            Self::with_pad(PAD, sensitivity, rate)
        }

        /// As it was sold in 1972.
        fn original(sensitivity: f32, rate: f32) -> Self {
            Self::with_pad(1.0, sensitivity, rate)
        }

        /// The output control is all the way up.
        fn with_pad(pad: f64, sensitivity: f32, rate: f32) -> Self {
            const POWER: Node = 20;
            const MIDDLE: Node = 21;
            // A little of the OTA's output returns to the input through the bias
            // voltage. Behind a pad it would count more, so there the input has
            // a bias voltage of its own.
            let input_bias = if pad < 1.0 { 24 } else { MIDDLE };
            let transistor = |collector, base, emitter| Part::Transistor {
                collector,
                base,
                emitter,
                saturation: SATURATION,
                forward: CURRENT_GAIN,
                reverse: 1.0,
                pnp: false,
            };
            let diode = |from, to, saturation, thermal: f64| Part::Diode {
                from,
                to,
                saturation,
                ideality: thermal / THERMAL,
            };
            let resistance = SENSITIVITY_STOP + SENSITIVITY * (1.0 - sensitivity / 10.0);
            let parts = [
                ota(0.0),
                Part::Supply(POWER, BATTERY),
                Part::Resistor(POWER, MIDDLE, 56e3),
                Part::Resistor(MIDDLE, 0, 22e3),
                Part::Capacitor(MIDDLE, 0, 10e-6),
                // Input buffer.
                Part::Input(1),
                Part::Capacitor(1, 2, 10e-9),
                Part::Resistor(2, 3, 10e3),
                Part::Supply(24, BIAS),
                Part::Resistor(3, input_bias, 1e6),
                transistor(POWER, 3, 4),
                Part::Resistor(4, 0, 10e3),
                Part::Capacitor(4, 5, 1e-6),
                // Around the OTA. The trimmer is in the middle.
                Part::Resistor(5, 0, 1e6),
                Part::Resistor(5, 6, 1e3),
                Part::Resistor(6, 7, 1e3),
                Part::Resistor(6, POWER, 470e3),
                Part::Resistor(7, 0, 1e6),
                Part::Resistor(7, 9, 15e3),
                Part::Capacitor(7, 9, 10e-9),
                Part::Capacitor(9, 0, 1e-6),
                Part::Resistor(8, MIDDLE, 150e3),
                Part::Capacitor(8, MIDDLE, 1e-9),
                // Limits of its output.
                Part::Supply(22, HIGHEST - 0.6),
                Part::Supply(23, LOWEST + 0.6),
                diode(8, 22, 1e-14, THERMAL),
                diode(23, 8, 1e-14, THERMAL),
                // Phase splitter and detector.
                transistor(11, 8, 10),
                Part::Resistor(POWER, 11, 10e3),
                Part::Resistor(10, 0, 10e3),
                Part::Capacitor(11, 12, 10e-9),
                Part::Resistor(12, 0, 1e6),
                diode(0, 12, DIODE_SATURATION, DIODE_THERMAL),
                transistor(TIMING, 12, 0),
                Part::Capacitor(10, 13, 10e-9),
                Part::Resistor(13, 0, 1e6),
                diode(0, 13, DIODE_SATURATION, DIODE_THERMAL),
                transistor(TIMING, 13, 0),
                Part::Resistor(POWER, TIMING, 150e3),
                Part::Capacitor(TIMING, 0, 10e-6),
                transistor(POWER, TIMING, 15),
                Part::Resistor(15, BIAS_INPUT, f64::from(resistance)),
                diode(BIAS_INPUT, 0, BIAS_INPUT_SATURATION, THERMAL),
                // Output.
                Part::Capacitor(10, 17, 50e-9),
                Part::Resistor(17, 18, 10e3),
                Part::Resistor(18, OUTPUT, 1.0),
                Part::Resistor(OUTPUT, 0, 50e3),
            ];
            Self {
                circuit: Circuit::new(&parts, f64::from(rate)),
                ota: 0,
                pad,
            }
        }

        fn bias(&self) -> f64 {
            BIAS_INPUT_SATURATION * (self.circuit.voltage(BIAS_INPUT) / THERMAL).exp()
        }

        /// Returns the output, turned the same way as the model's, and the
        /// timing capacitor's voltage.
        fn run(&mut self, input: &[f32]) -> (Vec<f32>, Vec<f64>) {
            input
                .iter()
                .map(|x| {
                    let bias = self.bias() / self.pad;
                    self.circuit.replace(self.ota, ota(bias));
                    let y = -self.circuit.tick(f64::from(*x) * self.pad, OUTPUT) as f32;
                    (y, self.circuit.voltage(TIMING))
                })
                .unzip()
        }
    }

    /// Like [`Schematic::run`].
    fn model(sensitivity: f32, input: &[f32]) -> (Vec<f32>, Vec<f64>) {
        let mut fx = Keystone::new(RATE);
        fx.set_param(0, 10.0);
        fx.set_param(1, sensitivity);
        fx.reset();
        let mut step = |x: &f32| (fx.frame([*x; 2])[0], fx.circuitry.timing);
        input.iter().map(&mut step).unzip()
    }

    /// Size of one frequency in an impulse response, in dB.
    fn spectrum(response: &[f32], hz: f32, rate: f32) -> f32 {
        let step = std::f64::consts::TAU * f64::from(hz / rate);
        let (mut re, mut im) = (0.0, 0.0);
        for (n, y) in response.iter().enumerate() {
            let (s, c) = (step * n as f64).sin_cos();
            re += f64::from(*y) * c;
            im += f64::from(*y) * s;
        }
        db(re.hypot(im) as f32)
    }

    #[test]
    fn quiet_notes_follow_the_schematic() {
        const FINE: f32 = 192_000.0;
        const PULSE: f32 = 1e-3;
        let pulse = |rate: f32| {
            let mut x = vec![0.0; (rate * 0.06) as usize];
            x[0] = PULSE;
            x
        };
        // Gain in dB at 1 kHz, from the resistors: 9.5 V less two junctions
        // over the sensitivity control sets the OTA, which sees 2k of 17k.
        for (sensitivity, expected) in [(0.0, 11.5), (5.0, 17.0), (10.0, 37.0)] {
            let ours = model(sensitivity, &pulse(RATE)).0;
            let real = Schematic::original(sensitivity, FINE).run(&pulse(FINE)).0;
            let gain = |y: &[f32], hz, rate| spectrum(y, hz, rate) - db(PULSE);
            assert!((gain(&real, 1000.0, FINE) - expected).abs() < 0.5);
            for i in 0..=25_u8 {
                let hz = 80.0 * (f32::from(i) / 4.0).exp2();
                let (ours, real) = (gain(&ours, hz, RATE), gain(&real, hz, FINE));
                let error = (ours - real).abs();
                assert!(error < 0.25, "{sensitivity}, {hz} Hz: {ours} for {real} dB");
            }
        }
    }

    /// Compression, distortion and the voltage that sets the gain.
    #[test]
    fn held_notes_follow_the_schematic() {
        const FINE: f32 = 96_000.0;
        for (sensitivity, hz, volts) in [
            (0.0, 220.0, 0.6),
            (5.0, 220.0, 0.03),
            (5.0, 110.0, 0.15),
            (5.0, 440.0, 0.6),
            (10.0, 220.0, 0.03),
            (10.0, 220.0, 0.6),
        ] {
            let note = |rate: f32| sine(hz, volts, rate, (rate * 0.2) as usize);
            let ours = model(sensitivity, &note(RATE));
            let real = Schematic::new(sensitivity, FINE).run(&note(FINE));
            let case = format!("{sensitivity}, {volts} V at {hz} Hz");
            let timing = [ours.1.last(), real.1.last()].map(|v| *v.unwrap());
            assert!((timing[0] - timing[1]).abs() < 0.08, "{case}: {timing:?} V");
            let level = |y: &[f32], n: u8, rate| db(tone_level(y, hz * f32::from(n), rate));
            let fundamental = level(&real.0, 1, FINE);
            for n in 1..=7 {
                let (ours, real) = (level(&ours.0, n, RATE), level(&real.0, n, FINE));
                let error = (ours - real).abs();
                let limit = if n == 1 { 0.2 } else { 1.0 };
                assert!(
                    real < fundamental - 50.0 || error < limit,
                    "{case}, harmonic {n}: {ours} for {real} dB"
                );
            }
        }
    }

    /// A loud note, then a soft one: the click, the attack and the release.
    #[test]
    fn gain_moves_like_the_schematics() {
        let input = |rate: f32| {
            let mut x = sine(220.0, 0.6, rate, (rate * 0.15) as usize);
            x.extend(sine(220.0, 0.01, rate, (rate * 1.35) as usize));
            x
        };
        let ours = model(5.0, &input(RATE));
        let real = Schematic::new(5.0, RATE).run(&input(RATE));
        let peak = |y: &[f32], to: usize| {
            let from = to.saturating_sub((RATE / 220.0) as usize);
            db(y[from..to].iter().fold(0.0_f32, |m, x| m.max(x.abs())))
        };
        let power = |y: &[f32], to: usize| {
            let from = to - (RATE / 220.0) as usize;
            0.5 * db(y[from..to].iter().map(|x| x * x).sum::<f32>())
        };
        for ms in [5, 10, 20, 50, 100, 149, 200, 300, 500, 800, 1100, 1500] {
            let at = ms * RATE as usize / 1000;
            let error = ours.1[at - 1] - real.1[at - 1];
            // Largest while the first waves clip, where the model is simplest.
            assert!(error.abs() < 0.1, "{ms} ms: {error} V");
            // Not the peaks: clipped waves overshoot in the oversampler's filters.
            let levels = [&ours.0, &real.0].map(|y| power(y, at));
            assert!((levels[0] - levels[1]).abs() < 0.5, "{ms} ms: {levels:?}");
        }
        // The first peaks stand out by far before the gain comes down.
        let settled = peak(&ours.0, RATE as usize / 7);
        let click = peak(&ours.0, RATE as usize / 100);
        assert!(
            (12.0..20.0).contains(&(click - settled)),
            "{click} {settled}"
        );
    }

    #[test]
    fn is_about_as_loud_as_the_bypassed_signal() {
        let change = boost("keystone", &[]);
        assert!(NORMAL.contains(&change), "{change} dB");
        for sensitivity in [0.0, 10.0] {
            let other = boost("keystone", &[("sensitivity", sensitivity)]);
            assert!((other - change).abs() < 6.0, "{sensitivity}: {other} dB");
        }
    }

    #[test]
    fn a_loud_side_turns_the_other_down_equally() {
        let mut fx = effect("keystone", RATE, &[]);
        let mut left = sine(220.0, 0.3, RATE, 24_000);
        let mut right = sine(330.0, 0.003, RATE, 24_000);
        fx.process(&mut left, &mut right);
        let alone = run(
            &mut *effect("keystone", RATE, &[]),
            &sine(330.0, 0.003, RATE, 24_000),
        );
        let gain = |y: &[f32]| db(tone_level(y, 330.0, RATE));
        assert!(gain(&right) < gain(&alone) - 10.0);
    }

    #[test]
    fn sounds_the_same_at_every_rate() {
        let level = |rate: f32| {
            let mut fx = effect("keystone", rate, &[]);
            let note = sine(440.0, 0.2, rate, (rate * 0.3) as usize);
            db(tone_level(&run(&mut *fx, &note), 440.0, rate))
        };
        let expected = level(48_000.0);
        for rate in [44_100.0, 96_000.0, 192_000.0] {
            assert!((level(rate) - expected).abs() < 0.1, "{rate}");
        }
    }

    /// Harmonics over the fundamental.
    fn distortion(y: &[f32], hz: f32, rate: f32) -> f32 {
        let level = |n: u8| tone_level(y, hz * f32::from(n), rate);
        let sum: f32 = (2..=10).map(|n| level(n).powi(2)).sum();
        sum.sqrt() / level(1)
    }

    /// The original distorts loud pickups heavily, and this does not. Peaks of 0.45
    /// and 0.85 V are a strummed single coil and a hot humbucker.
    #[test]
    fn held_notes_of_loud_pickups_stay_clean() {
        const FINE: f32 = 96_000.0;
        for (volts, original, limits) in [(0.45, 0.05, 0.003..0.01), (0.85, 0.13, 0.01..0.03)] {
            let note = |rate: f32| sine(220.0, volts, rate, (rate * 0.4) as usize);
            let real = Schematic::original(5.0, FINE).run(&note(FINE)).0;
            let real = distortion(&real, 220.0, FINE);
            assert!(real > original, "{volts} V: {real}");
            let ours = distortion(&model(5.0, &note(RATE)).0, 220.0, RATE);
            assert!(limits.contains(&ours), "{volts} V: {ours}, was {real}");
        }
    }

    /// Two strings must not make a third note: products of 220 and 277 Hz.
    #[test]
    fn loud_chords_stay_clear() {
        let (a, b) = (220.0, 277.18);
        let [x, y] = [a, b].map(|hz| sine(hz, 0.425, RATE, 96_000));
        let chord: Vec<f32> = x.iter().zip(y).map(|(x, y)| x + y).collect();
        let output = model(5.0, &chord).0;
        let level = |hz| tone_level(&output, hz, RATE);
        let products = [b - a, a + b, 2.0 * a - b, 2.0 * b - a];
        let sum: f32 = products.iter().map(|hz| level(*hz).powi(2)).sum();
        let sum = db(sum.sqrt() / level(a).hypot(level(b)));
        assert!(sum < -30.0, "{sum} dB");
    }

    /// The pad must not move the threshold, nor how much is squashed.
    #[test]
    fn squashes_as_much_as_the_original() {
        const FINE: f32 = 96_000.0;
        for sensitivity in [0.0, 5.0, 10.0] {
            for volts in [0.003, 0.03, 0.1, 0.45] {
                let note = |rate: f32| sine(220.0, volts, rate, (rate * 0.3) as usize);
                let real = Schematic::original(sensitivity, FINE).run(&note(FINE)).0;
                let ours = model(sensitivity, &note(RATE)).0;
                let levels =
                    [(ours, RATE), (real, FINE)].map(|(y, r)| db(tone_level(&y, 220.0, r)));
                let error = (levels[0] - levels[1]).abs();
                assert!(error < 0.5, "{sensitivity}, {volts} V: {levels:?} dB");
            }
        }
    }

    #[test]
    fn aliases_are_80_db_below_the_note() {
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            for sensitivity in [0.0, 5.0, 10.0] {
                for hz in [659.3, 1318.5, 1975.5, 2637.0] {
                    for peak in [0.2, 0.7, 1.0] {
                        let mut fx = effect("keystone", rate, &[("sensitivity", sensitivity)]);
                        let output = run(&mut *fx, &sine(hz, peak, rate, 56_000));
                        let level = alias_level(&output, hz, rate);
                        let case = format!("{sensitivity}, {hz} Hz, {peak}, rate {rate}");
                        assert!(level < -80.0, "{level} dB at {case}");
                    }
                }
            }
        }
    }

    #[test]
    fn moving_controls_is_smooth() {
        let level = roughness_while_moving("keystone", 3e-4);
        assert!(level < -70.0, "{level} dB");
    }
}
