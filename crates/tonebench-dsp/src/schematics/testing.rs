//! Measures single stages with the slow simulator.

use crate::circuit::{Circuit, Node};
use crate::live::{Schematic, Stage};
use crate::measure::{alias_level, db, effect, run, sine, tone_level};
use crate::part::Part;

/// Level in dB of the strongest component that belongs to no harmonic of the note,
/// against the whole output: some pedals leave little of the note itself.
pub(super) fn alias_against_all(output: &[f32], hz: f32, rate: f32) -> f32 {
    let last = &output[output.len() / 2..];
    let mean = last.iter().sum::<f32>() / last.len() as f32;
    let power = last.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / last.len() as f32;
    let note = db(tone_level(output, hz, rate)) - db((2.0 * power).sqrt());
    alias_level(output, hz, rate) + note
}

/// The worst of it for loud notes from the middle of the neck to an octave above its
/// end, at common rates.
pub(super) fn worst_alias(id: &str, settings: &[(&str, f32)]) -> f32 {
    let mut worst = f32::MIN;
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        for hz in [440.0, 784.0, 1046.5, 1318.5, 1864.7, 2637.0] {
            let output = run(
                &mut *effect(id, rate, settings),
                &sine(hz, 0.7, rate, 40_000),
            );
            let level = alias_against_all(&output, hz, rate);
            println!("{id}: {level:.1} dB, {hz} Hz at {rate}");
            worst = worst.max(level);
        }
    }
    worst
}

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
