//! The audio-thread rules of CONTRIBUTING.md, for every built-in effect.

#![allow(clippy::unwrap_used)]

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use tonebench_dsp::{Descriptor, Effect, effects};

/// Aborts the test if the closure given to `assert_no_alloc` allocates or frees.
#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

const LEN: usize = 8_000;

fn noise(mut seed: u32) -> Vec<f32> {
    let next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        0.5 * ((seed >> 16) as f32 / 32_768.0 - 1.0)
    };
    std::iter::repeat_with(next).take(LEN).collect()
}

/// Identical sides, then different ones, then identical ones, then silence.
fn input() -> [Vec<f32>; 2] {
    let mut both = [noise(3), noise(3)];
    both[1][1_000..3_000].copy_from_slice(&noise(4)[1_000..3_000]);
    for side in &mut both {
        side[6_000..].fill(0.0);
    }
    both
}

/// Plays with every knob at one end, in the middle and at the other end, and turns
/// them on the way before they have arrived.
fn play(effect: &Descriptor, fx: &mut dyn Effect, block: usize) -> [Vec<f32>; 2] {
    let [mut left, mut right] = input();
    let turn = |fx: &mut dyn Effect, travel: f32| {
        for (index, param) in effect.params.iter().enumerate() {
            fx.set_param(index, param.from_travel(travel));
        }
    };
    assert_no_alloc(|| {
        turn(fx, 0.0);
        fx.reset();
        let mut from = 0;
        for (to, travel) in [(2_000, 0.5), (4_000, 0.2), (4_300, 1.0), (LEN, 1.0)] {
            let (left, right) = (&mut left[from..to], &mut right[from..to]);
            for (left, right) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
                fx.process(left, right);
            }
            fx.process(&mut [], &mut []);
            turn(fx, travel);
            // One that there is not.
            fx.set_param(usize::MAX, 0.5);
            from = to;
        }
    });
    [left, right]
}

fn check(effect: &Descriptor, rate: f32) -> Result<(), String> {
    let fail = |what: &str| Err(format!("{} at {rate} Hz: {what}", effect.id));
    let mut fx = (effect.create)(rate);
    let whole = play(effect, &mut *fx, LEN);
    let mut samples = whole.iter().flatten();
    if !samples.all(|x| x.is_finite() && x.abs() < 1e4) {
        return fail("not finite, or huge");
    }
    // Again, interrupted in the middle of a sound.
    fx.process(&mut noise(5), &mut noise(6));
    if play(effect, &mut *fx, LEN) != whole {
        return fail("a reset leaves something behind");
    }
    let other = play(effect, &mut *(effect.create)(rate), 7);
    // Schematics only notice between buffers that both sides are alike again.
    let mut right = whole[1].iter().zip(&other[1]);
    if whole[0] != other[0] || right.any(|(a, b)| (a - b).abs() > 1e-5) {
        return fail("the size of the buffers makes a difference");
    }
    Ok(())
}

/// Catches an allocation, a state that `reset` forgets, and anything that is
/// updated once per buffer instead of every so many samples.
#[test]
fn every_effect_obeys_the_rules_of_the_audio_thread() {
    let all: Vec<_> = effects()
        .flat_map(|effect| [44_100.0, 48_000.0, 96_000.0, 192_000.0].map(|rate| (effect, rate)))
        .collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let failures: Vec<String> = std::thread::scope(|scope| {
        let work = || {
            let next = || all.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
            let results = std::iter::from_fn(next).map(|&(effect, rate)| check(effect, rate));
            results.filter_map(Result::err).collect::<Vec<_>>()
        };
        let threads = std::thread::available_parallelism().map_or(4, usize::from);
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        let failures = threads
            .into_iter()
            .flat_map(|thread| thread.join().unwrap());
        failures.collect()
    });
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
