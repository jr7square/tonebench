//! Promises that every effect keeps in the engine.

#![allow(clippy::unwrap_used)]

// Installs the allocator that aborts on `assert_no_alloc`.
mod common;

use assert_no_alloc::assert_no_alloc;

/// CONTRIBUTING.md promises this for every effect, also while a knob moves.
#[test]
fn no_effect_allocates_while_playing() {
    for effect in tonebench_dsp::effects() {
        let (mut controller, mut processor) = tonebench_engine::engine(common::RATE, 64);
        let id = controller.insert(effect.id, 0).unwrap();
        let mut play = |samples: usize| {
            let wave = |n: usize| 0.5 * (n as f32 * 0.03).sin();
            let mut left: Vec<f32> = (0..samples).map(wave).collect();
            let mut right = left.clone();
            assert_no_alloc(|| processor.process(&mut left, &mut right));
        };
        play(1000);
        for param in effect.params {
            for travel in [0.0, 1.0, 0.3] {
                let value = param.from_travel(travel);
                controller.set_param(id, param.id, value).unwrap();
                play(200);
            }
        }
        // Waking up again calls `reset` on the audio thread.
        controller.set_bypassed(id, true).unwrap();
        play(1000);
        controller.set_bypassed(id, false).unwrap();
        play(1000);
    }
}
