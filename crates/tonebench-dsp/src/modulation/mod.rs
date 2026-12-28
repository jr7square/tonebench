//! Choruses, phaser, flanger, tremolo, vibrato, rotary speaker, tape and wah.
//!
//! General references: U. Zölzer (ed.), "DAFX: Digital Audio Effects", 2nd
//! ed., 2011, chapter 2; J. Dattorro, "Effect Design, Part 2: Delay-Line
//! Modulation and Chorus", J. Audio Eng. Soc. 45(10), 1997. Each effect lists
//! what else it builds on.

mod cassette;
mod chorus;
mod delay;
mod ensemble;
mod flanger;
mod phaser;
mod rotary;
#[cfg(test)]
mod testing;
mod tremolo;
mod vibrato;
mod wah;

use crate::svf::flush;
use crate::{Descriptor, ParamSpec, Ramp, Taper};

pub(crate) static EFFECTS: &[Descriptor] = &[
    chorus::DESCRIPTOR,
    ensemble::DESCRIPTOR,
    phaser::DESCRIPTOR,
    flanger::DESCRIPTOR,
    tremolo::DESCRIPTOR,
    vibrato::DESCRIPTOR,
    rotary::DESCRIPTOR,
    cassette::DESCRIPTOR,
    wah::DESCRIPTOR,
];

/// Long enough that a jump in a delay time is a short glide, not a click.
const SMOOTHING_SECONDS: f32 = 0.05;

const fn linear(
    id: &'static str,
    name: &'static str,
    unit: &'static str,
    [min, default, max]: [f32; 3],
) -> ParamSpec {
    ParamSpec {
        id,
        name,
        unit,
        min,
        max,
        default,
        taper: Taper::Linear,
    }
}

const fn log(
    id: &'static str,
    name: &'static str,
    unit: &'static str,
    range: [f32; 3],
) -> ParamSpec {
    ParamSpec {
        taper: Taper::Log,
        ..linear(id, name, unit, range)
    }
}

/// Smoothed parameters of one effect. [`Taper::Log`] ones move at an even ratio.
#[derive(Debug)]
struct Controls<const N: usize> {
    specs: &'static [ParamSpec; N],
    ramps: [Ramp; N],
    changed: bool,
}

impl<const N: usize> Controls<N> {
    fn new(specs: &'static [ParamSpec; N], sample_rate: f32) -> Self {
        let length = (sample_rate * SMOOTHING_SECONDS) as u32;
        Self {
            specs,
            ramps: std::array::from_fn(|i| Ramp::new(specs[i].encode(specs[i].default), length)),
            changed: true,
        }
    }

    fn set(&mut self, index: usize, value: f32) {
        if let (Some(ramp), Some(spec)) = (self.ramps.get_mut(index), self.specs.get(index)) {
            ramp.set(spec.encode(value));
        }
    }

    fn snap(&mut self) {
        self.ramps.iter_mut().for_each(Ramp::snap);
        self.changed = true;
    }

    /// Advances one sample. Returns the values if they differ from last time.
    #[inline]
    fn tick(&mut self) -> Option<[f32; N]> {
        let mut changed = std::mem::take(&mut self.changed);
        for ramp in &mut self.ramps {
            if !ramp.is_settled() {
                ramp.tick();
                changed = true;
            }
        }
        changed.then(|| {
            std::array::from_fn(|i| match self.specs[i].taper {
                Taper::Linear => self.ramps[i].value(),
                Taper::Log => self.ramps[i].value().exp(),
            })
        })
    }
}

/// Dry and wet gains for a `mix` in `0.0..=1.0` that keep the level steady,
/// given the wet signal's power relative to the dry and no correlation.
fn crossfade(mix: f32, wet_power: f32) -> (f32, f32) {
    let dry = 1.0 - mix;
    let scale = (dry * dry + mix * mix * wet_power).sqrt().recip();
    (dry * scale, mix * scale)
}

/// First-order trapezoidal low-pass; subtract its output from the input for
/// the matching high-pass.
#[derive(Clone, Copy, Debug, Default)]
struct OnePole {
    state: f32,
}

impl OnePole {
    fn coefficient(hz: f32, sample_rate: f32) -> f32 {
        let g = (std::f32::consts::PI * hz / sample_rate).tan();
        g / (1.0 + g)
    }

    #[inline]
    fn low_pass(&mut self, coefficient: f32, x: f32) -> f32 {
        let v = (x - self.state) * coefficient;
        let y = v + self.state;
        self.state = flush(y + v);
        y
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::testing::{RATE, build, filter, gain_db, guitar, mono, rms_db, run, sine};
    use super::*;
    use crate::Coefficients;

    fn peak(signal: &[f32]) -> f32 {
        signal.iter().fold(0.0, |peak, x| peak.max(x.abs()))
    }

    #[test]
    fn defaults_keep_the_level_of_a_guitar() {
        let input = guitar();
        for effect in EFFECTS {
            let (left, right) = run(&mut *build(effect.id, &[]), &input);
            for side in [left, right] {
                let change = rms_db(&side) - rms_db(&input);
                assert!(change.abs() < 1.5, "{}: {change} dB", effect.id);
            }
        }
    }

    /// Most in dB by which a steady chord's level, in any octave, moves in mono. An amp
    /// evens out much of it, so little here is nothing there.
    fn movement(id: &str, settings: &[(&str, f32)]) -> f32 {
        let chord: Vec<f32> = (0..480_000)
            .map(|n| {
                let notes = [110.0, 164.8, 220.0, 277.2, 329.6];
                let partials = notes
                    .iter()
                    .flat_map(|hz| (1..12).map(move |k| hz * k as f32));
                let time = n as f64 / f64::from(RATE);
                partials
                    .map(|hz| (TAU * (f64::from(hz) * time).fract() as f32).sin() / hz)
                    .sum()
            })
            .collect();
        let mut fx = build(id, settings);
        let whole = fx.is_whole_on_the_left();
        let (left, right) = run(&mut *fx, &chord);
        let output = if whole { left } else { mono(&left, &right) };
        let mut most = 0.0_f32;
        for hz in [200.0, 400.0, 800.0, 1600.0, 3200.0] {
            let low = Coefficients::high_pass(hz * 0.707, 0.707, RATE);
            let high = Coefficients::low_pass(hz * 1.414, 0.707, RATE);
            let levels = |signal: &[f32]| -> Vec<f32> {
                let band = filter(&filter(signal, &low, 2), &high, 2);
                band[48_000..].chunks(960).map(rms_db).collect()
            };
            let (dry, wet) = (levels(&chord), levels(&output));
            let mut change: Vec<f32> = wet.iter().zip(&dry).map(|(w, d)| w - d).collect();
            change.sort_by(f32::total_cmp);
            most = most.max(change[change.len() * 19 / 20] - change[change.len() / 20]);
        }
        most
    }

    #[test]
    fn effects_are_easy_to_hear_in_mono() {
        for (id, least) in [
            ("tremolo", 12.0),
            ("chorus", 4.0),
            ("ensemble", 4.0),
            ("phaser", 6.0),
            ("flanger", 4.0),
            ("rotary", 4.0),
        ] {
            let start = movement(id, &[]);
            println!("{id}: {start:.1} dB");
            assert!(start > least, "{id}: {start} dB");
        }
        let noon = movement("tremolo", &[("depth", 50.0)]);
        assert!((9.0..14.0).contains(&noon), "{noon} dB");
    }

    #[test]
    fn mono_sum_of_defaults_has_no_hole_in_any_octave() {
        let input = guitar();
        for effect in EFFECTS {
            let (left, right) = run(&mut *build(effect.id, &[]), &input);
            let sum = mono(&left, &right);
            for hz in [100.0, 200.0, 400.0, 800.0, 1600.0, 3200.0] {
                let octave = |signal: &[f32]| {
                    let low = Coefficients::high_pass(hz * 0.707, 0.707, RATE);
                    let high = Coefficients::low_pass(hz * 1.414, 0.707, RATE);
                    rms_db(&filter(&filter(signal, &low, 2), &high, 2))
                };
                let loss = octave(&left) - octave(&sum);
                assert!(loss < 4.0, "{} loses {loss} dB at {hz} Hz", effect.id);
            }
        }
    }

    #[test]
    fn mono_input_becomes_stereo_only_where_intended() {
        let input = guitar();
        for effect in EFFECTS {
            let (left, right) = run(&mut *build(effect.id, &[]), &input);
            let side: Vec<f32> = left
                .iter()
                .zip(&right)
                .map(|(l, r)| 0.5 * (l - r))
                .collect();
            let width = rms_db(&side) - rms_db(&mono(&left, &right));
            if effect.id == "wah" {
                assert_eq!(left, right, "{}", effect.id);
            } else {
                assert!((-15.0..0.0).contains(&width), "{}: {width} dB", effect.id);
            }
        }
    }

    /// What tells a phaser and a flanger from a chorus is the ring of their peaks, as
    /// they start. Both sides of the ratio are in dB, over the middle of the response.
    #[test]
    fn phaser_and_flanger_ring_and_the_chorus_does_not() {
        let ring = |id: &str| {
            let gains: Vec<f32> = (0..60)
                .map(|i| {
                    let hz = 200.0 * (i as f32 / 14.0).exp2();
                    gain_db(&mut *build(id, &[("depth", 0.0)]), hz)
                })
                .collect();
            gains.iter().copied().fold(f32::MIN, f32::max)
        };
        let [phaser, flanger, chorus] = ["phaser", "flanger", "chorus"].map(ring);
        println!("phaser {phaser:.1}, flanger {flanger:.1}, chorus {chorus:.1} dB");
        assert!(phaser > chorus + 1.5, "{phaser} {chorus}");
        assert!(flanger > chorus + 1.5, "{flanger} {chorus}");
    }

    /// The slow speed has to swirl too, and not only pulse.
    #[test]
    fn a_slow_rotary_swirls() {
        let mut least = f32::MAX;
        for hz in [900.0, 1300.0, 1900.0, 2600.0] {
            let (left, _) = run(&mut *build("rotary", &[("rate", 0.8)]), &sine(hz, 192_000));
            let levels = left[9600..].chunks(960).map(rms_db);
            let (low, high) = levels.fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)));
            println!("{hz} Hz: {:.1} dB", high - low);
            least = least.min(high - low);
        }
        assert!(least > 9.0, "{least} dB");
    }

    /// Jumps every control between its extremes while a low note plays. Clicks
    /// and zipper noise would show up as energy far above the note.
    #[test]
    fn moving_any_control_does_not_click() {
        let note: Vec<f32> = sine(220.0, 48_000).iter().map(|x| x * 0.5).collect();
        let treble = Coefficients::high_pass(5000.0, 0.707, RATE);
        for effect in EFFECTS {
            for (i, spec) in effect.params.iter().enumerate() {
                let mut fx = build(effect.id, &[]);
                let mut output = Vec::new();
                for (step, block) in note.chunks(4801).enumerate() {
                    fx.set_param(i, if step % 2 == 0 { spec.max } else { spec.min });
                    output.extend(run(&mut *fx, block).0);
                }
                let noise = 20.0 * peak(&filter(&output, &treble, 5)[2000..]).log10();
                assert!(noise < -55.0, "{} {}: {noise} dB", effect.id, spec.id);
            }
        }
    }

    /// At every corner of the control range: bounded on a loud input, quiet
    /// afterwards, and silent when nothing ever came in.
    #[test]
    fn extremes_are_bounded_and_die_away() {
        let loud: Vec<f32> = guitar()[..24_000].iter().map(|x| x * 2.4).collect();
        let silence = vec![0.0; 96_000];
        for effect in EFFECTS {
            for corner in 0..1_usize << effect.params.len() {
                let settings: Vec<_> = effect
                    .params
                    .iter()
                    .enumerate()
                    .map(|(i, p)| (p.id, if corner >> i & 1 == 1 { p.max } else { p.min }))
                    .collect();
                let mut fx = build(effect.id, &settings);
                let (left, right) = run(&mut *fx, &silence[..64]);
                assert!(left.iter().chain(&right).all(|x| *x == 0.0));
                let (left, right) = run(&mut *fx, &loud);
                assert!(
                    peak(&left).max(peak(&right)) < 8.0,
                    "{} {settings:?}",
                    effect.id
                );
                let (left, right) = run(&mut *fx, &silence);
                let tail = peak(&left[90_000..]).max(peak(&right[90_000..]));
                assert!(tail < 1e-4, "{} {settings:?}: {tail}", effect.id);
            }
        }
    }
}
