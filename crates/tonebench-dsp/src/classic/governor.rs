//! Limiting amplifier after the UREI 1176LN of 1968.
//!
//! From Universal Audio's manual with the schematic (kmraudio.com/cdn/shop/files/
//! 1176ln_manual.pdf, read in December 2026): Input drives the signal against a fixed
//! threshold. A field-effect transistor shunts it, controlled by rectifiers behind
//! it that charge a capacitor within 20 to 800 µs and let it go within 50 ms to
//! 1.1 s. Both knobs are faster the further they are turned. Ratios are 4, 8, 12 and
//! 20 to 1, a higher one raises the threshold as well, and distortion stays below
//! 0.5 % with a slow release. With a fast one it follows single waves and distorts
//! more, as here.
//!
//! In such a loop, the capacitor charges until the output's excess times the ratio
//! less one is what is taken away. That has a solution, which is used here instead of
//! a loop with a delay.
//!
//! Assumed, because the manual gives no numbers: the threshold, by how much it rises
//! with the ratio, a slight knee, and that all distortion that does not come from the
//! control is of the third harmonic. The buttons for the ratio are a knob here.
//! Left out: pressing all of them, and the noise. Left and right share one control, as
//! two linked units do.

use super::compander::{Bend, clip};
use crate::control::Controls;
use crate::drive::knob;
use crate::oversample::{Frame, Oversampler};
use crate::{Descriptor, Effect, Kind, ParamSpec, Taper};

/// A knob from 1 to 7, as on the original.
const fn seven(id: &'static str, name: &'static str, default: f32) -> ParamSpec {
    ParamSpec {
        id,
        name,
        unit: "",
        min: 1.0,
        max: 7.0,
        default,
        taper: Taper::Linear,
    }
}

static PARAMS: [ParamSpec; 5] = [
    knob("input", "Input", 4.5),
    knob("output", "Output", 4.5),
    seven("attack", "Attack", 3.0),
    seven("release", "Release", 5.0),
    ParamSpec {
        id: "ratio",
        name: "Ratio",
        unit: ":1",
        min: 4.0,
        max: 20.0,
        default: 4.0,
        taper: Taper::Log,
    },
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "governor",
    name: "Governor",
    kind: Kind::Compressor,
    about: "Lightning-fast limiter that grabs every pick stroke and gives it snap and \
            urgency. Turn up Input for more of it and take it back with Output.",
    inspired_by: Some("UREI 1176LN (1968)"),
    params: &PARAMS,
    create: |rate| Box::new(Governor::new(rate)),
};

/// Seconds with the knobs at 1 and at 7.
const ATTACK: [f32; 2] = [800e-6, 20e-6];
const RELEASE: [f32; 2] = [1.1, 0.05];
/// Decibels below full scale at 4:1, and how much higher it is at 20:1.
const THRESHOLD: [f32; 2] = [-20.0, 6.0];
const KNEE: f32 = 4.0;

/// Largest gain at Input and at Output. Assumed, 40 and 20 dB.
const GAIN: [f32; 2] = [100.0, 10.0];

/// An audio pot, which is silent at zero.
fn gain(knob: f32, most: f32) -> f32 {
    most * (knob / 10.0).powi(3)
}

fn seconds([slow, fast]: [f32; 2], knob: f32) -> f32 {
    slow * (fast / slow).powf((knob - 1.0) / 6.0)
}

fn coefficients([input, output, attack, release, ratio]: [f32; 5], rate: f32) -> [f32; 6] {
    let share = |seconds: f32| 1.0 - (-1.0 / (seconds * rate)).exp();
    [
        gain(input, GAIN[0]),
        gain(output, GAIN[1]),
        share(seconds(ATTACK, attack)),
        share(seconds(RELEASE, release)),
        THRESHOLD[0] + THRESHOLD[1] * (ratio / 4.0).log(5.0),
        1.0 - 1.0 / ratio,
    ]
}

struct Governor {
    controls: Controls<5, 6>,
    /// Of the oversampled control.
    rate: f32,
    oversampler: Oversampler,
    /// Decibels taken away.
    reduction: f32,
    amplifier: Bend,
}

impl Governor {
    fn new(rate: f32) -> Self {
        let oversampler = Oversampler::new(rate);
        let inner = rate * oversampler.factor();
        Self {
            controls: Controls::new(&PARAMS, rate, |p| coefficients(p, inner)),
            rate: inner,
            oversampler,
            reduction: 0.0,
            // 0.2 % at the level of a strong note.
            amplifier: Bend::new(rate, 100.0, |x| {
                let y = clip(3.0)(x);
                y - 0.02 * y * y * y / (1.0 + y * y)
            }),
        }
    }

    #[inline]
    fn frame(&mut self, input: Frame, values: [f32; 6]) -> Frame {
        let [drive, makeup, attack, release, threshold, slope] = values;
        let reduction = &mut self.reduction;
        let y = self.oversampler.process(input.map(|x| x * drive), |x| {
            let peak = x[0].abs().max(x[1].abs());
            // Nothing to calculate while it is quiet.
            let wanted = if peak > 0.02 {
                let over = 20.0 * peak.log10() - threshold;
                let over = if over < 0.5 * KNEE {
                    (over + 0.5 * KNEE).max(0.0).powi(2) / (2.0 * KNEE)
                } else {
                    over
                };
                slope * over
            } else {
                0.0
            };
            if wanted > *reduction {
                *reduction += attack * (wanted - *reduction);
            } else {
                *reduction -= release * *reduction;
            }
            let open = 10.0_f32.powf(-*reduction / 20.0);
            x.map(|x| x * open)
        });
        if *reduction < 1e-9 {
            *reduction = 0.0;
        }
        self.amplifier.tick(y.map(|y| y * makeup))
    }
}

impl Effect for Governor {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        let rate = self.rate;
        self.controls.snap(|p| coefficients(p, rate));
        self.oversampler.reset();
        self.reduction = 0.0;
        self.amplifier.reset();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let rate = self.rate;
        for (l, r) in left.iter_mut().zip(right) {
            let values = *self.controls.tick(|p| coefficients(p, rate));
            [*l, *r] = self.frame([*l, *r], values);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::{alias_level, db, effect, run, sine, tone_level};

    const RATE: f32 = 48_000.0;
    /// The knobs for no gain at all.
    const UNITY: f32 = 2.1544;
    const OUTPUT: f32 = 4.6416;

    #[test]
    fn ratios_are_those_of_the_buttons() {
        for ratio in [4.0, 8.0, 12.0, 20.0] {
            let settings = [
                ("input", UNITY),
                ("output", OUTPUT),
                ("ratio", ratio),
                ("release", 1.0),
            ];
            let level = |amplitude: f32| {
                let input = sine(1000.0, amplitude, RATE, 48_000);
                let output = run(&mut *effect("governor", RATE, &settings), &input);
                db(tone_level(&output[24_000..], 1000.0, RATE))
            };
            let found = 6.0206 / (level(1.0) - level(0.5));
            println!("{ratio}: {found:.2}");
            assert!((found / ratio - 1.0).abs() < 0.06, "{ratio}: {found}");
            assert!((level(0.02) - db(0.02)).abs() < 0.1);
        }
    }

    /// Times to 63 % of the way, by steps of a steady voltage inside the loop.
    #[test]
    fn attack_and_release_are_those_of_the_manual() {
        for rate in [44_100.0, 192_000.0] {
            for (knob, attack, release) in [(1.0, 800e-6, 1.1), (7.0, 20e-6, 0.05)] {
                let mut fx = Governor::new(rate);
                let values = coefficients([UNITY, OUTPUT, knob, knob, 4.0], fx.rate);
                let mut reach = |level: f32, share: f32, down: bool, most: f32| {
                    let start = fx.reduction;
                    let mut n = 0.0;
                    while n < most * rate {
                        fx.frame([level; 2], values);
                        n += 1.0;
                        let done = if down {
                            fx.reduction < start * (1.0 - share)
                        } else {
                            fx.reduction > share * 13.5
                        };
                        if done {
                            break;
                        }
                    }
                    n / rate
                };
                // 18 dB over the threshold leave 13.5 to take away.
                let up = reach(0.794, 0.632, false, 0.1);
                reach(0.794, 0.9999, false, 0.1);
                let down = reach(0.0, 0.632, true, 5.0);
                println!("{rate}, {knob}: {:.0} µs, {down:.3} s", 1e6 * up);
                // The oversampling filters take 100 µs or so themselves.
                assert!(up > 0.9 * attack && up < attack + 150e-6, "{up}");
                assert!((down / release - 1.0).abs() < 0.05, "{down}");
            }
        }
    }

    #[test]
    fn distortion_stays_below_the_limit_with_a_slow_release() {
        let thd = |release: f32| {
            let settings = [("release", release)];
            let output = run(
                &mut *effect("governor", RATE, &settings),
                &sine(100.0, 0.3, RATE, 96_000),
            );
            let tail = &output[48_000..];
            let sum: f32 = (2..10)
                .map(|n| tone_level(tail, 100.0 * n as f32, RATE).powi(2))
                .sum();
            100.0 * sum.sqrt() / tone_level(tail, 100.0, RATE)
        };
        println!("{:.2} %, {:.2} %", thd(1.0), thd(7.0));
        assert!(thd(1.0) < 0.5);
        assert!(thd(7.0) > 1.0);
    }

    #[test]
    fn aliases_stay_low() {
        let settings = [
            ("input", 7.0),
            ("attack", 7.0),
            ("release", 7.0),
            ("ratio", 20.0),
        ];
        for hz in [1245.0, 4186.0] {
            let output = run(
                &mut *effect("governor", RATE, &settings),
                &sine(hz, 1.0, RATE, 48_000),
            );
            let level = alias_level(&output, hz, RATE);
            println!("{hz} Hz: {level:.1} dB");
            assert!(level < -70.0, "{hz} Hz: {level}");
        }
    }
}
