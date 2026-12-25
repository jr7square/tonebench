//! Measures single stages with the slow simulator.

use crate::circuit::Circuit;
use crate::live::{Schematic, Stage};
use crate::measure::{db, sine, tone_level};

/// Small-signal gain in dB of a stage at these values of the parameters, with an
/// input that rests at zero.
pub(super) fn gain(stage: &Stage, values: &[f64], hz: f32) -> f32 {
    gain_around(stage, 0.0, values, hz)
}

/// The same for one stage of a pedal, with an input that rests where the stages
/// before it do.
pub(super) fn gain_within(schematic: &Schematic, index: usize, values: &[f64], hz: f32) -> f32 {
    let before = schematic.stages[..index].iter();
    let rest = before.fold(0.0, |rest, stage| {
        let mut parts = Vec::new();
        (stage.parts)(values, &mut parts);
        Circuit::with_input(&parts, 1.0, rest).voltage(stage.output)
    });
    gain_around(&schematic.stages[index], rest, values, hz)
}

fn gain_around(stage: &Stage, rest: f64, values: &[f64], hz: f32) -> f32 {
    const RATE: f32 = 384_000.0;
    const VOLTS: f32 = 1e-4;
    let mut parts = Vec::new();
    (stage.parts)(values, &mut parts);
    // Long enough for coupling capacitors to settle.
    let input = sine(hz, VOLTS, RATE, 76_800);
    let mut circuit = Circuit::with_input(&parts, f64::from(RATE), rest);
    let quiet = circuit.voltage(stage.output);
    let output: Vec<f32> = (input.iter())
        .map(|x| (circuit.tick(rest + f64::from(*x), stage.output) - quiet) as f32)
        .collect();
    let output = &output[38_400..];
    let middle = output.iter().sum::<f32>() / 38_400.0;
    let output: Vec<f32> = output.iter().map(|v| v - middle).collect();
    db(tone_level(&output, hz, RATE) / VOLTS)
}
