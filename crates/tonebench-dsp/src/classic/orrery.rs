//! Four-stage phaser after the original MXR Phase 90 of 1974, the version
//! without the feedback resistor that later ones have.
//!
//! An input buffer drives four all-pass stages, each an op-amp with 47 nF into
//! 24k in parallel with a JFET. A transistor adds the result to the buffer's
//! output. Component values: electrosmash.com/mxr-phase90, whose schematic the
//! tests rebuild. The JFETs work as resistors controlled by the oscillator, but
//! only for small signals: near their pinch-off a guitar bends them, which
//! gives the pedal its slight growl. Their current is a difference of two
//! squares, so each stage is solved exactly with one square root.
//!
//! Models of the JFET: R. Giampiccolo et al., "Wave Digital Model of the MXR Phase 90
//! Based on a Time-Varying Resistor Approximation of JFET Elements", DAFx-24.
//! F. Eichas et al., "Physical Modeling of the MXR Phase 90 Guitar Effect
//! Pedal", DAFx-14, measured how far the notches of a real one go. The bias point,
//! which is set by hand with a trimmer in every pedal, follows theirs.
//!
//! The original inverts the signal and this does not, so that it can be mixed
//! with an untreated one. Left and right share one oscillator.

use std::array::from_fn;

use crate::control::Controls;
use crate::drive::VOLTS;
use crate::lfo::Lfo;
use crate::one_pole::OnePole;
use crate::oversample::{Frame, Oversampler};
use crate::shaper::Shaper;
use crate::{Descriptor, Effect, Kind, ParamSpec, Taper};

/// Speed in Hz, so that it can follow the tempo. The slow end is that of the
/// 470k control fully in circuit. The fast end is the fastest published trace.
static PARAMS: [ParamSpec; 1] = [ParamSpec {
    id: "rate",
    name: "Speed",
    unit: "Hz",
    min: 0.14,
    max: 10.0,
    default: 0.6,
    taper: Taper::Log,
}];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "orrery",
    name: "Orrery",
    kind: Kind::Phaser,
    about: "One knob and four sweeping stages, from a slow swirl to a fast wobble.",
    inspired_by: Some("MXR Phase 90 (1974)"),
    params: &PARAMS,
    create: |rate| Box::new(Orrery::new(rate)),
};

/// The Zener diode's voltage, on which everything rests.
const REFERENCE: f64 = 5.1;
/// How close the op-amps get to ground and to the battery.
const HEADROOM: f64 = 1.5;
const LOWEST: f64 = HEADROOM - REFERENCE;
const HIGHEST: f64 = 9.0 - HEADROOM - REFERENCE;

/// 10 nF into 10k and 470k.
const INPUT_HZ: f32 = 33.16;
const INPUT_GAIN: f32 = 470.0 / 480.0;
/// 47 nF into the 150k at the output.
const OUTPUT_HZ: f32 = 22.4;

/// The four op-amps' delay at 1 MHz of bandwidth and a noise gain of two. It
/// moves the upper notch down by up to 3 %.
const STAGE_SECONDS: f64 = 4.0 * 2.0 / (std::f64::consts::TAU * 1e6);

const STAGE_CAPACITOR: f64 = 47e-9;
const STAGE_RESISTOR: f64 = 24e3;
/// 2N5952, which its data sheet lets pinch off anywhere from -1.3 to -3.5 V, with 4 to
/// 8 mA at zero gate voltage. Within that, these and [`BIAS`] are a fit to the sweep
/// that Eichas et al. measured (figure 8): the upper notch goes from about 0.5 to
/// 3.2 kHz and does not rest at the bottom.
const PINCH_OFF: f64 = -2.7;
const BETA: f64 = 4.8e-3 / (PINCH_OFF * PINCH_OFF);
/// Gate voltage, relative to the reference, halfway through the slow sweep. The one
/// that Giampiccolo et al. give for their transistor keeps the upper notch above
/// 1.5 kHz and the lower one above 250 Hz, where a guitar hardly shows them.
const BIAS: f64 = 2.52 - REFERENCE;

/// Makes the pedal as loud as the bypassed signal.
const MAKEUP: f32 = 0.87;

/// Frames between calculations of the oscillator, which is far slower.
const INTERVAL: u32 = 16;

/// The oscillator: 15 uF charged through the speed control by an op-amp that
/// changes sides when the voltage passes 24 % of its own output.
#[derive(Clone, Copy, Debug)]
struct Sweep {
    lfo: Lfo,
    /// Gate voltage relative to its middle, behind the bias network.
    gate: f64,
    until_update: u32,
    step: f64,
}

/// 150k over 150k + 470k.
const THRESHOLD: f64 = 150.0 / 620.0;
/// The gates see the capacitor through 3.9M against the trimmer's 1M.
const GATE_SHARE: f64 = 1.0 / 4.9;
/// 47 nF at the gates into 1M and 3.9M.
const GATE_SECONDS: f64 = 47e-9 * 3.9e6 / 4.9;

/// Voltage over the timing capacitor against [`REFERENCE`], `position` cycles
/// after its low point.
fn capacitor(position: f64, hz: f64) -> f64 {
    // The op-amp takes some milliseconds to change sides, because of the 10 nF
    // across it, and the capacitor charges on in the meantime. How much this
    // matters is a fit to the simulated oscillator.
    let late = 0.021 * hz.powf(0.785);
    let high = HIGHEST * (THRESHOLD + (1.0 - THRESHOLD) * late);
    let low = LOWEST * (THRESHOLD + (1.0 - THRESHOLD) * late);
    // The gates' bias network draws the capacitor towards its own voltage. That
    // counts at low speeds, when the control's resistance is high.
    let leak = 1.0 / (1.0 + 78.0 * hz);
    let bias = (4.9 * BIAS - MIDDLE) / 3.9;
    let [top, bottom] = [HIGHEST, LOWEST].map(|v| v + leak * (bias - v));
    // It charges towards the op-amp's output, which is further away below.
    let rise = ((top - high) / (top - low)).ln();
    let fall = ((low - bottom) / (high - bottom)).ln();
    let turn = rise / (rise + fall);
    if position < turn {
        top - (top - low) * (rise * position / turn).exp()
    } else {
        bottom + (high - bottom) * (fall * (position - turn) / (1.0 - turn)).exp()
    }
}

/// Middle of the capacitor's voltage at low speeds.
const MIDDLE: f64 = 0.5 * THRESHOLD * (HIGHEST + LOWEST);

impl Sweep {
    fn new() -> Self {
        Self {
            lfo: Lfo::default(),
            gate: 0.0,
            until_update: 0,
            step: 0.0,
        }
    }

    /// How far the JFETs are open: gate voltage above pinch-off.
    #[inline]
    fn tick(&mut self, hz: f32, rate: f32) -> f64 {
        if self.until_update == 0 {
            self.until_update = INTERVAL;
            let block = rate / INTERVAL as f32;
            self.lfo.tick(hz, block);
            let goal = capacitor(self.lfo.position(), f64::from(hz)) - MIDDLE;
            let share = 1.0 - (-1.0 / (GATE_SECONDS * f64::from(block))).exp();
            self.step = (goal * GATE_SHARE - self.gate) * share / f64::from(INTERVAL);
        }
        self.until_update -= 1;
        self.gate += self.step;
        BIAS + self.gate - PINCH_OFF
    }
}

/// The four all-pass stages, left and right.
#[derive(Clone, Copy, Debug)]
struct Stages {
    /// Conductance of a capacitor over one time step.
    capacitor: f64,
    /// That in parallel with the fixed resistor, as a resistance.
    resistance: f64,
    /// Current source that stands for each capacitor's past.
    past: [[f64; 2]; 4],
}

impl Stages {
    fn new(rate: f64) -> Self {
        let capacitor = 2.0 * STAGE_CAPACITOR * rate;
        Self {
            capacitor,
            resistance: 1.0 / (capacitor + 1.0 / STAGE_RESISTOR),
            past: [[0.0; 2]; 4],
        }
    }

    #[inline(always)]
    fn tick(&mut self, input: [f64; 2], open: f64) -> [f64; 2] {
        let total = self.capacitor + 1.0 / STAGE_RESISTOR;
        let near = BETA * open.max(0.0).powi(2);
        let mut x = input;
        for past in &mut self.past {
            // JFET current: beta (max(open, 0)² - far²), where far is
            // max(open - v, 0). Solved for far, then for the voltage v.
            let v: [f64; 2] = from_fn(|i| {
                let current = self.capacitor * x[i] + past[i];
                let q = total * open + near - current;
                let root = (total * total + 4.0 * BETA * q.max(0.0)).sqrt();
                // Below zero the JFET plays no part and this is a resistor.
                open - (root - total) * (0.5 / BETA) - q.min(0.0) * self.resistance
            });
            *past = from_fn(|i| 2.0 * self.capacitor * (v[i] - x[i]) - past[i]);
            x = from_fn(|i| (2.0 * v[i] - x[i]).clamp(LOWEST, HIGHEST));
        }
        x
    }
}

/// Collector voltage of the mixing transistor for the sum of its two inputs,
/// in volts around their resting points.
///
/// A PNP transistor with 150k from each input and from collector to base, 56k
/// from the collector to ground and 150k behind the output capacitor, which
/// keeps its charge from `resting`. Saturation current and gain are those of a
/// typical small-signal type; neither matters much.
fn collector(sum: f64, resting: Option<f64>) -> f64 {
    const RESISTOR: f64 = 150e3;
    const THERMAL: f64 = 0.02585;
    const SATURATION: f64 = 1e-14;
    const CURRENT_GAIN: f64 = 200.0;
    // Bisection of the voltage from base to emitter.
    let (mut low, mut high) = (0.0, 1.0);
    let mut volts = 0.0;
    for _ in 0..50 {
        let v = 0.5 * (low + high);
        let current = SATURATION * f64::exp(v / THERMAL);
        let feedback = (sum + 2.0 * v) / RESISTOR + current / CURRENT_GAIN;
        volts = REFERENCE - v - feedback * RESISTOR;
        let load = resting.map_or(0.0, |r| (volts - r) / RESISTOR);
        if current + feedback > volts / 56e3 + load {
            high = v;
        } else {
            low = v;
        }
    }
    // Saturated, it stays just below the emitter.
    volts.min(REFERENCE - 0.05)
}

/// Everything between the input and output capacitors, at the inner rate.
struct Circuitry {
    stages: Stages,
    /// The op-amps' delay as a share of a step.
    delay: f64,
    before: [f64; 2],
    mixer: Shaper,
}

impl Circuitry {
    fn new(rate: f64) -> Self {
        let resting = collector(0.0, None);
        let mixer = Shaper::new(8.0, |sum| resting - collector(sum, Some(resting)));
        Self {
            stages: Stages::new(rate),
            delay: STAGE_SECONDS * rate,
            before: [0.0; 2],
            mixer,
        }
    }

    #[inline(always)]
    fn tick(&mut self, input: Frame, open: f64) -> Frame {
        let dry = input.map(|x| f64::from(x).clamp(LOWEST, HIGHEST));
        let wet = self.stages.tick(dry, open);
        let sum = from_fn(|i| dry[i] + wet[i] + self.delay * (self.before[i] - wet[i]));
        self.before = wet;
        self.mixer.value(sum).map(|y| y as f32)
    }

    fn reset(&mut self) {
        self.stages.past = [[0.0; 2]; 4];
        self.before = [0.0; 2];
    }
}

struct Orrery {
    rate: f32,
    controls: Controls<1, 1>,
    sweep: Sweep,
    oversampler: Oversampler,
    circuitry: Circuitry,
    input: OnePole,
    input_coefficient: f32,
    output: OnePole,
    output_coefficient: f32,
}

impl Orrery {
    fn new(rate: f32) -> Self {
        // Aliases stay below -75 dB with half the usual oversampling.
        let oversampler = Oversampler::new(2.0 * rate);
        Self {
            rate,
            controls: Controls::new(&PARAMS, rate, |p| p),
            sweep: Sweep::new(),
            circuitry: Circuitry::new(f64::from(rate * oversampler.factor())),
            oversampler,
            input: OnePole::default(),
            input_coefficient: OnePole::coefficient(INPUT_HZ, rate),
            output: OnePole::default(),
            output_coefficient: OnePole::coefficient(OUTPUT_HZ, rate),
        }
    }

    /// One frame in volts with the JFETs `open` by so much.
    #[inline(always)]
    fn frame(&mut self, input: Frame, open: f64) -> Frame {
        let input = self.input.high(self.input_coefficient, input);
        let circuitry = &mut self.circuitry;
        let mixed = self
            .oversampler
            .process(input.map(|x| x * INPUT_GAIN), |x| circuitry.tick(x, open));
        self.output.high(self.output_coefficient, mixed)
    }
}

impl Effect for Orrery {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap(|p| p);
        self.sweep = Sweep::new();
        self.oversampler.reset();
        self.circuitry.reset();
        self.input = OnePole::default();
        self.output = OnePole::default();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            let &[hz] = self.controls.tick(|p| p);
            let open = self.sweep.tick(hz, self.rate);
            let output = self.frame([*l * VOLTS, *r * VOLTS], open);
            [*l, *r] = output.map(|y| y * MAKEUP / VOLTS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit::{Circuit, Node, Part};
    use crate::measure::{
        alias_level, chord, db, effect, loudness, roughness_while_moving, run, sine, tone_level,
    };

    const RATE: f32 = 48_000.0;
    /// Rate of the simulations.
    const FINE: f32 = 192_000.0;

    /// A TL061.
    fn op_amp(plus: Node, minus: Node, out: Node) -> Part {
        Part::OpAmp {
            plus,
            minus,
            out,
            bandwidth: 1e6,
            slew: 3.5e6,
            low: HEADROOM,
            high: 9.0 - HEADROOM,
        }
    }

    const OUTPUT: Node = 21;

    /// The whole signal path with the gates held at `open` above pinch-off.
    fn schematic(open: f64) -> Vec<Part> {
        const REF: Node = 1;
        const GATE: Node = 2;
        let mut parts = vec![
            Part::Supply(REF, REFERENCE),
            Part::Supply(GATE, REFERENCE + PINCH_OFF + open),
            Part::Input(3),
            Part::Resistor(3, 4, 10e3),
            Part::Capacitor(4, 5, 10e-9),
            Part::Resistor(5, REF, 470e3),
            op_amp(5, 6, 6),
        ];
        for stage in 0..4 {
            let input = 6 + 3 * stage;
            let (plus, minus, out) = (input + 1, input + 2, input + 3);
            parts.extend([
                Part::Resistor(input, minus, 10e3),
                Part::Resistor(minus, out, 10e3),
                Part::Capacitor(input, plus, 47e-9),
                Part::Resistor(plus, REF, 24e3),
                Part::Jfet {
                    drain: plus,
                    gate: GATE,
                    source: REF,
                    beta: BETA,
                    pinch: PINCH_OFF,
                    lambda: 4e-3,
                },
                op_amp(plus, minus, out),
            ]);
        }
        let (base, collector) = (19, 20);
        parts.extend([
            Part::Resistor(6, base, 150e3),
            Part::Resistor(18, base, 150e3),
            Part::Resistor(base, collector, 150e3),
            Part::Transistor {
                collector,
                base,
                emitter: REF,
                saturation: 1e-14,
                forward: 200.0,
                reverse: 4.0,
                pnp: true,
            },
            Part::Resistor(collector, 0, 56e3),
            Part::Capacitor(collector, OUTPUT, 47e-9),
            Part::Resistor(OUTPUT, 0, 150e3),
        ]);
        parts
    }

    /// Both in volts.
    fn model(input: &[f32], open: f64) -> Vec<f32> {
        let mut fx = Orrery::new(RATE);
        input.iter().map(|x| fx.frame([*x; 2], open)[0]).collect()
    }

    /// Size of one frequency in an impulse response.
    fn spectrum(response: &[f32], hz: f32, rate: f32) -> f32 {
        let step = std::f64::consts::TAU * f64::from(hz / rate);
        let (mut re, mut im) = (0.0, 0.0);
        for (n, y) in response.iter().enumerate() {
            let (s, c) = (step * n as f64).sin_cos();
            re += f64::from(*y) * c;
            im += f64::from(*y) * s;
        }
        re.hypot(im) as f32
    }

    /// Small-signal impulse responses of the model and of the schematic, each
    /// with its rate.
    fn responses(open: f64) -> [(Vec<f32>, f32); 2] {
        let pulse = |rate: f32| {
            let mut x = vec![0.0; (rate * 0.05) as usize];
            x[0] = 1e-3;
            x
        };
        let mut real = Circuit::new(&schematic(open), f64::from(FINE));
        [
            (model(&pulse(RATE), open), RATE),
            (real.run(&pulse(FINE), OUTPUT), FINE),
        ]
    }

    /// Six steps per octave from 80 Hz to 6 kHz.
    fn frequencies() -> impl Iterator<Item = f32> {
        (0..38).map(|i| 80.0 * (f32::from(i as u8) / 6.0).exp2())
    }

    #[test]
    fn notches_and_response_follow_the_schematic() {
        // Over the whole sweep, and with the JFETs shut.
        for open in [-0.1, 0.024, 0.1, 0.171, 0.32] {
            let pair = responses(open);
            // Each notch as frequency and depth, searched around the frequency
            // where the four stages turn the signal by 180 or 540 degrees.
            let resistance = 1.0 / (1.0 / STAGE_RESISTOR + 2.0 * BETA * open.max(0.0));
            let corner = 1.0 / (std::f64::consts::TAU * resistance * STAGE_CAPACITOR);
            let mut notches = Vec::new();
            for turn in [22.5_f64, 67.5] {
                let expected = (corner * turn.to_radians().tan()) as f32;
                let [ours, real] = pair.each_ref().map(|(response, rate)| {
                    (-60..=60)
                        .map(|i| expected * (1.0 + 0.001 * i as f32))
                        .map(|hz| (hz, db(spectrum(response, hz, *rate) / 1e-3)))
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                        .unwrap()
                });
                let detune = ours.0 / real.0 - 1.0;
                assert!(detune.abs() < 0.006, "{open}: {ours:?} for {real:?}");
                assert!(ours.1 < -30.0 && real.1 < -30.0, "{ours:?} {real:?}");
                notches.push(real.0);
            }
            for hz in frequencies() {
                let [ours, real] = pair
                    .each_ref()
                    .map(|(response, rate)| db(spectrum(response, hz, *rate) / 1e-3));
                // On the walls of a notch, a fraction of a percent in its
                // frequency is decibels.
                let near = notches.iter().any(|n| (hz / n).log2().abs() < 0.17);
                let limit = if near { 2.0 } else { 0.3 };
                let error = (ours - real).abs();
                assert!(error < limit, "{open}, {hz} Hz: {ours} for {real} dB");
            }
        }
    }

    #[test]
    fn distortion_follows_the_schematic() {
        for (open, hz, volts) in [
            (0.05, 220.0, 0.15),
            (0.05, 440.0, 0.03),
            (0.17, 110.0, 0.15),
            (0.17, 440.0, 0.6),
            (0.3, 220.0, 0.6),
        ] {
            let tone = |rate: f32| sine(hz, volts, rate, (16.0 * rate / hz) as usize);
            let ours = model(&tone(RATE), open);
            let mut circuit = Circuit::new(&schematic(open), f64::from(FINE));
            let real = circuit.run(&tone(FINE), OUTPUT);
            for n in 1..=7_u8 {
                let level = |y: &[f32], rate| db(tone_level(y, hz * f32::from(n), rate) / volts);
                let (ours, real) = (level(&ours, RATE), level(&real, FINE));
                assert!(
                    real < -50.0 || (ours - real).abs() < 0.3,
                    "{open}, {volts} V at {hz} Hz, harmonic {n}: {ours} for {real} dB"
                );
            }
        }
    }

    /// The oscillator alone. Returns its frequency and one cycle of the gate
    /// voltage from its lowest point on, relative to the middle of the sweep.
    fn oscillator(speed_resistor: f64, seconds: f64) -> (f64, Vec<f64>) {
        const RATE: f64 = 8_000.0;
        let middle = REFERENCE + MIDDLE;
        let gate = REFERENCE + BIAS;
        let parts = [
            Part::Supply(1, REFERENCE),
            // The trimmer's voltage.
            Part::Supply(2, (gate * 4.9 - middle) / 3.9),
            Part::Resistor(2, 3, 1e6),
            Part::Capacitor(3, 1, 47e-9),
            Part::Resistor(3, 4, 3.9e6),
            Part::Capacitor(4, 0, 15e-6),
            Part::Resistor(4, 5, 150e3),
            Part::Capacitor(5, 6, 10e-9),
            Part::Resistor(1, 7, 150e3),
            Part::Resistor(7, 6, 470e3),
            Part::Resistor(4, 6, speed_resistor),
            op_amp(7, 5, 6),
            // Something to push it off its balance.
            Part::Input(8),
            Part::Resistor(8, 5, 1e9),
        ];
        let mut circuit = Circuit::new(&parts, RATE);
        let gates: Vec<f64> = (0..(seconds * RATE) as usize)
            .map(|_| circuit.tick(9.0, 3) - gate)
            .collect();
        let lows: Vec<usize> = (gates.len() / 3..gates.len() - 1)
            .filter(|i| gates[*i] < gates[i - 1] && gates[*i] <= gates[i + 1])
            .collect();
        let [.., from, to] = lows[..] else {
            panic!("it does not oscillate")
        };
        (RATE / (to - from) as f64, gates[from..to].to_vec())
    }

    #[test]
    fn the_sweep_follows_the_oscillator() {
        // The slowest and the fastest speed, and two between them.
        for (resistor, seconds, limit) in [
            (470e3, 32.0, 0.003),
            (100e3, 5.0, 0.003),
            (22e3, 2.0, 0.004),
            (4.6e3, 1.0, 0.007),
        ] {
            let (hz, real) = oscillator(resistor, seconds);
            let mut sweep = Sweep::new();
            let cycle = (f64::from(RATE) / hz) as usize;
            let gates: Vec<f64> = (0..cycle * 4)
                .map(|_| sweep.tick(hz as f32, RATE) + PINCH_OFF - BIAS)
                .collect();
            let gates = &gates[2 * cycle..];
            let low = (0..cycle)
                .min_by(|a, b| gates[*a].total_cmp(&gates[*b]))
                .unwrap();
            for i in 0..100 {
                let real = real[i * real.len() / 100];
                let ours = gates[low + i * cycle / 100];
                assert!(
                    (ours - real).abs() < limit,
                    "{hz} Hz, {i} %: {ours} V for {real} V"
                );
            }
        }
    }

    /// The upper notch of the measured pedal goes from about 0.4 to 3.2 kHz.
    #[test]
    fn the_notches_sweep_through_the_guitar() {
        let mut sweep = Sweep::new();
        let notches: Vec<f64> = (0..20 * RATE as usize)
            .map(|_| {
                let open = sweep.tick(0.2, RATE).max(0.0);
                let conductance = 2.0 * BETA * open + 1.0 / STAGE_RESISTOR;
                // Four stages together turn by three half turns there.
                let corner = conductance / (std::f64::consts::TAU * STAGE_CAPACITOR);
                corner * (1.0 + 2.0_f64.sqrt())
            })
            .skip(5 * RATE as usize)
            .collect();
        let low = notches.iter().copied().fold(f64::MAX, f64::min);
        let high = notches.iter().copied().fold(0.0, f64::max);
        println!("{low:.0} to {high:.0} Hz");
        assert!(
            low < 500.0 && (2800.0..4200.0).contains(&high),
            "{low} {high}"
        );
        // It does not rest at the bottom for long.
        let resting = notches.iter().filter(|hz| **hz < low * 1.05).count();
        assert!(
            resting * 4 < notches.len(),
            "{resting} of {}",
            notches.len()
        );
    }

    #[test]
    fn is_as_loud_as_the_bypassed_signal() {
        let strum = chord(0.3, RATE);
        let input: Vec<f32> = strum
            .iter()
            .cycle()
            .take(8 * strum.len())
            .copied()
            .collect();
        let output = run(&mut *effect("orrery", RATE, &[]), &input);
        let change = loudness(&output, RATE) - loudness(&input, RATE);
        assert!(change.abs() < 0.5, "{change} dB");
    }

    /// Full scale, where the op-amps clip, with the sweep standing still.
    #[test]
    fn aliases_are_60_db_below_the_note() {
        for rate in [44_100.0, 48_000.0] {
            let mut fx = Orrery::new(rate);
            let output: Vec<f32> = sine(1318.5, VOLTS, rate, 40_000)
                .iter()
                .map(|x| fx.frame([*x; 2], 0.171)[0])
                .collect();
            let level = alias_level(&output, 1318.5, rate);
            assert!(level < -72.0, "{level} dB at {rate}");
        }
    }

    #[test]
    fn moving_the_speed_is_smooth() {
        let level = roughness_while_moving("orrery", 3e-4);
        assert!(level < -80.0, "{level} dB");
    }
    #[test]
    fn sounds_the_same_at_every_rate() {
        // Just beside the upper notch.
        let level = |rate: f32| {
            let mut fx = Orrery::new(rate);
            let tone = sine(3_000.0, 0.1, rate, (rate * 0.1) as usize);
            let output: Vec<f32> = tone.iter().map(|x| fx.frame([*x; 2], 0.171)[0]).collect();
            db(tone_level(&output, 3_000.0, rate))
        };
        let expected = level(48_000.0);
        for rate in [44_100.0, 96_000.0, 192_000.0] {
            assert!((level(rate) - expected).abs() < 0.1, "{rate}");
        }
    }
}
