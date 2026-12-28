//! Overdrive, distortion and fuzz.
//!
//! The clipping stages work in volts and amps with real component values.

mod distortion;
mod fuzz;
mod overdrive;

use crate::{Descriptor, ParamSpec, Taper};

pub(crate) static EFFECTS: &[Descriptor] = &[
    overdrive::DESCRIPTOR,
    distortion::DESCRIPTOR,
    fuzz::DESCRIPTOR,
];

/// Volts at the pedal's input for a full-scale sample. A hot pickup peaks near
/// 1 V, and players set their interface so that this reads about -10 dB.
pub(crate) const VOLTS: f32 = 3.0;

/// Blocks DC and rumble below the guitar's range at the output.
const DC_BLOCK_HZ: f32 = 12.0;

/// An unmarked 0 to 10 knob.
pub(crate) const fn knob(id: &'static str, name: &'static str, default: f32) -> ParamSpec {
    ParamSpec {
        id,
        name,
        unit: "",
        min: 0.0,
        max: 10.0,
        default,
        taper: Taper::Linear,
    }
}

/// Output level, where 0 dB is about as loud as the bypassed signal.
const LEVEL: ParamSpec = ParamSpec {
    id: "level",
    name: "Level",
    unit: "dB",
    min: -30.0,
    max: 15.0,
    default: 0.0,
    taper: Taper::Linear,
};

/// Geometric interpolation from `low` to `high`, for `knob` in `0.0..=10.0`.
fn sweep(low: f32, high: f32, knob: f32) -> f32 {
    low * (high / low).powf(knob / 10.0)
}

/// Linear interpolation in measured decibel values at evenly spaced settings
/// of a 0 to 10 knob.
fn calibration<const N: usize>(points: &[f32; N], knob: f32) -> f32 {
    let position = knob / 10.0 * (N - 1) as f32;
    let index = (position as usize).min(N - 2);
    points[index] + (points[index + 1] - points[index]) * (position - index as f32)
}

/// Travel of a pot with a "G" taper at a 0 to 10 knob, as the tone pots of several
/// Japanese pedals have: most of its work is in the middle, and little at the ends.
pub(crate) fn g_taper(knob: f64) -> f64 {
    /// Where the knob is at each tenth of the resistance.
    const MARKS: [f64; 11] = [0.0, 2.7, 3.7, 4.1, 4.5, 4.9, 5.3, 5.7, 6.1, 7.1, 10.0];
    let index = MARKS[1..10].partition_point(|&mark| mark <= knob);
    let [from, to] = [MARKS[index], MARKS[index + 1]];
    (index as f64 + (knob - from) / (to - from)) / 10.0
}

#[cfg(test)]
mod tests {
    use crate::measure::{
        alias_level, boost, chord, db, effect, loudness, pluck, roughness_while_moving, run, sine,
        tone_level,
    };
    use crate::{Coefficients, Svf};

    /// Each effect with its drive control.
    const DRIVES: [(&str, &str); 3] = [
        ("overdrive", "drive"),
        ("distortion", "gain"),
        ("fuzz", "fuzz"),
    ];
    const RATE: f32 = 48_000.0;

    /// Level of the `n`th harmonic of 220 Hz relative to the fundamental.
    fn harmonic(id: &str, settings: &[(&str, f32)], amplitude: f32, n: u8) -> f32 {
        let input = sine(220.0, amplitude, RATE, 16_384);
        let output = run(&mut *effect(id, RATE, settings), &input);
        let level = |n: f32| tone_level(&output, 220.0 * n, RATE);
        db(level(f32::from(n)) / level(1.0))
    }

    /// Full-scale input, full drive and full treble at the top of the neck.
    #[test]
    fn aliases_are_60_db_below_the_note() {
        for rate in [44_100.0, 48_000.0] {
            for hz in [659.3, 1318.5] {
                let input = sine(hz, 1.0, rate, 40_000);
                for (id, drive) in DRIVES {
                    let mut settings = vec![(drive, 10.0), ("tone", 10.0)];
                    if id == "fuzz" {
                        settings.push(("bias", 10.0));
                    }
                    let output = run(&mut *effect(id, rate, &settings), &input);
                    let level = alias_level(&output, hz, rate);
                    assert!(level < -60.0, "{id}: {level} dB, {hz} Hz at {rate}");
                }
            }
        }
    }

    #[test]
    fn loudness_stays_put_over_the_drive_range() {
        let input = chord(0.3, RATE);
        for (id, drive) in DRIVES {
            let default = loudness(&run(&mut *effect(id, RATE, &[]), &input), RATE);
            for setting in [0.0, 1.0, 3.0, 5.0, 7.0, 10.0] {
                let mut fx = effect(id, RATE, &[(drive, setting)]);
                let change = loudness(&run(&mut *fx, &input), RATE) - default;
                assert!(change.abs() < 1.5, "{id} at {setting}: {change} dB");
            }
        }
    }

    #[test]
    fn overdrive_cleans_up_when_played_softly() {
        assert!(harmonic("overdrive", &[], 0.01, 3) < -45.0);
        assert!(harmonic("overdrive", &[], 0.3, 3) > -25.0);
    }

    /// A square wave's third and fifth harmonics are at -9.5 and -14 dB.
    #[test]
    fn distortion_approaches_a_square_wave() {
        assert!((harmonic("distortion", &[("gain", 10.0)], 0.3, 3) + 9.5).abs() < 1.5);
        assert!((harmonic("distortion", &[("gain", 10.0)], 0.3, 5) + 14.0).abs() < 1.5);
        assert!(harmonic("distortion", &[("gain", 10.0)], 0.3, 2) < -100.0);
    }

    #[test]
    fn fuzz_bias_adds_even_harmonics_then_gates_the_tail() {
        let second = |bias| harmonic("fuzz", &[("bias", bias)], 0.3, 2);
        assert!(second(6.0) > second(0.0) + 6.0);

        let note = pluck(110.0, 0.3, 0.5, RATE, 96_000);
        let tail = |bias| {
            let output = run(&mut *effect("fuzz", RATE, &[("bias", bias)]), &note);
            let end = output[86_400..].iter();
            db(end.fold(0.0_f32, |m, x| m.max(x.abs())))
        };
        assert!(tail(10.0) < tail(3.0) - 30.0);
    }

    /// The upper mids, where the ear tells notes apart, against the body of the sound,
    /// for notes in the middle of the neck.
    #[test]
    fn fuzz_is_thick_but_clear() {
        let notes: Vec<f32> = [196.0, 293.7, 392.0]
            .into_iter()
            .flat_map(|hz| pluck(hz, 0.13, 0.6, RATE, 24_000))
            .collect();
        let output = run(&mut *effect("fuzz", RATE, &[]), &notes);
        let band = |low: f32, high: f32| {
            let cuts = [
                Coefficients::high_pass(low, 0.707, RATE),
                Coefficients::low_pass(high, 0.707, RATE),
            ];
            let mut states = [Svf::default(); 2];
            let power: f32 = output
                .iter()
                .map(|x| {
                    let x = states[0].tick(&cuts[0], *x);
                    states[1].tick(&cuts[1], x).powi(2)
                })
                .sum();
            10.0 * power.log10()
        };
        let clarity = band(1200.0, 5000.0) - band(150.0, 600.0);
        assert!((-14.0..-9.0).contains(&clarity), "{clarity} dB");
    }

    #[test]
    fn fuzz_tone_changes_the_colour_more_than_the_level() {
        let default = boost("fuzz", &[]);
        for tone in [0.0, 2.5, 5.0, 7.5, 10.0] {
            let change = boost("fuzz", &[("tone", tone)]) - default;
            assert!(change.abs() < 1.5, "at {tone}: {change} dB");
        }
    }

    #[test]
    fn silence_and_dc_stay_out() {
        for (id, drive) in DRIVES {
            let settings = [(drive, 10.0), ("level", 15.0)];
            let quiet = run(&mut *effect(id, RATE, &settings), &[0.0; 4800]);
            let peak = quiet.iter().fold(0.0_f32, |m, x| m.max(x.abs()));
            assert!(peak < 1e-6, "{id}: {peak}");

            // A lopsided wave with an offset, over a whole number of cycles.
            let lopsided: Vec<f32> = sine(100.0, 0.5, RATE, 96_000)
                .iter()
                .map(|x| x.max(-0.1) + 0.1)
                .collect();
            let output = run(&mut *effect(id, RATE, &[(drive, 10.0)]), &lopsided);
            let mean = output[48_000..].iter().sum::<f32>() / 48_000.0;
            assert!(mean.abs() < 1e-3, "{id}: {mean}");
        }
    }

    /// Played softly, so that the drives themselves add no treble.
    #[test]
    fn moving_controls_is_smooth() {
        for (id, _) in DRIVES {
            let level = roughness_while_moving(id, 3e-4);
            assert!(level < -80.0, "{id}: {level} dB");
        }
    }
}
