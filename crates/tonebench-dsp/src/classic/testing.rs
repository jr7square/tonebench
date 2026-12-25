//! Compares a model with a simulation of its whole schematic.

use crate::circuit::{Circuit, Node, Part};
use crate::measure::{chord, db, effect, run, sine, tone_level};

const RATE: f32 = 48_000.0;
/// The simulation's rate, as a multiple.
const FINE: usize = 8;

/// The same signal through both, in volts.
pub(super) struct Comparison<'a> {
    pub(super) id: &'a str,
    pub(super) settings: &'a [(&'a str, f32)],
    pub(super) parts: &'a [Part],
    pub(super) output: Node,
    /// Volts at the model's output for a sample of 1, and at its input.
    pub(super) volts: [f32; 2],
}

impl Comparison<'_> {
    /// Model and simulation, at 48 kHz and at 8 times that.
    fn outputs(&self, signal: impl Fn(f32, usize) -> Vec<f32>, seconds: f32) -> [Vec<f32>; 2] {
        let len = (seconds * RATE) as usize;
        let input: Vec<f32> = signal(RATE, len)
            .iter()
            .map(|v| v / self.volts[1])
            .collect();
        let mut model = run(&mut *effect(self.id, RATE, self.settings), &input);
        model.iter_mut().for_each(|x| *x *= self.volts[0]);
        let mut circuit = Circuit::new(self.parts, f64::from(RATE) * FINE as f64);
        let fine = circuit.run(&signal(RATE * FINE as f32, len * FINE), self.output);
        [model, fine]
    }

    /// Greatest difference in dB between the responses to a few tones at once,
    /// each of `volts`, small enough for the circuit to stay linear.
    pub(super) fn response_error(&self, volts: f32) -> f32 {
        // No sum or difference of two is another one's frequency.
        let tones = [80.0, 170.0, 390.0, 870.0, 1510.0, 2730.0, 4010.0, 6000.0];
        let signal = |rate: f32, len: usize| {
            let parts: Vec<_> = tones.iter().map(|&hz| sine(hz, volts, rate, len)).collect();
            (0..len).map(|i| parts.iter().map(|p| p[i]).sum()).collect()
        };
        let [model, fine] = self.outputs(signal, 0.2);
        let mut worst = 0.0_f32;
        for hz in tones {
            let expected = tone_level(&fine, hz, RATE * FINE as f32);
            let error = db(tone_level(&model, hz, RATE) / expected);
            println!(
                "{} {:?}: {hz} Hz {:.1} dB, off by {error:.2}",
                self.id,
                self.settings,
                db(expected / volts)
            );
            worst = worst.max(error.abs());
        }
        worst
    }

    /// Greatest difference in dB between the levels of the fundamental and of
    /// harmonics 2 to 7 of a sine, leaving out harmonics below -50 dB.
    pub(super) fn harmonics_error(&self, hz: f32, volts: f32) -> f32 {
        let [model, fine] = self.outputs(|rate, len| sine(hz, volts, rate, len), 24.0 / hz);
        let level = |n: u8| {
            let hz = f32::from(n) * hz;
            [
                db(tone_level(&model, hz, RATE)),
                db(tone_level(&fine, hz, RATE * FINE as f32)),
            ]
        };
        let [mine, expected] = level(1);
        let mut worst = (mine - expected).abs();
        let mut line = format!("{expected:.1} ({:+.2})", mine - expected);
        for n in 2..=7 {
            let own = level(n);
            let relative = own[1] - expected;
            if relative > -50.0 {
                let error = own[0] - mine - relative;
                worst = worst.max(error.abs());
                line += &format!("  {n}: {relative:.1} ({error:+.2})");
            }
        }
        println!("{} {:?} {hz} Hz {volts} V: {line}", self.id, self.settings);
        worst
    }
}

/// Prints the share of one core that a strummed chord takes, next to that of a
/// simpler effect as a yardstick for the machine.
pub(super) fn print_cost(id: &str, settings: &[(&str, f32)]) {
    let input = chord(0.3, RATE);
    for (id, settings) in [("overdrive", &[][..]), (id, settings)] {
        let mut fx = effect(id, RATE, settings);
        let mut best = f32::MAX;
        for _ in 0..30 {
            let start = std::time::Instant::now();
            run(&mut *fx, &input);
            best = best.min(start.elapsed().as_secs_f32() * RATE / input.len() as f32);
        }
        println!("{id}: {:.2} % of a core", best * 100.0);
    }
}
