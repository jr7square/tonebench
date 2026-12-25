//! Compares a model with a simulation of its whole schematic.

use std::f64::consts::TAU;

use crate::circuit::{Circuit, Node, Part};
use crate::drive::VOLTS;
use crate::measure::{alias_level, chord, db, effect, loudness, roughness_while_moving, run, sine};

const RATE: f32 = 48_000.0;
/// Simulation steps per sample.
const STEPS: usize = 8;
const FREQUENCIES: [f32; 8] = [80.0, 150.0, 300.0, 600.0, 1200.0, 2400.0, 4000.0, 6000.0];
/// Harmonics weaker than this against the fundamental are not compared.
const FLOOR: f32 = -50.0;

/// A silicon signal diode, the same as in `diode.rs`.
pub(super) fn diode(from: Node, to: Node) -> Part {
    Part::Diode {
        from,
        to,
        saturation: 2.52e-9,
        ideality: 0.0453 / crate::circuit::VT,
    }
}

/// A resistor from `a` to `middle` and a capacitor from there to `b`.
pub(super) fn series(a: Node, middle: Node, b: Node, (ohms, farads): (f64, f64)) -> [Part; 2] {
    [
        Part::Resistor(a, middle, ohms),
        Part::Capacitor(middle, b, farads),
    ]
}

/// A schematic with its knobs set, and the model's settings that match it.
pub(super) struct Reference {
    pub(super) id: &'static str,
    pub(super) settings: Vec<(&'static str, f32)>,
    pub(super) parts: Vec<Part>,
    pub(super) output: Node,
    /// Gain the model adds at its output.
    pub(super) gain: f64,
}

impl Reference {
    /// Output for a function of the time in samples.
    fn simulate(&self, len: usize, input: impl Fn(f64) -> f64) -> Vec<f32> {
        let mut circuit = Circuit::new(&self.parts, f64::from(RATE) * STEPS as f64);
        let rest = circuit.voltage(self.output);
        (0..len * STEPS)
            .map(|n| (circuit.tick(input(n as f64 / STEPS as f64), self.output) - rest) as f32)
            .collect()
    }

    fn model(&self, input: &[f32]) -> Vec<f32> {
        let input: Vec<f32> = input.iter().map(|x| x / VOLTS).collect();
        let scale = f64::from(VOLTS) / self.gain;
        let mut fx = effect(self.id, RATE, &self.settings);
        run(&mut *fx, &input)
            .iter()
            .map(|x| (f64::from(*x) * scale) as f32)
            .collect()
    }

    /// The schematic's gain in dB for a tiny signal.
    pub(super) fn response(&self, frequencies: &[f32]) -> Vec<f32> {
        // One step long, so its spectrum is flat over the audible range.
        let pulse = 1e-4;
        let output = self.simulate(4800, |t| if t == 0.0 { pulse } else { 0.0 });
        frequencies
            .iter()
            .map(|hz| db((level(&output, f64::from(hz / RATE) / STEPS as f64) / pulse) as f32))
            .collect()
    }

    fn model_response(&self) -> Vec<f32> {
        let mut input = [0.0; 4800];
        input[0] = 2e-5;
        let output = self.model(&input);
        FREQUENCIES
            .iter()
            .map(|hz| db((level(&output, f64::from(hz / RATE)) / 2e-5) as f32))
            .collect()
    }

    /// Largest difference in dB from 80 Hz to 6 kHz.
    pub(super) fn assert_response(&self, limit: f32) {
        let (expected, model) = (self.response(&FREQUENCIES), self.model_response());
        for ((hz, e), m) in FREQUENCIES.iter().zip(&expected).zip(&model) {
            assert!(
                (e - m).abs() < limit,
                "{:?} at {hz} Hz: {m} dB, not {e}",
                self.settings
            );
        }
    }

    /// Fundamental and harmonics 2 to 7 in dB: those of the schematic, then
    /// those of the model. `period` is in samples.
    fn harmonics(&self, volts: f32, period: usize) -> [Vec<f32>; 2] {
        let len = (2880_usize.div_ceil(period) + 2) * period;
        let wave = |t: f64| f64::from(volts) * (TAU * t / period as f64).sin();
        let input: Vec<f32> = (0..len).map(|n| wave(n as f64) as f32).collect();
        [(self.simulate(len, wave), STEPS), (self.model(&input), 1)].map(|(output, steps)| {
            let cycle = period * steps;
            let last = &output[output.len() - 2 * cycle..];
            (1..=7)
                .map(|n| db((level(last, f64::from(n) / cycle as f64) / cycle as f64) as f32))
                .collect()
        })
    }

    /// Checks the fundamental, and harmonics above the floor, within `limit` dB.
    pub(super) fn assert_harmonics(&self, volts: f32, period: usize, limit: f32) {
        let [expected, model] = self.harmonics(volts, period);
        for (n, (e, m)) in expected.iter().zip(&model).enumerate() {
            let audible = e.max(*m) > expected[0] + FLOOR;
            assert!(
                !audible || (e - m).abs() < limit,
                "{:?} with {volts} V, harmonic {}: {model:.1?} dB, not {expected:.1?}",
                self.settings,
                n + 1
            );
        }
    }
}

/// Amplitude spectrum of a signal at a frequency in cycles per sample.
fn level(signal: &[f32], frequency: f64) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (n, x) in signal.iter().enumerate() {
        let (s, c) = (TAU * frequency * n as f64).sin_cos();
        re += f64::from(*x) * c;
        im += f64::from(*x) * s;
    }
    f64::hypot(re, im)
}

/// Prints the largest differences over all settings, levels and notes.
pub(super) fn survey(references: impl Iterator<Item = Reference>) {
    let mut worst = (0.0_f32, 0.0_f32);
    std::thread::scope(|scope| {
        let jobs: Vec<_> = references
            .map(|reference| {
                scope.spawn(move || {
                    let (expected, model) =
                        (reference.response(&FREQUENCIES), reference.model_response());
                    let response = expected
                        .iter()
                        .zip(&model)
                        .fold(0.0_f32, |w, (e, m)| w.max((e - m).abs()));
                    println!("{:?} response {response:.2}", reference.settings);
                    let mut harmonic = 0.0_f32;
                    for volts in [0.03, 0.15, 0.6] {
                        for period in [436, 218, 109] {
                            let [e, m] = reference.harmonics(volts, period);
                            let error = (0..7)
                                .filter(|&n| e[n].max(m[n]) > e[0] + FLOOR)
                                .fold(0.0_f32, |w, n| w.max((e[n] - m[n]).abs()));
                            if error > 1.0 {
                                println!(
                                    "{:?} {volts} V /{period}: {error:.2} {e:.1?} {m:.1?}",
                                    reference.settings
                                );
                            }
                            harmonic = harmonic.max(error);
                        }
                    }
                    (response, harmonic)
                })
            })
            .collect();
        for job in jobs {
            let (response, harmonic) = job.join().expect("a comparison failed");
            worst = (worst.0.max(response), worst.1.max(harmonic));
        }
    });
    println!(
        "worst response {:.2} dB, harmonic {:.2} dB",
        worst.0, worst.1
    );
}

/// Our models with everything turned up that makes aliases.
const LOUDEST: [(&str, &[(&str, f32)]); 2] = [
    (
        "monolith",
        &[("distortion", 10.0), ("filter", 0.0), ("volume", 10.0)],
    ),
    ("summit", &[("dist", 10.0), ("tone", 10.0), ("level", 10.0)]),
];

/// Full-scale input at the top of the neck.
#[test]
fn aliases_are_60_db_below_the_note() {
    for rate in [44_100.0, 48_000.0] {
        for hz in [659.3, 1318.5] {
            let input = sine(hz, 1.0, rate, 40_000);
            for (id, settings) in LOUDEST {
                let output = run(&mut *effect(id, rate, settings), &input);
                let level = alias_level(&output, hz, rate);
                assert!(level < -60.0, "{id}: {level} dB, {hz} Hz at {rate}");
            }
        }
    }
}

/// The default settings are about as loud as the bypassed signal.
#[test]
fn defaults_are_at_unity_loudness() {
    let input = chord(0.3, RATE);
    let dry = loudness(&input, RATE);
    for (id, _) in LOUDEST {
        let change = loudness(&run(&mut *effect(id, RATE, &[]), &input), RATE) - dry;
        assert!(change.abs() < 0.5, "{id}: {change} dB");
    }
}

/// The resting points are exact, so nothing thumps either.
#[test]
fn silence_stays_silent() {
    for (id, settings) in LOUDEST {
        let output = run(&mut *effect(id, RATE, settings), &[0.0; 4800]);
        let peak = output.iter().fold(0.0_f32, |m, x| m.max(x.abs()));
        assert!(peak < 1e-6, "{id}: {peak}");
    }
}

/// Played softly, so that the circuits themselves add no treble.
#[test]
fn moving_controls_is_smooth() {
    for (id, _) in LOUDEST {
        let level = roughness_while_moving(id, 1e-5);
        assert!(level < -60.0, "{id}: {level} dB");
    }
}

/// The time constants must not depend on the host's rate.
#[test]
fn sounds_the_same_at_every_rate() {
    for (id, _) in LOUDEST {
        let level = |rate: f32| {
            let output = run(&mut *effect(id, rate, &[]), &chord(0.1, rate));
            loudness(&output, rate)
        };
        let reference = level(48_000.0);
        for rate in [44_100.0, 96_000.0, 192_000.0] {
            let change = level(rate) - reference;
            assert!(change.abs() < 0.1, "{id} at {rate}: {change} dB");
        }
    }
}

/// Prints the share of one core at 48 kHz, for release builds.
#[test]
#[ignore = "a measurement"]
fn cost() {
    let input = chord(0.3, RATE);
    for (id, settings) in LOUDEST {
        for settings in [settings, &[]] {
            let mut fx = effect(id, RATE, settings);
            // The best of many, as other programs only ever slow it down.
            let best = (0..20)
                .map(|_| {
                    let (mut left, mut right) = (input.clone(), input.clone());
                    let start = std::time::Instant::now();
                    for (l, r) in left.chunks_mut(64).zip(right.chunks_mut(64)) {
                        fx.process(l, r);
                    }
                    start.elapsed().as_secs_f32() / (input.len() as f32 / RATE)
                })
                .fold(f32::MAX, f32::min);
            println!("{id}: {:.2} %", best * 100.0);
        }
    }
}
