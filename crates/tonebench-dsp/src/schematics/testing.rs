//! Measures single stages with the slow simulator.

use crate::circuit::Circuit;
use crate::live::Stage;
use crate::measure::{db, sine, tone_level};

/// Small-signal gain in dB of a stage at these values of the parameters.
pub(super) fn gain(stage: &Stage, values: &[f64], hz: f32) -> f32 {
    gain_around(stage, values, 0.0, hz)
}

/// The same for a stage whose input rests at some voltage, that of an op-amp's
/// output in front of it.
pub(super) fn gain_around(stage: &Stage, values: &[f64], rest: f64, hz: f32) -> f32 {
    const RATE: f32 = 384_000.0;
    const VOLTS: f32 = 1e-4;
    let mut parts = Vec::new();
    (stage.parts)(values, &mut parts);
    let mut circuit = Circuit::with_input(&parts, f64::from(RATE), rest);
    // Long enough for coupling capacitors to settle.
    let output: Vec<f64> = sine(hz, VOLTS, RATE, 76_800)
        .iter()
        .map(|x| circuit.tick(rest + f64::from(*x), stage.output))
        .collect();
    let settled = &output[38_400..];
    let middle = settled.iter().sum::<f64>() / 38_400.0;
    let output: Vec<f32> = settled.iter().map(|v| (v - middle) as f32).collect();
    db(tone_level(&output, hz, RATE) / VOLTS)
}
