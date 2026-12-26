//! The sound of every schematic pedal, written down when it was last approved.
//!
//! Our solver and the simulator read the same list of parts, so they agree about a wrong
//! value too. This notices when a part changes, or anything else that changes the sound.
//!
//! When it fails after a change that was not meant to be heard, the change is wrong. Only
//! after listening to an intended one, or for a new pedal, write the levels down again:
//!
//! ```text
//! cargo test -p tonebench-dsp write_voicings -- --ignored
//! ```
//!
//! and look at the difference in `voicings.txt`: no other pedal may have changed.

use super::SCHEMATICS;
use crate::measure::{chord, effect, noise, run};
use crate::{Coefficients, Svf};

const RATE: f32 = 48_000.0;
/// Levels in dB in seven octaves from 80 Hz, of a chord and then of soft noise, for
/// the knobs at their defaults, near their left end and near their right end.
const VOICINGS: &str = include_str!("voicings.txt");

fn voicing(id: &str) -> Vec<f32> {
    let descriptor = crate::find_effect(id).unwrap();
    let mut input = chord(0.13, RATE);
    input.truncate(24_000);
    input.extend(noise(0.01, 16_000));
    let mut levels = Vec::new();
    for travel in [None, Some(0.15), Some(0.85)] {
        let knobs = descriptor.params.iter();
        let knobs: Vec<_> = knobs
            .map(|p| (p.id, travel.map_or(p.default, |t| p.from_travel(t))))
            .collect();
        let output = run(&mut *effect(id, RATE, &knobs), &input);
        for octave in 0..7 {
            let hz = 80.0 * f32::powi(2.0, octave);
            let high = Coefficients::high_pass(hz * 0.707, 0.707, RATE);
            let low = Coefficients::low_pass(hz * 1.414, 0.707, RATE);
            // The noise a little after the chord, which rings on in the capacitors.
            for part in [&output[..24_000], &output[28_000..]] {
                let (mut a, mut b) = (Svf::default(), Svf::default());
                let band = part.iter().map(|x| b.tick(&low, a.tick(&high, *x)));
                let power = band.map(|x| x * x).sum::<f32>() / part.len() as f32;
                levels.push(10.0 * power.max(1e-12).log10());
            }
        }
    }
    levels
}

fn voicings() -> Vec<(&'static str, Vec<f32>)> {
    std::thread::scope(|scope| {
        let threads: Vec<_> = SCHEMATICS
            .iter()
            .map(|(id, _)| scope.spawn(move || (*id, voicing(id))))
            .collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect()
    })
}

/// Catches a part with the wrong value, such as a capacitor of 10 nF that was 100 nF.
#[test]
fn no_voicing_changes_unnoticed() {
    let mut failures = Vec::new();
    for (id, levels) in voicings() {
        let mut lines = VOICINGS.lines();
        let Some(line) = lines.find_map(|line| line.strip_prefix(id)?.strip_prefix(' ')) else {
            failures.push(format!("{id}: not written down"));
            continue;
        };
        let approved: Vec<f32> = line.split(' ').map(|x| x.parse().unwrap()).collect();
        assert_eq!(levels.len(), approved.len(), "{id}");
        let changes = levels.iter().zip(&approved).map(|(a, b)| (a - b).abs());
        let worst = changes.fold(0.0, f32::max);
        println!("{id}: {worst:.2} dB");
        if worst > 0.5 {
            failures.push(format!("{id}: {worst:.1} dB"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
#[ignore = "overwrites what is approved"]
fn write_voicings() {
    let lines = voicings().into_iter().map(|(id, levels)| {
        let levels: Vec<String> = levels.iter().map(|x| format!("{x:.1}")).collect();
        format!("{id} {}\n", levels.join(" "))
    });
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/schematics/voicings.txt");
    std::fs::write(path, lines.collect::<String>()).unwrap();
}
