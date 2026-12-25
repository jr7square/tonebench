//! Measures single stages with the slow simulator.

use crate::circuit::Circuit;
use crate::live::Stage;
use crate::measure::{db, sine, tone_level};
use crate::part::Part;

/// Small-signal gain in dB of a stage at these values of the parameters.
pub(super) fn gain(stage: &Stage, values: &[f64], hz: f32) -> f32 {
    const RATE: f32 = 384_000.0;
    const VOLTS: f32 = 1e-4;
    let mut parts = Vec::new();
    (stage.parts)(values, &mut parts);
    // Long enough for coupling capacitors to settle.
    let input = sine(hz, VOLTS, RATE, 76_800);
    let output = Circuit::new(&parts, f64::from(RATE)).run(&input, stage.output);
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
