//! Compares models with simulations of their whole schematics.

use std::f64::consts::TAU;

use crate::circuit::{Circuit, Node, Part};
use crate::drive::VOLTS;
use crate::measure::{db, effect, run};

const RATE: f32 = 48_000.0;
/// Simulation steps per sample of the model.
const STEPS: usize = 4;

/// Amplitude of a sine that fits into `signal` a whole number of times.
/// `period` is the signal's length in seconds.
fn level(signal: &[f32], hz: f64, period: f64) -> f32 {
    let step = TAU * hz * period / signal.len() as f64;
    let (mut re, mut im) = (0.0, 0.0);
    for (n, x) in signal.iter().enumerate() {
        let (s, c) = (step * n as f64).sin_cos();
        re += f64::from(*x) * c;
        im += f64::from(*x) * s;
    }
    (2.0 * re.hypot(im) / signal.len() as f64) as f32
}

/// The circuit's answer to a signal in volts that repeats every `period`
/// seconds, over the last period of `seconds`.
fn simulate(
    parts: &[Part],
    output: Node,
    signal: impl Fn(f64) -> f64,
    seconds: f64,
    period: f64,
) -> Vec<f32> {
    let rate = f64::from(RATE) * STEPS as f64;
    let input: Vec<f32> = (0..(seconds * rate) as usize)
        .map(|n| signal(n as f64 / rate) as f32)
        .collect();
    let output = Circuit::new(parts, rate).run(&input, output);
    output[output.len() - (period * rate).round() as usize..].to_vec()
}

/// Small-signal gain in dB from one node of a schematic to another, for a
/// multiple of 80 Hz.
pub(super) fn gain_between(parts: &[Part], (from, to): (Node, Node), hz: f64) -> f32 {
    let level_at = |node| {
        let signal = |t: f64| 1e-4 * (TAU * hz * t).sin();
        level(&simulate(parts, node, signal, 0.05, 0.0125), hz, 0.0125)
    };
    db(level_at(to) / level_at(from))
}

/// Frequencies from 80 Hz to 6 kHz, all multiples of 80 Hz.
const FREQUENCIES: [f64; 12] = [
    80.0, 160.0, 240.0, 400.0, 640.0, 960.0, 1360.0, 2000.0, 2880.0, 3920.0, 4960.0, 6000.0,
];

/// A model at some settings, and its schematic with the node of the output.
/// `gain` is what the model multiplies the circuit's output by.
pub(super) struct Comparison<'a> {
    pub(super) id: &'a str,
    pub(super) settings: &'a [(&'a str, f32)],
    pub(super) gain: f64,
    pub(super) parts: &'a [Part],
    pub(super) output: Node,
}

impl Comparison<'_> {
    /// The last `period` of `seconds` of the schematic's and the model's answers
    /// to a signal in volts, both in volts.
    fn play(&self, signal: impl Fn(f64) -> f64, seconds: f64, period: f64) -> [Vec<f32>; 2] {
        let rate = f64::from(RATE);
        let real = simulate(self.parts, self.output, &signal, seconds, period);
        let input: Vec<f32> = (0..(seconds * rate) as usize)
            .map(|n| signal(n as f64 / rate) as f32 / VOLTS)
            .collect();
        let ours = run(&mut *effect(self.id, RATE, self.settings), &input);
        let volts = VOLTS / self.gain as f32;
        let ours = ours[ours.len() - (period * rate).round() as usize..].iter();
        [real, ours.map(|x| x * volts).collect()]
    }

    /// Gains in dB for small signals at each of the frequencies: the
    /// schematic's and the model's.
    pub(super) fn responses(&self) -> Vec<[f32; 2]> {
        const EACH: f64 = 5e-5;
        // All at once, with phases that keep the sum low.
        let signal = |t: f64| {
            let tones = FREQUENCIES.iter().enumerate();
            tones
                .map(|(i, hz)| EACH * (TAU * hz * t + 0.5 * (i * i) as f64).sin())
                .sum()
        };
        let answers = self.play(signal, 0.075, 0.0125);
        let gain = |hz| {
            answers
                .each_ref()
                .map(|x| db(level(x, hz, 0.0125) / EACH as f32))
        };
        FREQUENCIES.map(gain).to_vec()
    }

    /// Levels in dB of harmonics 1 to 7 of a sine of `hz`, a multiple of 10,
    /// with a peak of `volts`: the fundamental against the input, the others
    /// against the fundamental. The schematic's and the model's.
    pub(super) fn harmonics(&self, hz: f64, volts: f64) -> Vec<[f32; 2]> {
        let period = if hz % 20.0 == 0.0 { 0.05 } else { 0.1 };
        let answers = self.play(|t| volts * (TAU * hz * t).sin(), period + 0.06, period);
        (1..=7)
            .map(|n| {
                answers.each_ref().map(|x| {
                    let first = level(x, hz, period);
                    let against = if n == 1 { volts as f32 } else { first };
                    db(level(x, hz * f64::from(n), period) / against)
                })
            })
            .collect()
    }

    /// Checks the frequency response, and the spectrum of each note, given in hertz
    /// and volts.
    pub(super) fn check(&self, notes: &[(f64, f64)]) {
        let settings = self.settings;
        for (hz, [real, ours]) in FREQUENCIES.iter().zip(self.responses()) {
            assert!(
                (ours - real).abs() < 1.0,
                "{settings:?}, {hz} Hz: {real} dB, not {ours}"
            );
        }
        for (hz, volts) in notes {
            for (n, [real, ours]) in (1..).zip(self.harmonics(*hz, *volts)) {
                // Harmonics that are 40 dB down are hidden behind the note.
                let limit = if real.max(ours) < -40.0 { 1.5 } else { 1.0 };
                assert!(
                    (ours - real).abs() < limit || real.max(ours) < -50.0,
                    "{settings:?}, {volts} V at {hz} Hz, harmonic {n}: {real} dB, not {ours}"
                );
            }
        }
    }

    /// Prints everything, and the largest differences.
    pub(super) fn survey(&self) {
        println!("{:?}", self.settings);
        let mut worst = 0.0_f32;
        for (hz, [real, ours]) in FREQUENCIES.iter().zip(self.responses()) {
            println!("  {hz:6} Hz {real:7.2} dB {:+.2}", ours - real);
            worst = worst.max((ours - real).abs());
        }
        println!("  worst {worst:.2} dB");
        worst = 0.0;
        for hz in [110.0, 220.0, 440.0] {
            for volts in [0.03, 0.15, 0.6] {
                print!("  {hz} Hz {volts:4} V:");
                for [real, ours] in self.harmonics(hz, volts) {
                    print!(" {real:6.1} {:+.1},", ours - real);
                    if real.max(ours) > -50.0 {
                        worst = worst.max((ours - real).abs());
                    }
                }
                println!();
            }
        }
        println!("  worst above -50 dB: {worst:.2} dB");
    }
}
