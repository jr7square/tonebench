//! What must hold for every built-in effect. The rules of the audio thread are tested
//! in `tests/audio_thread.rs`.

use crate::measure::{chord, db, noise, run, sine};
use crate::{Coefficients, Descriptor, Kind, Svf, effects, schematics};

/// A strum with some rest behind it, and another one a little later on the right.
fn strum(rate: f32) -> [Vec<f32>; 2] {
    let len = (1.2 * rate) as usize;
    let mut left = chord(0.2, rate);
    left.truncate(len / 2);
    left.resize(len, 0.0);
    for (x, n) in left.iter_mut().zip(noise(0.02, (0.1 * rate) as usize)) {
        *x += n;
    }
    // The hum that a gate is for.
    for (x, hum) in left.iter_mut().zip(sine(100.0, 0.003, rate, len)) {
        *x += hum;
    }
    let mut right = vec![0.0; (0.11 * rate) as usize];
    right.extend(left.iter().map(|x| 0.7 * x));
    right.truncate(len);
    [left, right]
}

fn render(
    effect: &Descriptor,
    rate: f32,
    settings: &[(&str, f32)],
    input: &[Vec<f32>; 2],
) -> [Vec<f32>; 2] {
    let mut fx = crate::measure::effect(effect.id, rate, settings);
    let [mut left, mut right] = input.clone();
    fx.process(&mut left, &mut right);
    [left, right]
}

fn power(x: &[f32]) -> f32 {
    x.iter().map(|x| x * x).sum()
}

fn is_schematic(effect: &Descriptor) -> bool {
    schematics::EFFECTS
        .iter()
        .any(|other| other.id == effect.id)
}

/// Runs a check for many effects at once, which returns what is wrong.
fn for_all(check: impl Fn(&'static Descriptor) -> Vec<String> + Sync) {
    let all: Vec<_> = effects().collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let failures: Vec<String> = std::thread::scope(|scope| {
        let work = || {
            let next = || all.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
            let failures = std::iter::from_fn(next).flat_map(|&effect| check(effect));
            failures.collect::<Vec<_>>()
        };
        let threads: Vec<_> = (0..4).map(|_| scope.spawn(work)).collect();
        let failures = threads
            .into_iter()
            .flat_map(|thread| thread.join().unwrap());
        failures.collect()
    });
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Settings without which some knobs have nothing to work on.
const AWAKE: &[(&str, &[(&str, f32)])] = &[
    (
        "eq",
        &[("low_gain", 9.0), ("mid_gain", 9.0), ("high_gain", 9.0)],
    ),
    ("gate", &[("threshold", -30.0), ("range", 60.0)]),
    ("cremona", &[("vibrato", 1.0)]),
];
/// The rotor's speed is not switched here, and Vibrato turns the chorus's own rate off.
const ASLEEP: &[(&str, &str)] = &[("rotary", "ramp"), ("cremona", "intensity")];

/// Turning a knob from one end to the other must be heard. Catches knobs that are
/// connected to nothing. For schematic pedals, `schematics` has a quicker test.
#[test]
fn every_knob_does_something() {
    let input = strum(48_000.0);
    for_all(|effect| {
        if is_schematic(effect) {
            return Vec::new();
        }
        let awake = AWAKE.iter().find(|(id, _)| *id == effect.id);
        let awake = awake.map_or(&[][..], |(_, settings)| *settings);
        let params = effect.params.iter();
        let params = params.filter(|param| !ASLEEP.contains(&(effect.id, param.id)));
        let dead = params.filter_map(|param| {
            let [low, high] = [param.min, param.max].map(|value| {
                let settings = [awake, &[(param.id, value)]].concat();
                render(effect, 48_000.0, &settings, &input).concat()
            });
            let change: f32 = low.iter().zip(&high).map(|(a, b)| (a - b).powi(2)).sum();
            let level = 0.5 * db(change / (power(&low) + power(&high)));
            (level < -55.0).then(|| format!("{} {}: {level:.1} dB", effect.id, param.id))
        });
        dead.collect()
    });
}

/// What enters on one side leaves mostly on that side, or in the middle. Catches
/// swapped sides, also those of the dry signal alone.
#[test]
fn no_effect_swaps_the_sides() {
    const RATE: f32 = 48_000.0;
    // Low, so that a small delay does not turn its phase.
    let low = Coefficients::low_pass(150.0, 0.7, RATE);
    let mut state = Svf::default();
    let note = noise(0.3, 24_000);
    let note: Vec<f32> = note.iter().map(|x| state.tick(&low, *x)).collect();
    for_all(|effect| {
        let check = |side: usize| {
            let mut input = [vec![0.0; note.len()], vec![0.0; note.len()]];
            input[side].copy_from_slice(&note);
            let output = render(effect, RATE, &[], &input);
            let share = |x: &[f32]| {
                let common: f32 = x.iter().zip(&note).map(|(a, b)| a * b).sum();
                common.abs() / power(&note)
            };
            let [own, other] = [share(&output[side]), share(&output[1 - side])];
            (own < 0.99 * other || own < 1e-3)
                .then(|| format!("{} side {side}: {own:.3}, not {other:.3}", effect.id))
        };
        [0, 1].into_iter().filter_map(check).collect()
    });
}

/// The wet signal hears both inputs, whatever it does with them. Catches effects that
/// listen to the left one only.
#[test]
fn both_inputs_reach_every_wet_signal() {
    for_all(|effect| {
        let mut params = effect.params.iter();
        let Some(mix) = params.find(|p| ["mix", "echo", "blend"].contains(&p.id)) else {
            return Vec::new();
        };
        let [left, right] = [0, 1].map(|side| {
            let mut input = [vec![0.0; 48_000], vec![0.0; 48_000]];
            input[side][..24_000].copy_from_slice(&noise(0.2, 24_000));
            let output = render(effect, 48_000.0, &[(mix.id, mix.max)], &input);
            0.5 * db(power(&output.concat()))
        });
        let is_even = (left - right).abs() < 3.0;
        let failure = (!is_even).then(|| format!("{}: {left:.1}, {right:.1} dB", effect.id));
        failure.into_iter().collect()
    });
}

/// The host's rate must not change times, levels or tone. Catches times in samples and
/// filters that are only right at 48 kHz.
#[test]
fn every_effect_sounds_the_same_at_every_rate() {
    // Levels of a few bands, for every tenth of a second.
    let sound = |effect: &Descriptor, rate: f32| -> Vec<f32> {
        let output = render(effect, rate, &[], &strum(rate));
        let mut levels = Vec::new();
        for side in &output {
            for hz in [150.0, 600.0, 2400.0] {
                let high = Coefficients::high_pass(hz / 1.6, 0.7, rate);
                let low = Coefficients::low_pass(hz * 1.6, 0.7, rate);
                let (mut a, mut b) = (Svf::default(), Svf::default());
                let band = side.iter().map(|x| b.tick(&low, a.tick(&high, *x)));
                let band: Vec<f32> = band.collect();
                let parts = band.chunks((0.1 * rate) as usize).take(12);
                levels.extend(parts.map(|part| 0.5 * db(power(part) / part.len() as f32)));
            }
        }
        levels
    };
    for_all(|effect| {
        let expected = sound(effect, 48_000.0);
        let loudest = expected.iter().copied().fold(f32::MIN, f32::max);
        let check = |rate: f32| {
            let found = sound(effect, rate);
            let pairs = expected.iter().zip(&found);
            let audible = pairs.filter(|(a, b)| a.max(**b) > loudest - 45.0);
            let errors: Vec<f32> = audible.map(|(a, b)| (a - b).abs()).collect();
            let mean = errors.iter().sum::<f32>() / errors.len() as f32;
            (mean > 1.0).then(|| format!("{} at {rate}: {mean:.2} dB", effect.id))
        };
        [44_100.0, 96_000.0].into_iter().filter_map(check).collect()
    });
}

/// Knobs that move while an effect plays end up where they would be after a reset.
/// Catches a setting that is only calculated in `reset`. Effects that move by themselves
/// or remember for long are somewhere else by then.
#[test]
fn moved_knobs_arrive() {
    let quiet = noise(0.1, 4_800);
    for_all(|effect| {
        // Schematic pedals have a test of their own.
        if is_schematic(effect) || (Kind::Chorus..=Kind::Reverb).contains(&effect.kind) {
            return Vec::new();
        }
        let target = |fx: &mut dyn crate::Effect| {
            for (index, param) in effect.params.iter().enumerate() {
                fx.set_param(index, param.from_travel(0.4));
            }
        };
        let [mut moved, mut fresh] = [(); 2].map(|()| (effect.create)(48_000.0));
        run(&mut *moved, &quiet);
        target(&mut *moved);
        target(&mut *fresh);
        fresh.reset();
        let [moved, fresh] = [moved, fresh].map(|mut fx| {
            run(&mut *fx, &[0.0; 240_000]);
            run(&mut *fx, &quiet)
        });
        let error: f32 = moved.iter().zip(&fresh).map(|(a, b)| (a - b).powi(2)).sum();
        let level = 0.5 * db(error / power(&fresh));
        let failure = (level > -40.0).then(|| format!("{}: {level:.1} dB", effect.id));
        failure.into_iter().collect()
    });
}
