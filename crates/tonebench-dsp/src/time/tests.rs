use std::f64::consts::TAU;

use super::EFFECTS;
use crate::{Coefficients, Descriptor, Effect, Svf, find_effect};

const RATE: f32 = 48_000.0;

type Stereo = [Vec<f32>; 2];

struct Rig {
    descriptor: &'static Descriptor,
    effect: Box<dyn Effect>,
}

impl Rig {
    /// Fully wet unless `settings` say otherwise.
    fn new(id: &str, rate: f32, settings: &[(&str, f32)]) -> Self {
        let descriptor = find_effect(id).unwrap();
        let mut rig = Self {
            descriptor,
            effect: (descriptor.create)(rate),
        };
        rig.set("mix", 100.0);
        for (id, value) in settings {
            rig.set(id, *value);
        }
        rig.effect.reset();
        rig
    }

    fn set(&mut self, id: &str, value: f32) {
        let params = self.descriptor.params;
        let index = params.iter().position(|p| p.id == id).unwrap();
        self.effect.set_param(index, value);
    }

    fn run(&mut self, input: &[f32]) -> Stereo {
        self.run_stereo([input.to_vec(), input.to_vec()])
    }

    fn run_stereo(&mut self, mut audio: Stereo) -> Stereo {
        let [left, right] = &mut audio;
        self.effect.process(left, right);
        audio
    }
}

fn impulse(len: usize) -> Vec<f32> {
    let mut x = vec![0.0; len];
    x[0] = 1.0;
    x
}

fn noise(len: usize) -> Vec<f32> {
    let mut seed = 1_u32;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    (0..len).map(|_| next()).collect()
}

fn sine(hz: f64, level: f64, len: usize) -> Vec<f32> {
    (0..len)
        .map(|n| (level * (TAU * hz * n as f64 / f64::from(RATE)).sin()) as f32)
        .collect()
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32).sqrt()
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |max, x| max.max(x.abs()))
}

fn db(ratio: f32) -> f32 {
    20.0 * ratio.max(1e-20).log10()
}

fn correlation(a: &[f32], b: &[f32]) -> f32 {
    let mean = a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>() / a.len() as f32;
    mean / (rms(a) * rms(b))
}

fn mono([left, right]: &Stereo) -> Vec<f32> {
    left.iter().zip(right).map(|(l, r)| 0.5 * (l + r)).collect()
}

fn filter(x: &mut [f32], c: Coefficients) {
    let mut state = Svf::default();
    x.iter_mut().for_each(|x| *x = state.tick(&c, *x));
}

fn octave_band(x: &[f32], hz: f32) -> Vec<f32> {
    let mut x = x.to_vec();
    for _ in 0..2 {
        filter(&mut x, Coefficients::high_pass(hz / 1.41, 0.707, RATE));
        filter(&mut x, Coefficients::low_pass(hz * 1.41, 0.707, RATE));
    }
    x
}

/// Decay time from the backward-integrated energy between -5 and -35 dB.
fn rt60(x: &[f32]) -> f32 {
    let mut energy: Vec<f64> = x.iter().map(|x| f64::from(*x).powi(2)).collect();
    for i in (0..energy.len() - 1).rev() {
        energy[i] += energy[i + 1];
    }
    let below = |db: f64| {
        let level = energy[0] * 10.0_f64.powf(db / 10.0);
        energy.iter().position(|e| *e < level).unwrap()
    };
    2.0 * (below(-35.0) - below(-5.0)) as f32 / RATE
}

/// Geometric over arithmetic mean of the power spectrum, relative to its
/// local average. 0.56 for white noise and lower when modes stick out.
fn flatness(x: &[f32]) -> f64 {
    let n = x.len();
    let step = f64::from(RATE) / n as f64;
    let power: Vec<f64> = (0..600)
        .map(|k| {
            // Direct transform of a Hann-windowed bin from 300 Hz upwards.
            let (dsin, dcos) = (TAU * (300.0 / step + k as f64) / n as f64).sin_cos();
            let (hsin, hcos) = (TAU / n as f64).sin_cos();
            let (mut c, mut s, mut hc, mut hs) = (1.0, 0.0, 1.0, 0.0);
            let (mut re, mut im) = (0.0, 0.0);
            for &x in x {
                let x = f64::from(x) * (1.0 - hc);
                re += x * c;
                im += x * s;
                (c, s) = (c * dcos - s * dsin, s * dcos + c * dsin);
                (hc, hs) = (hc * hcos - hs * hsin, hs * hcos + hc * hsin);
            }
            re * re + im * im
        })
        .collect();
    let bands = power.chunks(100).map(|band| {
        let mean = band.iter().sum::<f64>() / band.len() as f64;
        band.iter().map(|p| (p / mean).ln()).sum::<f64>() / band.len() as f64
    });
    (bands.sum::<f64>() / 6.0).exp()
}

#[test]
fn mix_keeps_the_dry_level_until_halfway() {
    for effect in EFFECTS {
        for (mix, expected) in [
            (0.0, 1.0),
            (30.0, 1.0),
            (50.0, 1.0),
            (75.0, 0.5),
            (100.0, 0.0),
        ] {
            // The first sample precedes every repeat and reflection.
            let dry = Rig::new(effect.id, RATE, &[("mix", mix)]).run(&impulse(1))[0][0];
            assert!((dry - expected).abs() < 0.03, "{}: {mix}% {dry}", effect.id);
        }
    }
}

/// Neither jumps nor sweeps may add clicks, heard as energy far above a low
/// note.
#[test]
fn moving_any_control_is_silent() {
    let len = 48_000;
    let mut input = sine(220.0, 0.25, len);
    // An abrupt start would click, and repeat.
    for (n, x) in input[..4800].iter_mut().enumerate() {
        *x *= 0.5 - 0.5 * (n as f32 * std::f32::consts::PI / 4800.0).cos();
    }
    for effect in EFFECTS {
        for (index, param) in effect.params.iter().enumerate() {
            for sweep in [false, true] {
                let mut rig = Rig::new(effect.id, RATE, &[("mix", 50.0)]);
                let mut audio = [input.clone(), input.clone()];
                let [left, right] = &mut audio;
                let blocks = left.chunks_mut(64).zip(right.chunks_mut(64));
                for (block, (l, r)) in blocks.enumerate() {
                    if sweep {
                        let travel = 0.5 + 0.5 * (block as f32 * 0.03).sin();
                        rig.effect.set_param(index, param.from_travel(travel));
                    } else if block % 150 == 100 {
                        let travel = ((block / 150) % 2) as f32;
                        rig.effect.set_param(index, param.from_travel(travel));
                    }
                    rig.effect.process(l, r);
                }
                for channel in &mut audio {
                    for _ in 0..3 {
                        filter(channel, Coefficients::high_pass(5000.0, 0.707, RATE));
                    }
                    let click = db(peak(channel));
                    assert!(click < -76.0, "{} {}: {click} dB", effect.id, param.id);
                }
            }
        }
    }
}

#[test]
fn tails_end_in_exact_silence_without_dc() {
    type Setting = (&'static str, f32);
    let cases: [(&str, &[Setting], Setting); 9] = [
        ("delay", &[("time", 60.0)], ("feedback", 100.0)),
        ("digital", &[("time", 60.0)], ("feedback", 100.0)),
        ("ping_pong", &[("time", 60.0)], ("feedback", 100.0)),
        (
            "dual_delay",
            &[("time", 60.0), ("time_right", 70.0)],
            ("feedback", 100.0),
        ),
        ("reverse", &[("time", 100.0)], ("feedback", 95.0)),
        ("reverb", &[("decay", 0.8)], ("decay", 30.0)),
        ("room", &[("decay", 0.8)], ("decay", 2.5)),
        ("hall", &[("decay", 0.8)], ("decay", 15.0)),
        ("plate", &[("decay", 0.8)], ("decay", 8.0)),
    ];
    for (id, short, longest) in cases {
        let mut rig = Rig::new(id, RATE, short);
        rig.run(&vec![0.5; 24_000]);
        let tail = rig.run(&vec![0.0; 48_000 * 5]);
        assert!(peak(&tail[0][..4800]) > 1e-4, "{id} has no tail");
        for channel in &tail {
            assert_eq!(peak(&channel[48_000 * 4..]), 0.0, "{id}");
        }
        let mut rig = Rig::new(id, RATE, &[longest]);
        let steady = rig.run(&vec![0.5; 48_000 * 6]);
        let last = &steady[0][48_000 * 5..];
        let mean = last.iter().sum::<f32>() / last.len() as f32;
        assert!(mean.abs() < 1e-3, "{id} drifts to {mean}");
    }
}

#[test]
fn delay_repeats_land_on_time() {
    for rate in [44_100.0, 96_000.0] {
        for ms in [20.0, 250.0, 2000.0] {
            // A bright tone, because a dark one smears the peaks.
            let settings = [
                ("time", ms),
                ("modulation", 0.0),
                ("feedback", 60.0),
                ("tone", 12_000.0),
            ];
            let time = (ms * rate / 1000.0) as usize;
            let output = Rig::new("delay", rate, &settings).run(&impulse(time * 3 + 99));
            let output = mono(&output);
            for repeat in 1..=3 {
                let window = &output[repeat * time - 90..repeat * time + 90];
                let loudest = (0..180)
                    .max_by(|a, b| window[*a].abs().total_cmp(&window[*b].abs()))
                    .unwrap();
                assert!(
                    loudest.abs_diff(90) <= 4,
                    "{ms} ms repeat {repeat}: {loudest}"
                );
            }
        }
    }
}

#[test]
fn delay_moves_to_a_new_time() {
    let mut rig = Rig::new("delay", RATE, &[("time", 500.0), ("modulation", 0.0)]);
    rig.set("time", 100.0);
    rig.set("time", 200.0);
    rig.run(&[0.0; 9600]);
    let output = mono(&rig.run(&impulse(30_000)));
    assert!(peak(&output[..9590]) < 1e-3);
    assert!(peak(&output[9590..9620]) > 0.1);
}

#[test]
fn delay_feedback_sets_the_level_of_each_repeat() {
    let settings = [
        ("time", 200.0),
        ("feedback", 50.0),
        ("modulation", 0.0),
        ("tone", 12_000.0),
    ];
    let mut input = sine(500.0, 0.02, 9600);
    input.resize(48_000, 0.0);
    let output = mono(&Rig::new("delay", RATE, &settings).run(&input));
    let levels: Vec<f32> = output[9600..].chunks(9600).map(rms).collect();
    for pair in levels.windows(2) {
        let step = db(pair[1] / pair[0]);
        assert!((step + 6.02).abs() < 0.3, "{step} dB per repeat");
    }
}

#[test]
fn delay_self_oscillation_is_bounded() {
    let settings = [("time", 100.0), ("feedback", 110.0), ("spread", 100.0)];
    let mut rig = Rig::new("delay", RATE, &settings);
    let loud = rig.run(&noise(48_000 * 4));
    assert!(peak(&loud[0]) < 1.5 && peak(&loud[1]) < 1.5);
    rig.run(&vec![0.0; 48_000 * 10]);
    let sustained = rig.run(&vec![0.0; 48_000]);
    assert!(rms(&mono(&sustained)) > 0.05, "oscillation died");
}

#[test]
fn delay_darkens_each_repeat() {
    let settings = [("time", 100.0), ("feedback", 80.0), ("tone", 2000.0)];
    let output = mono(&Rig::new("delay", RATE, &settings).run(&impulse(24_000)));
    let brightness = |repeat: usize| {
        let window = &output[repeat * 4800 - 500..repeat * 4800 + 2000];
        rms(&octave_band(window, 4000.0)) / rms(&octave_band(window, 500.0))
    };
    assert!(brightness(2) < 0.7 * brightness(1));
    assert!(brightness(4) < 0.7 * brightness(2));
}

#[test]
fn delay_spread_alternates_sides_and_keeps_the_stereo_image() {
    let at = |spread: f32, repeat: usize| {
        let settings = [("time", 100.0), ("feedback", 80.0), ("spread", spread)];
        let output = Rig::new("delay", RATE, &settings).run(&impulse(12_000));
        let window = repeat * 4800 - 300..repeat * 4800 + 300;
        output.map(|channel| rms(&channel[window.clone()]))
    };
    let [left, right] = at(0.0, 1);
    assert_eq!(left, right);
    let [left, right] = at(100.0, 1);
    assert!(right < 1e-4 * left);
    let [left, right] = at(100.0, 2);
    assert!(left < 1e-4 * right);

    let mut rig = Rig::new("delay", RATE, &[("time", 100.0), ("spread", 0.0)]);
    let [left, right] = rig.run_stereo([impulse(9000), vec![0.0; 9000]]);
    assert!(peak(&left) > 0.1 && peak(&right) < 1e-6);
}

/// Runs at the highest rate, where fades have the most steps to round.
#[test]
fn reverb_follows_successive_pre_delays() {
    let rate = 192_000.0;
    let mut rig = Rig::new("reverb", rate, &[("tone", 16_000.0), ("decay", 0.3)]);
    for ms in [50.0, 100.0, 200.0] {
        rig.set("pre_delay", ms);
        rig.run(&vec![0.0; 192_000]);
        let output = rig.run(&impulse(96_000));
        let onset = output[0].iter().position(|x| x.abs() > 1e-4).unwrap() as f32;
        let late = onset * 1000.0 / rate - ms;
        assert!((0.0..10.0).contains(&late), "{ms} ms starts {late} ms late");
    }
}

#[test]
fn reverb_decay_matches_its_setting() {
    for (decay, size) in [(0.5, 10.0), (4.0, 70.0)] {
        let settings = [("decay", decay), ("size", size), ("tone", 4000.0)];
        let mut rig = Rig::new("reverb", RATE, &settings);
        let output = rig.run(&impulse((RATE * (decay + 0.2)) as usize));
        for (hz, low, high) in [
            (125.0, 0.87, 1.13),
            (250.0, 0.87, 1.13),
            (500.0, 0.87, 1.13),
            (1000.0, 0.8, 1.05),
            // Half at the tone frequency, averaged over the octave.
            (4000.0, 0.5, 0.7),
        ] {
            let ratio = rt60(&octave_band(&output[0], hz)) / decay;
            assert!((low..high).contains(&ratio), "{decay} s at {hz}: {ratio}");
        }
    }
}

/// Echo density as defined by Abel and Huang, "A Simple, Robust Measure of
/// Reverberation Echo Density", AES 121st Convention, 2006: one when samples
/// are distributed like Gaussian noise.
#[test]
fn reverb_becomes_dense_quickly_and_stays_dense() {
    for size in [0.0, 60.0, 100.0] {
        let settings = [("size", size), ("pre_delay", 0.0), ("tone", 16_000.0)];
        let output = Rig::new("reverb", RATE, &settings).run(&impulse(24_000));
        for ms in [30, 50, 80, 120, 200, 400] {
            let window = &output[0][ms * 48 - 480..ms * 48 + 480];
            let spread = rms(window);
            let outside = window.iter().filter(|x| x.abs() > spread).count();
            let density = outside as f32 / 960.0 / 0.3173;
            assert!(density > 0.8, "size {size} at {ms} ms: {density}");
        }
    }
}

/// The onset must flow into the tail with neither a gap nor a slap.
#[test]
fn reverb_envelope_is_smooth() {
    for size in [0.0, 60.0, 100.0] {
        let settings = [("size", size), ("pre_delay", 0.0)];
        let output = Rig::new("reverb", RATE, &settings).run(&impulse(24_000));
        let levels: Vec<f32> = output[0][1440..].chunks(960).map(|x| db(rms(x))).collect();
        for pair in levels.windows(2) {
            let step = pair[1] - pair[0];
            assert!(step.abs() < 3.0, "size {size}: {step} dB step");
        }
    }
}

#[test]
fn reverb_tail_does_not_ring() {
    for (decay, size) in [(0.5, 0.0), (3.0, 60.0), (30.0, 100.0)] {
        let settings = [("decay", decay), ("size", size), ("tone", 16_000.0)];
        let output = Rig::new("reverb", RATE, &settings).run(&impulse(48_000));
        let start = (RATE * (0.4 * decay).min(0.6)) as usize;
        let tail: Vec<f32> = output[0][start..start + 16_384]
            .iter()
            .enumerate()
            .map(|(n, x)| x * (6.9078 * n as f32 / (decay * RATE)).exp())
            .collect();
        let flatness = flatness(&tail);
        assert!(flatness > 0.45, "{decay} s, size {size}: {flatness}");
    }
}

#[test]
fn reverb_is_wide_and_survives_mono() {
    let output = Rig::new("reverb", RATE, &[]).run(&impulse(96_000));
    let correlation = correlation(&output[0], &output[1]);
    assert!(correlation.abs() < 0.15, "correlation {correlation}");
    let loss = db(rms(&mono(&output)) / rms(&output[0]));
    assert!((-3.6..-2.4).contains(&loss), "mono sum {loss} dB");
}

#[test]
fn reverb_level_is_steady_across_decay() {
    let input = octave_band(&noise(48_000 * 6), 700.0);
    for (decay, low, high) in [(0.5, -7.0, 0.0), (2.8, -1.5, 1.5), (30.0, 0.0, 5.0)] {
        let output = Rig::new("reverb", RATE, &[("decay", decay)]).run(&input);
        let level = db(rms(&output[0][48_000 * 4..]) / rms(&input));
        assert!((low..high).contains(&level), "{decay} s: {level} dB");
    }
}

#[test]
fn reverb_width_goes_from_mono_to_wider() {
    let sides = |width: f32| {
        let [left, right] = Rig::new("reverb", RATE, &[("width", width)]).run(&noise(24_000));
        let part = |sign: f32| -> Vec<f32> {
            let pairs = left.iter().zip(&right);
            pairs.map(|(l, r)| 0.5 * (l + sign * r)).collect()
        };
        (rms(&part(1.0)), rms(&part(-1.0)))
    };
    let (mid, side) = sides(100.0);
    assert!((0.7..1.4).contains(&(side / mid)), "{}", side / mid);
    let (mono_mid, mono_side) = sides(0.0);
    assert!(mono_side < 1e-6 && (mono_mid / mid - 1.0).abs() < 1e-3);
    let (wide_mid, wide_side) = sides(150.0);
    assert!((wide_side / side - 1.5).abs() < 1e-3 && (wide_mid / mid - 1.0).abs() < 1e-3);
}

const SPACES: [&str; 5] = ["room", "hall", "plate", "shimmer", "cloud"];

#[test]
fn every_space_decays_as_set_and_does_not_ring() {
    for id in SPACES {
        let descriptor = find_effect(id).unwrap();
        let spec = descriptor.params.iter().find(|p| p.id == "decay").unwrap();
        let decay = spec.default.min(6.0);
        let settings = [("decay", decay), ("tone", 8000.0), ("low_cut", 20.0)];
        let settings = if id == "shimmer" {
            [&settings[..], &[("octave", 0.0)]].concat()
        } else {
            settings.to_vec()
        };
        let len = (RATE * (decay + 0.5)) as usize;
        let output = Rig::new(id, RATE, &settings).run(&impulse(len));
        for hz in [250.0, 500.0, 1000.0] {
            let ratio = rt60(&octave_band(&output[0], hz)) / decay;
            assert!((0.78..1.25).contains(&ratio), "{id} at {hz}: {ratio}");
        }
        let start = (RATE * (0.3 * decay).min(0.8)) as usize;
        let tail: Vec<f32> = output[0][start..start + 16_384]
            .iter()
            .enumerate()
            .map(|(n, x)| x * (6.9078 * n as f32 / (decay * RATE)).exp())
            .collect();
        let flatness = flatness(&tail);
        assert!(flatness > 0.42, "{id}: {flatness}");
    }
}

/// A short tail is little more than one glimpse of the modes, so this averages many,
/// at different moments of the modulation. Perfect noise scores 0.56.
#[test]
fn room_has_enough_modes_not_to_ring() {
    let score = |size: f32| {
        let settings = [("size", size), ("tone", 16_000.0), ("early", 0.0)];
        let mut rig = Rig::new("room", RATE, &settings);
        let mut sum = 0.0;
        for run in 0..12 {
            rig.effect.reset();
            rig.run(&vec![0.0; 1 + run * 7919]);
            for channel in rig.run(&impulse(12_000 + 16_384)) {
                let tail: Vec<f32> = channel[12_000..]
                    .iter()
                    .enumerate()
                    .map(|(n, x)| x * (6.9078 * n as f32 / (0.8 * RATE)).exp())
                    .collect();
                sum += flatness(&tail) / 24.0;
            }
        }
        sum
    };
    for (size, least) in [(0.0, 0.47), (50.0, 0.53)] {
        let score = score(size);
        assert!(score > least, "size {size}: {score}");
    }
}

/// High notes last nearly as long as in a good hall, but never as long as the rest.
#[test]
fn default_tails_are_airy_but_darker_than_the_guitar() {
    let ratios = ["reverb", "room", "hall", "plate", "cloud"].map(|id| {
        let decay = if id == "room" { 0.8 } else { 3.0 };
        let mut rig = Rig::new(id, RATE, &[("decay", decay)]);
        let output = rig.run(&impulse((RATE * (decay + 0.5)) as usize));
        let time = |hz| rt60(&octave_band(&output[0], hz)) + rt60(&octave_band(&output[1], hz));
        (id, time(4000.0) / time(500.0))
    });
    let good = |(_, ratio): &(&str, f32)| (0.67..0.92).contains(ratio);
    assert!(ratios.iter().all(good), "{ratios:?}");
}

/// The delays move to keep modes from ringing, which must not be heard as vibrato.
/// Trained ears notice about 5 cents.
#[test]
fn room_does_not_waver() {
    let hz = 440.0;
    let output = Rig::new("room", RATE, &[]).run(&sine(hz, 0.2, 48_000 * 12));
    let vectors: Vec<(f64, f64)> = output[0][48_000..]
        .as_chunks::<960>()
        .0
        .iter()
        .enumerate()
        .map(|(block, x)| {
            x.iter().enumerate().fold((0.0, 0.0), |(re, im), (n, x)| {
                let (sin, cos) = (TAU * hz * (block * 960 + n) as f64 / 48_000.0).sin_cos();
                let x = f64::from(*x) * (0.5 - 0.5 * (TAU * n as f64 / 960.0).cos());
                (re + x * cos, im - x * sin)
            })
        })
        .collect();
    let (mut spread, mut power) = (0.0, 0.0);
    for pair in vectors.windows(2) {
        let [(a, b), (c, d)] = [pair[0], pair[1]];
        let turned = (d * a - c * b).atan2(c * a + d * b) / TAU * 50.0;
        let weight = c * c + d * d;
        spread += weight * (1200.0 * (1.0 + turned / hz).log2()).powi(2);
        power += weight;
    }
    let cents = (spread / power).sqrt();
    assert!(cents < 3.0, "{cents} cents");
}

#[test]
fn every_space_is_wide_and_survives_mono() {
    for id in SPACES {
        let output = Rig::new(id, RATE, &[]).run(&noise(96_000));
        let output = output.map(|x| x[48_000..].to_vec());
        let correlation = correlation(&output[0], &output[1]);
        assert!(correlation.abs() < 0.3, "{id}: correlation {correlation}");
        let loss = db(rms(&mono(&output)) / rms(&output[0]));
        assert!((-4.5..-1.8).contains(&loss), "{id}: mono sum {loss} dB");
    }
}

/// Level of the wet signal under steady playing, so that no space is far louder
/// than the others.
#[test]
fn every_space_is_about_as_loud_as_the_guitar() {
    let input = octave_band(&noise(48_000 * 12), 700.0);
    for id in SPACES {
        let settings: &[_] = if id == "cloud" { &[("duck", 0.0)] } else { &[] };
        let output = Rig::new(id, RATE, settings).run(&input);
        let level = db(rms(&output[0][48_000 * 9..]) / rms(&input));
        assert!((-3.5..3.5).contains(&level), "{id}: {level} dB");
    }
}

/// How long half of the energy takes to arrive, in milliseconds.
fn arrival(id: &str) -> f32 {
    let settings = [("decay", 2.0)];
    let output = Rig::new(id, RATE, &settings).run(&impulse(96_000));
    let total: f32 = output[0].iter().map(|x| x * x).sum();
    let mut sum = 0.0;
    let half = output[0].iter().position(|x| {
        sum += x * x;
        sum > 0.5 * total
    });
    half.unwrap() as f32 / 48.0
}

#[test]
fn spaces_begin_differently() {
    let [room, hall, plate, _, cloud] = SPACES.map(arrival);
    assert!(
        room < plate && plate < hall && hall < cloud,
        "{room} {plate} {hall} {cloud}"
    );
}

#[test]
fn shimmer_sings_an_octave_and_a_fifth_higher() {
    let note = sine(440.0, 0.2, 48_000 * 4);
    let level = |octave: f32, fifth: f32, hz: f64| {
        let settings = [("octave", octave), ("fifth", fifth), ("modulation", 0.0)];
        let output = Rig::new("shimmer", RATE, &settings).run(&note);
        let tail = &output[0][48_000 * 3..];
        // Within 12 Hz, as the grains and the modulation widen the line.
        let mut power = 0.0;
        for offset in -12..=12 {
            let step = TAU * (hz + f64::from(offset)) / f64::from(RATE);
            let (mut re, mut im) = (0.0, 0.0);
            for (n, x) in tail.iter().enumerate() {
                let (sin, cos) = (step * n as f64).sin_cos();
                re += f64::from(*x) * cos;
                im += f64::from(*x) * sin;
            }
            power += re * re + im * im;
        }
        10.0 * (power.max(1e-9)).log10()
    };
    let plain = level(0.0, 0.0, 440.0);
    assert!(level(0.0, 0.0, 880.0) < plain - 50.0);
    assert!(level(80.0, 0.0, 880.0) > plain - 18.0);
    assert!(level(0.0, 80.0, 660.0) > plain - 18.0);
}

#[test]
fn shimmer_never_runs_away() {
    let settings = [
        ("decay", 20.0),
        ("octave", 100.0),
        ("fifth", 100.0),
        ("tone", 16_000.0),
        ("low_cut", 20.0),
    ];
    let mut rig = Rig::new("shimmer", RATE, &settings);
    let mut last = 0.0;
    for second in 0..30 {
        let input: Vec<f32> = noise(48_000).iter().map(|x| 0.2 * x).collect();
        last = rms(&rig.run(&input)[0]);
        assert!(last < 1.5, "{last} after {second} s");
    }
    for _ in 0..25 {
        rig.run(&vec![0.0; 48_000]);
    }
    let quiet = rms(&rig.run(&vec![0.0; 48_000])[0]);
    assert!(quiet < 0.1 * last, "{quiet} is left of {last}");
}

/// Times in samples and sides of the loudest moments of an echo.
fn bounces(id: &str, settings: &[(&str, f32)], at: &[usize]) -> Vec<[f32; 2]> {
    let settings = [&[("modulation", 0.0), ("tone", 18_000.0)], settings].concat();
    let len = at.iter().max().unwrap() + 100;
    let output = Rig::new(id, RATE, &settings).run(&impulse(len));
    let total: f32 = output.iter().flatten().map(|x| x * x).sum();
    let found: Vec<_> = at
        .iter()
        .map(|at| [0, 1].map(|side| peak(&output[side][at - 3..at + 3])))
        .collect();
    let there: f32 = (at.iter())
        .flat_map(|at| [0, 1].map(|side| &output[side][at - 3..at + 60]))
        .flatten()
        .map(|x| x * x)
        .sum();
    assert!(there > 0.9 * total, "{id} has other repeats");
    found
}

#[test]
fn ping_pong_bounces_and_swings() {
    let found = bounces(
        "ping_pong",
        &[("time", 100.0), ("feedback", 80.0)],
        &[4800, 9600, 14_400, 19_200],
    );
    for (n, [left, right]) in found.iter().enumerate() {
        let (loud, quiet) = if n % 2 == 0 {
            (left, right)
        } else {
            (right, left)
        };
        assert!(*loud > 0.2 && *quiet < 1e-3, "{n}: {left} {right}");
    }
    let swung = [("time", 100.0), ("feedback", 80.0), ("swing", 75.0)];
    bounces("ping_pong", &swung, &[7200, 9600, 16_800, 19_200]);
}

#[test]
fn dual_delay_has_a_time_for_each_side() {
    let settings = [("time", 75.0), ("time_right", 100.0), ("feedback", 0.0)];
    let found = bounces("dual_delay", &settings, &[3600, 4800]);
    assert!(found[0][0] > 0.4 && found[0][1] < 1e-3, "{found:?}");
    assert!(found[1][1] > 0.4 && found[1][0] < 1e-3, "{found:?}");
}

#[test]
fn digital_delay_keeps_both_sides_apart() {
    let mut rig = Rig::new("digital", RATE, &[("time", 100.0)]);
    let [left, right] = rig.run_stereo([impulse(12_000), vec![0.0; 12_000]]);
    assert!(peak(&left) > 0.3 && peak(&right) == 0.0);
}

/// Projected on the note, so that a flipped sign counts.
#[test]
fn feedback_of_the_digital_delays_sets_the_level_of_each_repeat() {
    // The side that repeats, for odd and even ones.
    for (id, sides) in [
        ("digital", [0, 0]),
        ("ping_pong", [0, 1]),
        ("dual_delay", [0, 0]),
    ] {
        let mut settings = vec![("time", 200.0), ("feedback", 50.0)];
        settings.extend([("modulation", 0.0), ("tone", 18_000.0)]);
        if id == "digital" {
            settings.push(("low_cut", 20.0));
        }
        let note = sine(1000.0, 0.2, 9600);
        let mut input = note.clone();
        input.resize(48_000, 0.0);
        let output = Rig::new(id, RATE, &settings).run(&input);
        let level = |n: usize| -> f32 {
            let repeat = &output[sides[(n - 1) % 2]][9600 * n..];
            repeat.iter().zip(&note).map(|(a, b)| a * b).sum()
        };
        for n in 1..3 {
            let step = level(n + 1) / level(n);
            assert!((step - 0.5).abs() < 0.03, "{id}, repeat {n}: {step}");
        }
    }
}

/// Full modulation bends the repeats by what the comments promise: 0.55 Hz by 2.2 ms,
/// and 0.5 Hz by 2 ms plus 5.3 Hz by 0.06 ms. Catches a depth or a speed that is not
/// connected.
#[test]
fn modulation_of_the_delays_is_as_deep_as_documented() {
    let settings = [("time", 100.0), ("feedback", 0.0), ("modulation", 100.0)];
    for (id, expected) in [("digital", 13.1), ("delay", 14.3)] {
        let [output, _] = Rig::new(id, RATE, &settings).run(&sine(500.0, 0.1, 48_000 * 6));
        let crossings: Vec<f32> = (96_000..output.len())
            .filter(|n| output[n - 1] < 0.0 && output[*n] >= 0.0)
            .map(|n| n as f32 - output[n] / (output[n] - output[n - 1]))
            .collect();
        let cycles = crossings.windows(6).map(|w| (w[5] - w[0]) / 5.0);
        let cents = cycles.map(|cycle| 1200.0 * (RATE / 500.0 / cycle).log2().abs());
        let most = cents.fold(0.0, f32::max);
        assert!((most / expected - 1.0).abs() < 0.12, "{id}: {most} cents");
    }
}

/// They are modulated a quarter of a cycle apart, which makes the repeats wide.
#[test]
fn the_sides_of_a_digital_delay_drift_apart() {
    let settings = [("time", 100.0), ("feedback", 0.0), ("modulation", 100.0)];
    let output = Rig::new("digital", RATE, &settings).run(&sine(500.0, 0.1, 96_000));
    let [left, right] = &output;
    let side: Vec<f32> = left.iter().zip(right).map(|(l, r)| l - r).collect();
    let width = db(rms(&side) / rms(left));
    assert!(width > -20.0, "{width}");
}

#[test]
fn delays_at_full_feedback_stay_bounded() {
    for id in ["digital", "ping_pong", "dual_delay", "reverse"] {
        let settings = [("time", 100.0), ("feedback", 95.0)];
        let mut rig = Rig::new(id, RATE, &settings);
        let loud = rig.run(&noise(48_000 * 8));
        let peak = peak(&loud[0]).max(peak(&loud[1]));
        assert!(peak < 4.5, "{id}: {peak}");
    }
}

#[test]
fn ducking_lets_go_when_the_guitar_stops() {
    let gain = |duck: f32| {
        let settings = [("time", 100.0), ("feedback", 100.0), ("duck", duck)];
        let mut rig = Rig::new("digital", RATE, &settings);
        let playing = rms(&rig.run(&sine(500.0, 0.2, 48_000))[0][24_000..]);
        rig.run(&vec![0.0; 48_000 * 2]);
        (playing, rms(&rig.run(&vec![0.0; 4800])[0]))
    };
    let (open, open_later) = gain(0.0);
    let (ducked, later) = gain(100.0);
    assert!(db(ducked / open) < -9.0, "{}", db(ducked / open));
    assert!(db(later / open_later) > -1.5, "{}", db(later / open_later));
}

#[test]
fn reverse_delay_never_runs_away() {
    for spread in [0.0, 40.0, 100.0] {
        let settings = [("feedback", 95.0), ("spread", spread), ("time", 300.0)];
        let mut rig = Rig::new("reverse", RATE, &settings);
        let mut input = sine(220.0, 0.2, 48_000);
        input.resize(48_000 * 25, 0.0);
        let [left, right] = rig.run(&input);
        let level = |second: usize| {
            let part =
                |x: &[f32]| -> f32 { x[48_000 * second..][..96_000].iter().map(|x| x * x).sum() };
            10.0 * (part(&left) + part(&right)).log10()
        };
        let (early, late) = (level(3), level(22));
        println!("spread {spread}: {early:.1} to {late:.1} dB");
        assert!(late < early - 1.0, "spread {spread}: {early} to {late} dB");
    }
}

#[test]
fn reverse_delay_plays_backwards() {
    // A note that dies away comes back growing.
    let mut input: Vec<f32> = sine(500.0, 0.5, 9600)
        .iter()
        .enumerate()
        .map(|(n, x)| x * (-(n as f32) / 2400.0).exp())
        .collect();
    let first = 24_000 - 9600;
    input.splice(0..0, vec![0.0; first]);
    input.resize(60_000, 0.0);
    let settings = [
        ("time", 500.0),
        ("feedback", 0.0),
        ("smooth", 0.0),
        ("spread", 0.0),
    ];
    let output = &Rig::new("reverse", RATE, &settings).run(&input)[0];
    // The piece that starts right after the note hears it from its end.
    let levels: Vec<f32> = output[24_800..33_600].chunks(1600).map(rms).collect();
    let grows = levels.windows(2).all(|x| x[1] > x[0]);
    assert!(grows, "{levels:?}");
}

/// Changes of the time must not leave the two rows out of step or cut a piece.
#[test]
fn reverse_delay_survives_restless_times() {
    let mut rig = Rig::new("reverse", RATE, &[("smooth", 100.0), ("feedback", 0.0)]);
    let note = sine(220.0, 0.25, 4800);
    for ms in [1500.0, 100.0, 700.0, 100.0, 1500.0, 130.0].repeat(5) {
        rig.set("time", ms);
        let output = rig.run(&note);
        assert!(peak(&output[0]) < 0.8);
    }
}
