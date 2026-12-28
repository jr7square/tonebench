//! Measures what a model costs.

use crate::measure::{chord, effect, run};

const RATE: f32 = 48_000.0;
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
