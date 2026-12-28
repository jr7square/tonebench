//! Tests that go for the echoes, reverbs and levelling amplifiers alike.

use crate::measure::{alias_level, chord, db, effect, loudness, run, sine};
use crate::{Coefficients, Descriptor, Kind, Svf, find_effect};

const RATE: f32 = 48_000.0;
/// Those whose output is wide although both inputs are the same.
const WIDE: &[&str] = &["grotto", "odeon", "parabola"];

/// All of these kinds, so that a new one cannot be forgotten. Keystone is a pedal, which
/// its own module compares with its schematic.
fn all() -> impl Iterator<Item = &'static Descriptor> {
    let kinds = [Kind::Delay, Kind::Reverb, Kind::Compressor];
    super::EFFECTS
        .iter()
        .filter(move |effect| kinds.contains(&effect.kind) && effect.id != "keystone")
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |max, x| max.max(x.abs()))
}

/// Number of each repeat of a short tone burst, and by how many milliseconds its
/// middle comes later than it should.
pub(super) fn echo_times(
    id: &str,
    rate: f32,
    settings: &[(&str, f32)],
    ms: f32,
    repeats: usize,
) -> Vec<(usize, f32)> {
    let spacing = ms * rate / 1000.0;
    // Half a period of a sine, so that even the shortest delays stay apart.
    let len = (0.004 * rate) as usize;
    let mut input: Vec<f32> = (0..len)
        .map(|n| 0.2 * (std::f32::consts::PI * n as f32 / len as f32).sin())
        .collect();
    input.resize((spacing * (repeats as f32 + 1.5)) as usize, 0.0);
    let output = run(&mut *effect(id, rate, settings), &input);
    (1..=repeats)
        .map(|n| {
            let start = (spacing * (n as f32 - 0.3)) as usize;
            let window = &output[start..(start + (spacing * 0.8) as usize).min(output.len())];
            let loudest = (0..window.len()).max_by(|a, b| window[*a].total_cmp(&window[*b]));
            let at = (start + loudest.unwrap()) as f32 - 0.5 * len as f32;
            (n, (at - spacing * n as f32) * 1000.0 / rate)
        })
        .collect()
}

/// Level of the first repeat of a tone against that of another tone, in dB.
pub(super) fn echo_response(
    id: &str,
    settings: &[(&str, f32)],
    ms: f32,
    hz: f32,
    against: f32,
) -> f32 {
    let level = |hz: f32| {
        // A tone that ends just before its repeat begins.
        let spacing = (ms * RATE / 1000.0) as usize;
        let mut input = sine(hz, 0.05, RATE, spacing);
        input.resize(2 * spacing, 0.0);
        let output = run(&mut *effect(id, RATE, settings), &input);
        let repeat = &output[spacing + spacing / 8..2 * spacing];
        // Not that of the tone alone, which spreads when its pitch wanders.
        (repeat.iter().map(|x| x * x).sum::<f32>() / repeat.len() as f32).sqrt()
    };
    db(level(hz) / level(against))
}

#[test]
fn silence_stays_silent_and_tails_end() {
    for id in all().map(|effect| effect.id) {
        let mut fx = effect(id, RATE, &[]);
        assert_eq!(peak(&run(&mut *fx, &[0.0; 9600])), 0.0, "{id}");
        run(&mut *fx, &chord(0.3, RATE));
        let tail = run(&mut *fx, &vec![0.0; 48_000 * 30]);
        let end = db(peak(&tail[48_000 * 29..]));
        assert!(end < -140.0, "{id}: {end} dB");
    }
}

/// The repeats of a delay may only run away when the knob for it is turned far up.
#[test]
fn repeats_die_away_in_every_mode() {
    for mode in 1..=7_u8 {
        let mut fx = effect(
            "parabola",
            RATE,
            &[("mode", f32::from(mode)), ("intensity", 7.0)],
        );
        run(&mut *fx, &chord(0.3, RATE));
        let tail = run(&mut *fx, &vec![0.0; 48_000 * 12]);
        let [early, late] = [1, 10].map(|second| db(peak(&tail[48_000 * second..][..48_000])));
        println!("mode {mode}: {early:.0} to {late:.0} dB");
        assert!(late < early - 6.0, "mode {mode}: {early} to {late} dB");
    }
}

#[test]
fn all_are_as_loud_as_the_input_by_default() {
    for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        let input = chord(0.3, rate);
        for id in all().map(|effect| effect.id) {
            let output = run(&mut *effect(id, rate, &[]), &input);
            let change = loudness(&output, rate) - loudness(&input, rate);
            println!("{id} at {rate}: {change:.2} dB");
            // A reverb leaves the note as it is, and what it adds has to be heard.
            let reverb = find_effect(id).unwrap().kind == crate::Kind::Reverb;
            let limit = if reverb { 1.6 } else { 1.0 };
            assert!(change.abs() < limit, "{id} at {rate}: {change} dB");
        }
    }
}

/// Every control but the delay time, which bends the pitch and with it adds
/// treble, is swept in the coarse steps of a mouse. Both are listened to where a low
/// note has nothing.
#[test]
fn moving_controls_is_smooth() {
    const STEP: usize = 800;
    let mut note = sine(220.0, 0.02, RATE, 40 * STEP);
    for (n, x) in note.iter_mut().enumerate() {
        // Without an onset, whose echoes would click.
        *x *= (n as f32 / (8 * STEP) as f32).min(1.0).powi(2);
    }
    for id in all().map(|effect| effect.id) {
        let descriptor = find_effect(id).unwrap();
        // Amplifiers with 80 dB of gain clip anything louder.
        let scale = if descriptor.kind == Kind::Compressor {
            0.1
        } else {
            1.0
        };
        let input: Vec<f32> = note.iter().map(|x| scale * x).collect();
        for (index, param) in descriptor.params.iter().enumerate() {
            let mut fx = effect(id, RATE, &[(param.id, param.min)]);
            let mut output = Vec::new();
            for (i, block) in input.chunks(STEP).enumerate() {
                fx.set_param(index, param.from_travel(i as f32 / 30.0));
                output.extend(run(&mut *fx, block));
            }
            let hz = if ["time", "pre_delay"].contains(&param.id) {
                9000.0
            } else {
                4000.0
            };
            let cut = Coefficients::high_pass(hz, 0.7, RATE);
            let mut filters = [Svf::default(); 4];
            let treble: Vec<f32> = output
                .iter()
                .map(|x| filters.iter_mut().fold(*x, |x, f| f.tick(&cut, x)))
                .collect();
            let level = db(peak(&treble[STEP..]) / peak(&output));
            println!("{id} {}: {level:.1} dB", param.id);
            assert!(level < -60.0, "{id} {}: {level} dB", param.id);
        }
    }
}

#[test]
fn left_and_right_stay_apart_and_alike() {
    let input = chord(0.3, RATE);
    for id in all().map(|effect| effect.id) {
        let mut fx = effect(id, RATE, &[]);
        let (mut left, mut right) = (input.clone(), input.clone());
        fx.process(&mut left, &mut right);
        assert_eq!(left == right, !WIDE.contains(&id), "{id}");
        // A mono sum has no holes: every octave of it is about as loud as a side.
        let octave = |x: &[f32], hz: f32| {
            let (high, low) = (
                Coefficients::high_pass(hz * 0.707, 0.707, RATE),
                Coefficients::low_pass(hz * 1.414, 0.707, RATE),
            );
            let (mut a, mut b) = (Svf::default(), Svf::default());
            let y = x.iter().map(|x| b.tick(&low, a.tick(&high, *x)).powi(2));
            10.0 * (y.sum::<f32>() / x.len() as f32).log10()
        };
        let sum: Vec<f32> = left
            .iter()
            .zip(&right)
            .map(|(l, r)| 0.5 * (l + r))
            .collect();
        for hz in [100.0, 200.0, 400.0, 800.0, 1600.0] {
            let loss = octave(&left, hz) - octave(&sum, hz);
            assert!(loss < 4.0, "{id}: {loss} dB at {hz} Hz");
        }
    }
}

/// Full-scale high notes into every stage that bends them. Without the tape's
/// flutter and the delays' modulation, which would look like aliases.
#[test]
fn aliases_stay_low() {
    let cases: &[(&str, &[(&str, f32)])] = &[
        ("ridgeline", &[("echo", 10.0), ("intensity", 5.0)]),
        ("stillwater", &[("level", 10.0), ("depth", 0.0)]),
        ("capstan", &[("volume", 0.0)]),
        ("grotto", &[("dwell", 10.0), ("mixer", 10.0)]),
        ("parabola", &[("echo", 0.0), ("reverb", 10.0)]),
        ("candela", &[("gain", 10.0), ("reduction", 0.0)]),
        ("governor", &[]),
        ("odeon", &[]),
    ];
    for effect in all() {
        assert!(
            cases.iter().any(|(id, _)| *id == effect.id),
            "{}",
            effect.id
        );
    }
    for &(id, settings) in cases {
        for hz in [1245.0, 4186.0] {
            let input = sine(hz, 1.0, RATE, 48_000 * 4);
            let output = run(&mut *effect(id, RATE, settings), &input);
            let level = alias_level(&output[48_000 * 3..], hz, RATE);
            println!("{id}, {hz} Hz: {level:.1} dB");
            assert!(level < -60.0, "{id}, {hz} Hz: {level} dB");
        }
    }
}

/// Prints the share of one core at 48 and at 192 kHz, for release builds.
#[test]
#[ignore = "a measurement"]
fn cost() {
    for id in all().map(|effect| effect.id) {
        let share = |rate: f32| {
            let input = chord(0.3, rate);
            let mut fx = effect(id, rate, &[]);
            let start = std::time::Instant::now();
            run(&mut *fx, &input);
            100.0 * start.elapsed().as_secs_f32() * rate / input.len() as f32
        };
        println!(
            "{id}: {:.2} % of a core, {:.2} % at 192 kHz",
            share(RATE),
            share(192e3)
        );
    }
}

/// Lowest and highest pitch of a steady tone, in cents.
pub(super) fn pitch_range(id: &str, settings: &[(&str, f32)]) -> [f32; 2] {
    let input = sine(500.0, 0.1, RATE, 48_000 * 4);
    let output = run(&mut *effect(id, RATE, settings), &input);
    let crossings: Vec<f32> = (48_000..output.len())
        .filter(|n| output[n - 1] < 0.0 && output[*n] >= 0.0)
        .map(|n| n as f32 - output[n] / (output[n] - output[n - 1]))
        .collect();
    // Over ten cycles, so that the clock's own jumps do not matter.
    let cents = crossings
        .windows(11)
        .map(|w| 1200.0 * (10.0 * RATE / 500.0 / (w[10] - w[0])).log2());
    cents.fold([f32::MAX, f32::MIN], |[low, high], c| {
        [low.min(c), high.max(c)]
    })
}
