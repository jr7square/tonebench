//! The loaded effects as the engine uses them.

#![allow(clippy::unwrap_used)]

use std::{
    f32::consts::TAU,
    path::{Path, PathBuf},
};

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use hound::{SampleFormat, WavSpec, WavWriter};
use tonebench_captures::{EFFECTS, Error, load_cab, load_nam};
use tonebench_dsp::Effect;

// Aborts the test if the closure given to `assert_no_alloc` allocates or frees.
#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

const MODELS: [&str; 4] = ["lstm", "wavenet", "slimmable_container", "convnet"];
const RATES: [f32; 4] = [44_100.0, 48_000.0, 96_000.0, 192_000.0];

fn model(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/{name}.nam"))
}

fn index(effect: &str, param: &str) -> usize {
    let descriptor = EFFECTS.iter().find(|e| e.id == effect).unwrap();
    descriptor
        .params
        .iter()
        .position(|p| p.id == param)
        .unwrap()
}

fn noise(len: usize, mut seed: u32) -> Vec<f32> {
    (0..len)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as f32 / 65_536.0 - 0.5
        })
        .collect()
}

/// Writes a WAV file that is deleted again when dropped.
struct TempWav(PathBuf);

impl TempWav {
    fn new(name: &str, rate: u32, format: SampleFormat, bits: u16, channels: &[&[f32]]) -> Self {
        let path = std::env::temp_dir().join(format!("tonebench-{}-{name}", std::process::id()));
        let spec = WavSpec {
            channels: channels.len() as u16,
            sample_rate: rate,
            bits_per_sample: bits,
            sample_format: format,
        };
        let mut writer = WavWriter::create(&path, spec).unwrap();
        for n in 0..channels[0].len() {
            for channel in channels {
                match format {
                    SampleFormat::Float => writer.write_sample(channel[n]).unwrap(),
                    SampleFormat::Int => {
                        let scale = 2.0_f64.powi(i32::from(bits) - 1);
                        let value = (f64::from(channel[n]) * scale) as i32;
                        writer.write_sample(value).unwrap();
                    }
                }
            }
        }
        writer.finalize().unwrap();
        Self(path)
    }

    fn float(name: &str, rate: u32, channels: &[&[f32]]) -> Self {
        Self::new(name, rate, SampleFormat::Float, 32, channels)
    }

    fn load(&self, rate: f32) -> Box<dyn Effect> {
        load_cab(&self.0, rate).unwrap()
    }
}

impl Drop for TempWav {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A decaying noise burst, much like a real cabinet response.
fn response(len: usize, seed: u32) -> Vec<f32> {
    let mut ir = noise(len, seed);
    for (n, x) in ir.iter_mut().enumerate() {
        *x *= (-8.0 * n as f32 / len as f32).exp();
    }
    ir
}

type Stereo = (Vec<f32>, Vec<f32>);

fn run(fx: &mut dyn Effect, input: &Stereo, block: usize) -> Stereo {
    let (mut left, mut right) = input.clone();
    for (l, r) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
        fx.process(l, r);
    }
    (left, right)
}

/// Level in dB of the second half of a sine, relative to the input.
fn gain_at(fx: &mut dyn Effect, hz: f32, rate: f32) -> f32 {
    let input: Vec<f32> = (0..rate as usize)
        .map(|n| 0.5 * (TAU * hz * n as f32 / rate).sin())
        .collect();
    let out = run(fx, &(input.clone(), input.clone()), 256).0;
    let power = |x: &[f32]| x[x.len() / 2..].iter().map(|x| x * x).sum::<f32>();
    10.0 * (power(&out) / power(&input)).log10()
}

/// Loads every kind of effect at a rate, moves its controls mid-stream and
/// checks that slicing changes nothing and that nothing allocates.
#[test]
fn processing_is_block_size_independent_and_does_not_allocate() {
    let (a, b) = (response(9000, 1), response(9000, 2));
    let mono = TempWav::float("independent-mono.wav", 48_000, &[&a]);
    let stereo = TempWav::float("independent-stereo.wav", 48_000, &[&a, &b]);

    // Identical sides, then different ones, then identical ones for long enough
    // that a mono cabinet goes back to computing one side.
    let left = noise(48_000, 3);
    let mut right = left.clone();
    right[5_000..9_000].copy_from_slice(&noise(4_000, 4));
    right[47_000..].copy_from_slice(&noise(1_000, 5));

    for rate in RATES {
        let load = |kind: usize| match kind {
            0 => mono.load(rate),
            1 => stereo.load(rate),
            n => load_nam(&model(MODELS[n - 2]), rate).unwrap(),
        };
        for kind in 0..2 + MODELS.len() {
            let descriptor = &EFFECTS[usize::from(kind < 2)];
            let render = |block: usize| {
                let mut fx = load(kind);
                let (mut left, mut right) = (left.clone(), right.clone());
                assert_no_alloc(|| {
                    // Changes land on sample 12 000 and then 100 samples later, in
                    // the middle of every fade.
                    let mut from = 0;
                    for (to, travel) in [(12_000, None), (12_100, Some(0.2)), (48_000, Some(0.9))] {
                        if let Some(travel) = travel {
                            for (i, p) in descriptor.params.iter().enumerate() {
                                fx.set_param(i, p.from_travel(travel));
                            }
                        }
                        let l = left[from..to].chunks_mut(block);
                        for (l, r) in l.zip(right[from..to].chunks_mut(block)) {
                            fx.process(l, r);
                        }
                        from = to;
                    }
                    fx.reset();
                });
                (left, right)
            };
            let whole = render(48_000);
            assert!(whole.0.iter().chain(&whole.1).all(|x| x.is_finite()));
            for block in [7, 64] {
                assert!(whole == render(block), "kind {kind}, {rate} Hz, {block}");
            }
        }
    }
}

#[test]
fn reset_gives_a_fresh_effect() {
    let cab = TempWav::float("reset.wav", 48_000, &[&response(5000, 1)]);
    let input = (noise(8000, 1), noise(8000, 2));
    let mut effects = vec![cab.load(48_000.0)];
    for name in MODELS {
        effects.push(load_nam(&model(name), 44_100.0).unwrap());
    }
    for fx in &mut effects {
        let first = run(&mut **fx, &input, 64);
        fx.reset();
        assert!(first == run(&mut **fx, &input, 64));
    }
}

#[test]
fn captures_are_silent_in_silence() {
    for name in MODELS {
        for rate in RATES {
            let mut fx = load_nam(&model(name), rate).unwrap();
            let silence = run(&mut *fx, &(vec![0.0; 4096], vec![0.0; 4096]), 64);
            assert!(silence.0.iter().all(|x| x.abs() < 1e-4), "{name} at {rate}");
            fx.reset();
            let (l, r) = run(&mut *fx, &(noise(4096, 1), noise(4096, 1)), 64);
            assert!(l == r && l.iter().any(|x| x.abs() > 1e-3));
        }
    }
}

#[test]
fn each_side_of_a_stereo_signal_gets_its_own_amp() {
    for name in MODELS {
        let play = |left: u32, right: u32| {
            let mut fx = load_nam(&model(name), 48_000.0).unwrap();
            run(&mut *fx, &(noise(9600, left), noise(9600, right)), 64)
        };
        let (left, right) = play(1, 2);
        assert!(left == play(1, 1).0 && right == play(2, 2).1, "{name}");
        assert!(left != right);
    }
}

/// The second amp pauses while the sides are the same. Waking it up must not
/// click, depend on the block size, or leave a trace of what it last heard.
#[test]
fn the_second_amp_pauses_and_returns_unnoticed() {
    const RATE: usize = 48_000;
    let tone = |hz: f32, n: usize| 0.2 * (TAU * hz * n as f32 / RATE as f32).sin();
    let left: Vec<f32> = (0..5 * RATE).map(|n| tone(110.0, n)).collect();
    // Differs during the first and from the fourth second on. The tone in
    // between stops at a zero crossing.
    let differs = |n: usize| !(RATE..4 * RATE).contains(&n);
    let right: Vec<f32> = (0..5 * RATE)
        .map(|n| tone(110.0, n) + if differs(n) { tone(170.0, n) } else { 0.0 })
        .collect();
    let input = (left, right);
    let step = |x: &[f32]| {
        x.windows(2)
            .fold(0.0_f32, |s, w| s.max((w[1] - w[0]).abs()))
    };
    for name in ["wavenet", "convnet", "lstm"] {
        let mut fx = load_nam(&model(name), RATE as f32).unwrap();
        let (l, r) = run(&mut *fx, &input, 64);
        let mut fx = load_nam(&model(name), RATE as f32).unwrap();
        assert!((l.clone(), r.clone()) == run(&mut *fx, &input, 7), "{name}");

        // Paused: exactly the first amp. It was still running before.
        assert!(l[4 * RATE - 1000..4 * RATE] == r[4 * RATE - 1000..4 * RATE]);
        // Awake again: what an amp that never paused would play.
        let mut fx = load_nam(&model(name), RATE as f32).unwrap();
        let never = run(&mut *fx, &(input.1.clone(), input.1.clone()), 64).0;
        let last = 5 * RATE - 1000..5 * RATE;
        let error = r[last.clone()].iter().zip(&never[last]);
        let error = error.fold(0.0_f32, |e, (a, b)| e.max((a - b).abs()));
        assert!(error < 1e-3, "{name}: {error}");
        assert!(step(&r) < 1.2 * step(&never), "{name}");
    }
}

/// A capture has to sound the same whatever the interface runs at.
#[test]
fn captures_keep_their_response_at_other_rates() {
    let level = |hz, rate| {
        let mut fx = load_nam(&model("wavenet"), rate).unwrap();
        gain_at(&mut *fx, hz, rate)
    };
    for hz in [100.0, 1_000.0, 6_000.0, 12_000.0] {
        let expected = level(hz, 48_000.0);
        for rate in [44_100.0, 96_000.0, 192_000.0] {
            let got = level(hz, rate);
            assert!(
                (got - expected).abs() < 0.1,
                "{hz} Hz at {rate}: {got} {expected}"
            );
        }
    }
}

#[test]
fn captures_report_their_delay() {
    let tone = |rate: f32| -> Vec<f32> {
        (0..rate as usize / 2)
            .map(|n| 0.2 * (TAU * 700.0 * n as f32 / rate).sin())
            .collect()
    };
    let play = |rate: f32| {
        let mut fx = load_nam(&model("wavenet"), rate).unwrap();
        let input = tone(rate);
        let out = run(fx.as_mut(), &(input.clone(), input), 64).0;
        (out, fx.latency())
    };
    let (native, latency) = play(48_000.0);
    assert_eq!(latency, 0);
    for times in [2, 4] {
        let (out, latency) = play(48_000.0 * times as f32);
        assert!(latency > 0);
        for n in 12_000..20_000 {
            let error = (out[n * times + latency] - native[n]).abs();
            assert!(error < 2e-3, "{times}x: {error}");
        }
    }
}

#[test]
fn normalize_follows_the_loudness_in_the_file() {
    // The file states -20.02 dB, and the target is -18 dB.
    let mut fx = load_nam(&model("wavenet"), 48_000.0).unwrap();
    let normalized = gain_at(&mut *fx, 440.0, 48_000.0);
    fx.set_param(index("nam", "normalize"), 0.0);
    fx.reset();
    let plain = gain_at(&mut *fx, 440.0, 48_000.0);
    assert!(
        (normalized - plain - 2.02).abs() < 0.02,
        "{normalized} {plain}"
    );
}

/// Settings in the middle play the capture as it is, wherever they come from.
#[test]
fn an_amp_has_gain_tone_and_volume() {
    let level = |settings: &[(&str, f32)], hz: f32| {
        let mut fx = load_nam(&model("wavenet"), 48_000.0).unwrap();
        for (param, value) in settings {
            fx.set_param(index("nam", param), *value);
        }
        fx.reset();
        gain_at(&mut *fx, hz, 48_000.0)
    };
    let flat = [("bass", 5.0), ("mid", 5.0), ("treble", 5.0)];
    for (param, hz) in [("bass", 50.0), ("mid", 600.0), ("treble", 9_000.0)] {
        let plain = level(&[], hz);
        assert!(level(&flat, hz) == plain);
        for (value, expected) in [(0.0, -12.0), (10.0, 12.0)] {
            let change = level(&[(param, value)], hz) - plain;
            // Overtones of the amp lie outside the range of the knob.
            assert!((change - expected).abs() < 2.0, "{param} {value}: {change}");
        }
    }
    let change = level(&[("output", -6.0)], 600.0) - level(&[], 600.0);
    assert!((change + 6.0).abs() < 0.01, "volume: {change}");
}

/// Turning up the gain is the same as playing louder into the amp.
#[test]
fn gain_drives_the_capture() {
    let loud = noise(9600, 1);
    let quiet: Vec<f32> = loud.iter().map(|x| x / 4.0).collect();
    let play = |gain: f32, input: &[f32]| {
        let mut fx = load_nam(&model("wavenet"), 48_000.0).unwrap();
        fx.set_param(index("nam", "input"), gain);
        fx.reset();
        run(&mut *fx, &(input.to_vec(), input.to_vec()), 64).0
    };
    let expected = play(0.0, &loud);
    let difference = |out: &[f32]| {
        let pairs = out.iter().zip(&expected);
        pairs.fold(0.0_f32, |worst, (a, b)| worst.max((a - b).abs()))
    };
    assert!(difference(&play(12.0412, &quiet)) < 1e-4);
    assert!(difference(&play(0.0, &quiet)) > 0.01);
}

#[test]
fn changing_size_mutes_instead_of_clicking() {
    let mut fx = load_nam(&model("slimmable_container"), 48_000.0).unwrap();
    let hum: Vec<f32> = (0..9600)
        .map(|n| 0.2 * (TAU * 100.0 * n as f32 / 48_000.0).sin())
        .collect();
    let (mut l, mut r) = (hum.clone(), hum);
    fx.process(&mut l[..4800], &mut r[..4800]);
    fx.set_param(index("nam", "size"), 0.0);
    fx.process(&mut l[4800..], &mut r[4800..]);
    let step = |x: &[f32]| {
        x.windows(2)
            .fold(0.0_f32, |s, w| s.max((w[1] - w[0]).abs()))
    };
    // The fade lasts 240 samples each way.
    assert!(l[5039] == 0.0);
    assert!(step(&l[4700..6000]) < 1.5 * step(&l[2400..4700]));
}

#[test]
fn cabinet_convolves_every_wav_format() {
    // Two taps, so that the expected output is easy to state.
    let mut ir = vec![0.0; 300];
    (ir[0], ir[200]) = (0.5, -0.25);
    let formats = [
        (SampleFormat::Int, 16),
        (SampleFormat::Int, 24),
        (SampleFormat::Int, 32),
        (SampleFormat::Float, 32),
    ];
    let input = noise(4000, 1);
    let mut reference: Option<Vec<f32>> = None;
    for (format, bits) in formats {
        let name = format!("format-{format:?}-{bits}.wav");
        let wav = TempWav::new(&name, 48_000, format, bits, &[&ir]);
        let mut fx = wav.load(48_000.0);
        let out = run(&mut *fx, &(input.clone(), input.clone()), 64).0;
        let reference = reference.get_or_insert_with(|| out.clone());
        let worst = |a: &[f32], b: &[f32]| {
            a.iter()
                .zip(b)
                .fold(0.0_f32, |worst, (a, b)| worst.max((a - b).abs()))
        };
        assert!(worst(&out, reference) < 1e-4, "{format:?} {bits}");
    }
}

#[test]
fn cabinet_response_does_not_depend_on_either_sample_rate() {
    // A sharp onset is the hardest case: it is flat, has no latency when the
    // rates match, and must stay flat and all but immediate when they do not.
    for (file_rate, amplitude) in [(44_100, 1.0), (48_000, 0.01), (96_000, 0.3)] {
        let mut ir = vec![0.0; 500];
        ir[0] = amplitude;
        let wav = TempWav::float(&format!("rates-{file_rate}.wav"), file_rate, &[&ir]);
        for rate in RATES {
            let mut fx = wav.load(rate);
            for hz in [100.0, 1000.0, 5000.0, 10_000.0] {
                let level = gain_at(&mut *fx, hz, rate);
                assert!(
                    level.abs() < 0.4,
                    "{file_rate} at {rate}, {hz} Hz: {level} dB"
                );
            }
            fx.reset();
            let mut click = vec![0.0; 256];
            click[0] = 1.0;
            let out = run(&mut *fx, &(click.clone(), click), 64).0;
            let peak = (0..256).max_by(|a, b| out[*a].abs().total_cmp(&out[*b].abs()));
            let delay = peak.unwrap() as f32 / rate;
            assert!(delay < 0.000_6, "{file_rate} at {rate}: {delay} s");
            assert!(file_rate as f32 != rate || out[0].abs() > 0.05);
        }
    }
}

#[test]
fn cabinet_controls_do_what_they_say() {
    let mut ir = vec![0.0; 64];
    ir[0] = 1.0;
    let wav = TempWav::float("controls.wav", 48_000, &[&ir]);
    let level = |settings: &[(&str, f32)], hz: f32| {
        let mut fx = wav.load(48_000.0);
        for (param, value) in settings {
            fx.set_param(index("cab", param), *value);
        }
        fx.reset();
        gain_at(&mut *fx, hz, 48_000.0)
    };
    assert!((level(&[("level", -6.0)], 1000.0) + 6.0).abs() < 0.1);
    assert!((level(&[("low_cut", 200.0)], 200.0) + 3.0).abs() < 0.1);
    assert!((level(&[("high_cut", 4000.0)], 4000.0) + 3.0).abs() < 0.1);
    // Dry signal bypasses the cuts as well as the cabinet.
    let dry = [("mix", 0.0), ("low_cut", 500.0), ("high_cut", 1500.0)];
    assert!(level(&dry, 100.0).abs() < 0.01);
}

#[test]
fn each_side_of_a_stereo_signal_gets_its_own_cabinet() {
    let wav = TempWav::float("own-side.wav", 48_000, &[&response(3000, 1)]);
    let play = |left: u32, right: u32| {
        let input = (noise(9600, left), noise(9600, right));
        run(&mut *wav.load(48_000.0), &input, 64)
    };
    let (left, right) = play(1, 2);
    assert!(left == play(1, 1).0 && right == play(2, 2).0);
    assert!(left != right);
}

/// Whatever its shape, a cabinet is as loud as none over a guitar's range.
#[test]
fn cabinets_are_equally_loud() {
    let mut dull = vec![0.0; 400];
    for (n, x) in dull.iter_mut().enumerate() {
        *x = 0.02 * (-(n as f32) / 20.0).exp();
    }
    let bright = vec![0.5, -0.5];
    let burst = response(2000, 1);
    for (name, ir) in [("dull", dull), ("bright", bright), ("burst", burst)] {
        let wav = TempWav::float(&format!("loud-{name}.wav"), 48_000, &[&ir]);
        let points = 24;
        let power = |point: i32| {
            let hz = 80.0 * 62.5_f32.powf((point as f32 + 0.5) / points as f32);
            10.0_f32.powf(gain_at(&mut *wav.load(48_000.0), hz, 48_000.0) / 10.0)
        };
        let average = (0..points).map(power).sum::<f32>() / points as f32;
        let level = 10.0 * average.log10();
        assert!(level.abs() < 1.0, "{name}: {level} dB");
    }
}

/// A response that only turns the signal over cancels it at half way.
#[test]
fn mix_blends_in_proportion() {
    let mut ir = vec![0.0; 64];
    ir[0] = -1.0;
    let wav = TempWav::float("mix.wav", 48_000, &[&ir]);
    let level = |mix: f32| {
        let mut fx = wav.load(48_000.0);
        fx.set_param(index("cab", "mix"), mix);
        fx.reset();
        gain_at(&mut *fx, 1000.0, 48_000.0)
    };
    assert!((level(25.0) + 6.02).abs() < 0.2, "{}", level(25.0));
    assert!(level(50.0) < -25.0, "{}", level(50.0));
    assert!(level(100.0).abs() < 0.1);
}

/// Turning a knob while playing ends where setting it beforehand does.
#[test]
fn knobs_work_while_playing() {
    let wav = TempWav::float("live-knobs.wav", 48_000, &[&response(500, 1)]);
    let load = |kind: &str| match kind {
        "cab" => wav.load(48_000.0),
        _ => load_nam(&model("wavenet"), 48_000.0).unwrap(),
    };
    let quiet: Vec<f32> = noise(19_200, 1).iter().map(|x| x * 0.1).collect();
    for descriptor in EFFECTS.iter() {
        for (i, param) in descriptor.params.iter().enumerate() {
            let value = param.from_travel(0.2);
            let (mut before, mut during) = (load(descriptor.id), load(descriptor.id));
            before.set_param(i, value);
            before.reset();
            during.set_param(i, value);
            let input = (quiet.clone(), quiet.clone());
            let (a, b) = (
                run(&mut *before, &input, 64).0,
                run(&mut *during, &input, 64).0,
            );
            let late = a.iter().zip(&b).skip(14_400);
            let error = late.fold(0.0_f32, |worst, (a, b)| worst.max((a - b).abs()));
            assert!(error < 1e-4, "{} {}: {error}", descriptor.id, param.id);
        }
    }
}

#[test]
fn stereo_responses_stay_on_their_side() {
    let (mut left, mut right) = (vec![0.0; 600], vec![0.0; 600]);
    (left[0], right[400]) = (0.5, 0.5);
    let wav = TempWav::float("sides.wav", 48_000, &[&left, &right]);
    let mut click = vec![0.0; 1000];
    click[0] = 1.0;
    let (l, r) = run(&mut *wav.load(48_000.0), &(click.clone(), click), 64);
    let loudest = |x: &[f32]| (0..x.len()).max_by(|a, b| x[*a].abs().total_cmp(&x[*b].abs()));
    assert_eq!((loudest(&l), loudest(&r)), (Some(0), Some(400)));
}

#[test]
fn long_responses_are_cut_after_one_second() {
    let wav = TempWav::float("long.wav", 48_000, &[&vec![0.01; 5 * 48_000]]);
    let mut input = vec![0.0; 60_000];
    input[0] = 1.0;
    let out = run(&mut *wav.load(48_000.0), &(input.clone(), input), 64).0;
    let end = out.iter().rposition(|x| x.abs() > 1e-3).unwrap();
    assert!((46_000..50_000).contains(&end), "{end}");
}

#[test]
fn bad_impulse_responses_are_rejected() {
    let error = |wav: &TempWav| load_cab(&wav.0, 48_000.0).err();
    let some = [0.1, 0.2];
    let silent = TempWav::float("silent.wav", 48_000, &[&[0.0; 100]]);
    let empty = TempWav::float("empty.wav", 48_000, &[&[]]);
    let surround = TempWav::float("surround.wav", 48_000, &[&some, &some, &some]);
    let nan = TempWav::float("nan.wav", 48_000, &[&[0.1, f32::NAN]]);
    for wav in [&silent, &empty, &surround, &nan] {
        assert!(matches!(error(wav), Some(Error::Invalid(_))));
    }
    let slow = TempWav::float("slow.wav", 100, &[&some]);
    assert!(matches!(error(&slow), Some(Error::SampleRate(_))));
    assert!(matches!(
        load_cab(Path::new("/nowhere"), 48_000.0),
        Err(Error::Io(_))
    ));
    assert!(load_cab(&std::env::temp_dir(), 48_000.0).is_err());
    assert!(matches!(
        load_cab(&model("lstm"), 48_000.0),
        Err(Error::Wav(_))
    ));

    // Damaged headers may load as something odd, but must never panic.
    let good = TempWav::new(
        "good.wav",
        48_000,
        SampleFormat::Int,
        24,
        &[&response(200, 1)],
    );
    let bytes = std::fs::read(&good.0).unwrap();
    for position in 0..64 {
        for value in [0, 1, 2, 7, 0x7f, 0x80, 0xff] {
            let mut damaged = bytes.clone();
            damaged[position] = value;
            std::fs::write(&good.0, &damaged).unwrap();
            let _ = load_cab(&good.0, 48_000.0);
        }
        std::fs::write(&good.0, &bytes[..position]).unwrap();
        assert!(error(&good).is_some());
    }
}

#[test]
fn unloaded_effects_pass_audio_through() {
    for descriptor in &EFFECTS {
        let mut fx = (descriptor.create)(48_000.0);
        for (i, p) in descriptor.params.iter().enumerate() {
            fx.set_param(i, p.min);
        }
        let input = (noise(100, 1), noise(100, 2));
        assert!(run(&mut *fx, &input, 64) == input);
    }
}
