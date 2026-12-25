//! Measures single stages with the slow simulator.

use crate::circuit::{Circuit, Node};
use crate::live::{Schematic, Stage};
use crate::measure::{db, sine, tone_level};
use crate::part::Part;

/// Small-signal gain in dB of a stage at these values of the parameters, with an
/// input that rests at zero.
pub(super) fn gain(stage: &Stage, values: &[f64], hz: f32) -> f32 {
    gain_around(0.0, stage, values, hz)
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
    gain_around(rest, &schematic.stages[index], values, hz)
}

/// The same for a stage whose input rests at a voltage.
pub(super) fn gain_around(resting: f64, stage: &Stage, values: &[f64], hz: f32) -> f32 {
    const RATE: f32 = 384_000.0;
    const VOLTS: f32 = 1e-4;
    let mut parts = Vec::new();
    (stage.parts)(values, &mut parts);
    // Long enough for coupling capacitors to settle.
    let input = sine(hz, VOLTS, RATE, 76_800);
    let mut circuit = Circuit::with_input(&parts, f64::from(RATE), resting);
    let start = circuit.voltage(stage.output);
    let output: Vec<f32> = (input.iter())
        .map(|&x| (circuit.tick(resting + f64::from(x), stage.output) - start) as f32)
        .collect();
    let rest = output[38_400..].iter().sum::<f32>() / 38_400.0;
    let output: Vec<f32> = output[38_400..].iter().map(|v| v - rest).collect();
    db(tone_level(&output, hz, RATE) / VOLTS)
}

/// The simulator at rest, on a battery of `supply` volts, to read voltages from.
pub(super) fn resting(stage: &Stage, values: &[f64], supply: f64) -> Circuit {
    let mut parts = Vec::new();
    (stage.parts)(values, &mut parts);
    for part in &mut parts {
        if let Part::Supply(_, volts) = part {
            *volts = supply;
        }
    }
    Circuit::new(&parts, 384_000.0)
}

/// Voltage of a node with nothing at the input.
pub(super) fn rest(stage: &Stage, values: &[f64], node: Node) -> f64 {
    let mut parts = Vec::new();
    (stage.parts)(values, &mut parts);
    Circuit::new(&parts, 384_000.0).voltage(node)
}
