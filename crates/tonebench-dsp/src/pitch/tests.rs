use std::f64::consts::TAU;

use super::*;

const RATE: f32 = 48_000.0;
/// Every open string of the tunings a guitar, seven-string or bass is likely to
/// have, and the highest fret.
const NOTES: [f64; 14] = [
    30.87, 32.70, 41.20, 55.0, 61.74, 65.41, 73.42, 82.41, 110.0, 146.83, 196.0, 246.94, 329.63,
    1318.5,
];

fn cents(measured: f32, expected: f64) -> f64 {
    1200.0 * (f64::from(measured) / expected).log2()
}

struct Random(u32);

impl Random {
    /// Evenly spread over 0 to 1.
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(self.0 >> 8) / f64::from(1 << 24)
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.next()
    }
}

/// A string struck at time zero.
#[derive(Clone, Copy, Debug)]
struct String {
    /// Frequency of the first partial.
    frequency: f64,
    stiffness: f64,
    /// Where it is struck and heard, as shares of its length.
    pick: f64,
    pickup: f64,
    /// Time constant of the first partial in seconds. Higher ones are shorter.
    decay: f64,
    level: f64,
    /// How much of the first partial is heard, which on a bass can be little.
    body: f64,
}

impl String {
    fn new(frequency: f64) -> Self {
        Self {
            frequency,
            stiffness: 8e-5,
            pick: 0.13,
            pickup: 0.21,
            decay: 1.5,
            level: 0.2,
            body: 1.0,
        }
    }

    fn play(&self, rate: f32, seconds: f64) -> Vec<f32> {
        use std::f64::consts::PI;
        let count = (seconds * f64::from(rate)) as usize;
        let mut sound = vec![0.0; count];
        for n in (1..40).map(f64::from) {
            let stretch = |n: f64| (1.0 + self.stiffness * n * n).sqrt();
            let frequency = self.frequency * n * stretch(n) / stretch(1.0);
            if frequency > f64::from(rate) * 0.45 {
                break;
            }
            let body = if n == 1.0 { self.body } else { 1.0 };
            let strength = body * (n * PI * self.pick).sin() * (n * PI * self.pickup).sin() / n;
            let decay = self.decay / (1.0 + 0.02 * n * n);
            for (i, sample) in sound.iter_mut().enumerate() {
                let time = i as f64 / f64::from(rate);
                let envelope = (-time / decay).exp() * (time / 0.002).min(1.0);
                *sample += strength * envelope * (TAU * frequency * time + 0.7 * n * n).sin();
            }
        }
        let peak = sound.iter().fold(0.0, |peak: f64, s| peak.max(s.abs()));
        sound
            .iter()
            .map(|s| (s / peak * self.level) as f32)
            .collect()
    }
}

fn sine(frequency: f64, rate: f32, seconds: f64) -> Vec<f32> {
    let step = TAU * frequency / f64::from(rate);
    let count = (seconds * f64::from(rate)) as usize;
    (0..count)
        .map(|i| (0.1 * (step * i as f64).sin()) as f32)
        .collect()
}

fn add_noise(sound: &mut [f32], level: f64, random: &mut Random) {
    for sample in sound {
        *sample += (level * random.between(-1.0, 1.0)) as f32;
    }
}

/// What is shown over time, once per millisecond.
fn listen(sound: &[f32], rate: f32) -> Vec<Option<Pitch>> {
    let mut detector = PitchDetector::new(rate);
    let step = rate / 1000.0;
    let ends = (1..).map(|i| (i as f32 * step) as usize);
    let mut start = 0;
    ends.take_while(|end| *end <= sound.len())
        .map(|end| {
            detector.push(&sound[start..end]);
            start = end;
            detector.pitch()
        })
        .collect()
}

#[test]
fn steady_tones_are_exact() {
    let mut worst = 0.0_f64;
    for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        for frequency in NOTES.into_iter().chain([25.0, 440.3, 1000.7, 1400.0]) {
            for pitch in &listen(&sine(frequency, rate, 0.6), rate)[250..] {
                let pitch = pitch.unwrap_or_else(|| panic!("lost {frequency} at {rate}"));
                worst = worst.max(cents(pitch.frequency, frequency).abs());
            }
        }
    }
    println!("worst {worst} cents");
    assert!(worst < 0.1, "{worst} cents");
}

#[test]
fn strings_are_exact_and_in_the_right_octave() {
    let mut random = Random(1);
    let mut worst = (0.0_f64, None);
    let mut slowest = (0, None);
    for round in 0..12 {
        for note in NOTES {
            let string = String {
                frequency: note * random.between(0.97, 1.03),
                stiffness: random.between(0.0, 3e-4),
                pick: random.between(0.05, 0.45),
                pickup: random.between(0.05, 0.3),
                decay: random.between(0.5, 3.0) * (200.0 / note).clamp(0.6, 1.5),
                level: random.between(0.05, 0.7),
                body: random.between(0.1, 1.0),
            };
            let mut sound = string.play(RATE, 0.8);
            add_noise(&mut sound, string.level * 0.01, &mut random);
            let heard = listen(&sound, RATE);
            let first = heard.iter().position(Option::is_some);
            let first = first.unwrap_or_else(|| panic!("missed {string:?}"));
            if note >= 80.0 && first > slowest.0 {
                slowest = (first, Some(string));
            }
            for (time, pitch) in heard.iter().enumerate().skip(first) {
                let pitch = pitch.unwrap_or_else(|| panic!("lost {string:?} at {time}"));
                let error = cents(pitch.frequency, string.frequency).abs();
                assert!(
                    error < 50.0,
                    "{error} cents at {time} ms, {round}: {string:?}"
                );
                if time > 250 && error > worst.0 {
                    worst = (error, Some(string));
                }
            }
        }
    }
    println!("worst {worst:?}\nslowest {slowest:?}");
    assert!(worst.0 < 1.0, "{worst:?}");
    assert!(slowest.0 <= 100, "{slowest:?}");
}

#[test]
fn a_dying_note_stays_steady_and_then_ends() {
    let mut random = Random(3);
    for note in NOTES {
        let string = String {
            decay: 0.8,
            ..String::new(note)
        };
        let mut sound = string.play(RATE, 7.0);
        // As much as a quiet interface: 74 dB below full scale.
        add_noise(&mut sound, 3.5e-4, &mut random);
        let heard = listen(&sound, RATE);
        let first = heard.iter().position(Option::is_some).unwrap();
        let length = heard[first..].iter().position(Option::is_none).unwrap();
        assert!(length > 2000, "{note}: {length} ms");
        assert!(
            heard[first + length..].iter().all(Option::is_none),
            "{note}"
        );
        let shown: Vec<_> = (heard[250..first + length].iter().flatten())
            .map(|pitch| cents(pitch.frequency, note))
            .collect();
        // Even at the very end, it only trembles.
        let worst = shown.iter().fold(0.0, |worst: f64, e| worst.max(e.abs()));
        assert!(worst < 4.0, "{note}: {worst} cents");
        // For the first two seconds, nothing can be seen to move.
        let jumps = shown[..1750].windows(8).map(|w| (w[7] - w[0]).abs());
        let jump = jumps.fold(0.0, f64::max);
        println!("{note}: {length} ms, worst {worst:.2}, jump {jump:.3}");
        assert!(jump < 0.3, "{note}: {jump} cents");
    }
}

#[test]
fn what_is_not_a_note_shows_nothing() {
    let mut random = Random(5);
    let mut noise = vec![0.0; 96_000];
    add_noise(&mut noise, 0.3, &mut random);
    // Rumble: noise that falls with frequency.
    let mut state = 0.0;
    let rumble = noise.iter().map(|sample| {
        state += 0.02 * (sample - state);
        state * 3.0
    });
    let chord = [82.41, 116.54, 155.56, 207.65].map(|note| String::new(note).play(RATE, 2.0));
    let chord = (0..96_000).map(|i| chord.iter().map(|string| string[i]).sum::<f32>() / 2.0);
    let hum = sine(60.0, RATE, 2.0).into_iter().map(|s| s * 0.01);
    let click = (0..96_000).map(|i| if i % 48_000 == 500 { 0.9 } else { 0.0 });
    for (name, sound) in [
        ("silence", vec![0.0; 96_000]),
        ("a constant", vec![0.4; 96_000]),
        ("broken samples", vec![f32::NAN; 96_000]),
        ("rumble", rumble.collect()),
        ("noise", noise.clone()),
        ("a chord", chord.collect()),
        ("quiet hum", hum.collect()),
        ("clicks", click.collect()),
    ] {
        let heard = listen(&sound, RATE);
        let shown = heard.iter().flatten().count();
        assert_eq!(shown, 0, "{name}: {:?}", heard.iter().flatten().next());
    }
}

#[test]
fn follows_the_tuning_peg_and_the_next_string() {
    // A semitone up in a second.
    let mut phase = 0.0;
    let glide: Vec<f32> = (0..48_000)
        .map(|i| {
            phase += TAU * 110.0 * 2.0_f64.powf(f64::from(i) / 48_000.0 / 12.0) / 48_000.0;
            (0.1 * phase.sin()) as f32
        })
        .collect();
    let heard = listen(&glide, RATE);
    for (time, pitch) in heard.iter().enumerate().skip(200) {
        let now = 110.0 * 2.0_f64.powf(time as f64 / 1000.0 / 12.0);
        let behind = -cents(pitch.unwrap().frequency, now);
        assert!((0.0..12.0).contains(&behind), "{behind} cents behind");
    }

    // The low E still rings when its octave is played.
    let mut sound = String::new(82.41).play(RATE, 1.5);
    let octave = String {
        level: 0.4,
        ..String::new(164.81)
    };
    for (sample, new) in sound[24_000..].iter_mut().zip(octave.play(RATE, 1.0)) {
        *sample = *sample * 0.1 + new;
    }
    let heard = listen(&sound, RATE);
    let changed = heard
        .iter()
        .position(|p| p.is_some_and(|p| p.frequency > 150.0));
    assert!(changed.unwrap() < 750, "{changed:?}");
    for pitch in heard.iter().flatten() {
        let errors = [82.41, 164.81].map(|note| cents(pitch.frequency, note).abs());
        assert!(errors[0].min(errors[1]) < 20.0, "{pitch:?}");
    }
}

#[test]
fn slicing_does_not_matter() {
    let sound = String::new(110.0).play(RATE, 0.4);
    let hear = |slice: usize| {
        let mut detector = PitchDetector::new(RATE);
        sound.chunks(slice).for_each(|part| detector.push(part));
        (detector.pitch(), detector.level())
    };
    assert!(hear(1).0.is_some());
    assert_eq!(hear(1), hear(480));
    assert_eq!(hear(1), hear(19_200));
}

/// `cargo test --release -p tonebench-dsp pitch -- --ignored --nocapture`
#[test]
#[ignore = "measures time"]
fn cost() {
    for rate in [48_000.0, 192_000.0] {
        let sound = String::new(41.2).play(rate, 10.0);
        let mut detector = PitchDetector::new(rate);
        let start = std::time::Instant::now();
        let mut slowest = 0.0_f64;
        for part in sound.chunks((HOP_SECONDS * rate) as usize) {
            let start = std::time::Instant::now();
            detector.push(part);
            slowest = slowest.max(start.elapsed().as_secs_f64());
        }
        let share = start.elapsed().as_secs_f64() / 10.0 * 100.0;
        let slowest = slowest * 1000.0;
        println!("{rate} Hz: {share:.2} % of one core, slowest {slowest:.3} ms");
    }
}
