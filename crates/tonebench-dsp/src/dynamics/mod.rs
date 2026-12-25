//! Gates and compressors.

mod compressor;
mod gate;

use crate::{Descriptor, ParamSpec, Taper};

pub(crate) static EFFECTS: &[Descriptor] = &[gate::DESCRIPTOR, compressor::DESCRIPTOR];

const fn db(id: &'static str, name: &'static str, min: f32, max: f32, default: f32) -> ParamSpec {
    ParamSpec {
        id,
        name,
        unit: "dB",
        min,
        max,
        default,
        taper: Taper::Linear,
    }
}

const fn ms(id: &'static str, name: &'static str, min: f32, max: f32, default: f32) -> ParamSpec {
    ParamSpec {
        id,
        name,
        unit: "ms",
        min,
        max,
        default,
        taper: Taper::Log,
    }
}

/// Share of the remaining distance a one-pole smoother covers per sample, for
/// a time constant (63 %) in milliseconds.
fn approach(ms: f32, rate: f32) -> f32 {
    -(-1000.0 / (ms * rate)).exp_m1()
}

#[cfg(test)]
mod tests {
    use crate::Effect;
    use crate::measure::{db, effect, noise, pluck, roughness_while_moving, run, sine};

    const RATE: f32 = 48_000.0;

    /// Gain in dB at every sample. Both channels share one gain, so a tiny
    /// constant on the right reveals it.
    fn gain(fx: &mut dyn Effect, input: &[f32]) -> Vec<f32> {
        let mut left = input.to_vec();
        let mut right = vec![1e-6; input.len()];
        fx.process(&mut left, &mut right);
        right.iter().map(|x| db(x / 1e-6)).collect()
    }

    fn ms(samples: usize) -> f32 {
        samples as f32 / RATE * 1000.0
    }

    /// A low string dying away into noise must close the gate exactly once.
    #[test]
    fn gate_follows_a_decaying_note_without_chatter() {
        let silence = 9600;
        for hz in [82.4, 196.0, 659.3] {
            let mut input = noise(0.0007, 240_000);
            for (x, note) in
                input[silence..]
                    .iter_mut()
                    .zip(pluck(hz, 0.3, 0.5, RATE, 240_000 - silence))
            {
                *x += note;
            }
            let gain = gain(&mut *effect("gate", RATE, &[]), &input);
            assert!(gain[..silence].iter().all(|g| *g < -79.0), "noise is muted");
            let opened = gain.iter().position(|g| *g > -1.0).expect("gate opens");
            assert!(
                ms(opened - silence) < 3.0,
                "{hz}: {} ms",
                ms(opened - silence)
            );
            let falls = gain[opened..].windows(2).filter(|g| g[1] < g[0] - 1e-5);
            let closing = falls.count();
            assert!(
                (ms(closing) - 180.0).abs() < 10.0,
                "{hz}: {} ms",
                ms(closing)
            );
            assert!(gain[239_999] < -79.0, "{hz}: closed at the end");

            // It lets go only once the note is near the noise.
            let start = (opened..).find(|i| gain[*i] < -1.0).expect("gate closes");
            let left = input[start..start + 1000]
                .iter()
                .fold(0.0_f32, |m, x| m.max(x.abs()));
            assert!(db(left) < -55.0, "{hz}: cut at {} dB", db(left));
        }
    }

    #[test]
    fn gate_keeps_soft_attacks() {
        let swell: Vec<f32> = sine(196.0, 0.05, RATE, 9600)
            .iter()
            .enumerate()
            .map(|(i, x)| x * (i as f32 / 4800.0).min(1.0))
            .collect();
        let output = run(&mut *effect("gate", RATE, &[]), &swell);
        let lost: f32 = swell
            .iter()
            .zip(&output)
            .map(|(a, b)| (a - b).powi(2))
            .sum();
        let total: f32 = swell.iter().map(|x| x * x).sum();
        assert!(lost / total < 1e-4, "{}", lost / total);
    }

    #[test]
    fn compressor_follows_its_static_curve() {
        for (level, expected) in [
            (-50.0, 0.0),
            // Middle of the 10 dB knee: slope * knee / 8.
            (-30.0, -0.9375),
            (-20.0, -7.5),
            (-10.0, -15.0),
        ] {
            let settings = [("threshold", -30.0), ("ratio", 4.0), ("makeup", 0.0)];
            let mut fx = effect("compressor", RATE, &settings);
            let input = sine(440.0, crate::db_to_gain(level), RATE, 96_000);
            let gain = gain(&mut *fx, &input)[95_999];
            assert!((gain - expected).abs() < 0.3, "{level} dB: {gain}");
        }
    }

    #[test]
    fn compressor_attack_and_release_take_the_set_time() {
        // Loud for `burst` milliseconds, then quiet. Returns the time constants.
        let times = |attack: f32, release: f32, burst: f32| {
            let settings = [("attack", attack), ("release", release), ("makeup", 0.0)];
            let mut fx = effect("compressor", RATE, &settings);
            let loud = (burst * RATE / 1000.0) as usize;
            let mut input = vec![0.5; loud];
            input.resize(loud + 96_000, 1e-6);
            let gain = gain(&mut *fx, &input);
            let deepest = gain[loud - 1];
            let attacked = gain.iter().position(|g| *g < deepest * 0.632);
            let released = gain[loud..].iter().position(|g| *g > deepest * 0.368);
            (
                ms(attacked.expect("attacks")),
                ms(released.expect("releases")),
            )
        };
        let (attack, release) = times(10.0, 100.0, 60.0);
        assert!((attack - 10.0).abs() < 1.0, "{attack}");
        // A short note recovers at about the set rate, a held one more slowly.
        assert!((90.0..160.0).contains(&release), "{release}");
        let (_, held) = times(10.0, 100.0, 1000.0);
        assert!((350.0..550.0).contains(&held), "{held}");
    }

    #[test]
    fn compressor_blend_at_zero_is_the_dry_signal() {
        let input = noise(0.5, 4800);
        let output = run(&mut *effect("compressor", RATE, &[("blend", 0.0)]), &input);
        assert_eq!(input, output);
    }

    #[test]
    fn moving_controls_is_smooth() {
        for id in ["gate", "compressor"] {
            let level = roughness_while_moving(id, 0.3);
            assert!(level < -60.0, "{id}: {level} dB");
        }
    }
}
