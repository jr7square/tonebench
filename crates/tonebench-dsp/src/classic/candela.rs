//! Levelling amplifier after the Teletronix LA-2A of 1962.
//!
//! From Universal Audio's manual with the schematic (adorama.com/col/
//! productManuals/UALA2AD.pdf, read in December 2026): the signal lights a panel,
//! the panel shines on a photocell and the cell shunts the signal. The panel gets its
//! signal from behind the cell. Up to 40 dB of reduction, distortion below 0.35 %, and
//! a release that needs about 60 ms for its first half and then, depending on how
//! much light the cell has seen before, 0.5 to 5 s for the rest.
//!
//! So here the reduction in decibels has two parts of about the same size, a fast and a slow one, and a
//! third state remembers the light. Emphasis is the trimmer R37 at the back: turned
//! up, 1 nF and 220k at the panel's amplifier ignore up to 15 dB of the bass.
//!
//! Assumed, because the manual gives no numbers: that the loop's slope makes about 3:1
//! of a loud signal, the soft start of that slope, 10 ms for the attack, and that the
//! tubes' distortion is all of the second harmonic. The switch to Limit is left out,
//! and so is the noise. Left and right share one light, as two linked units do.

use super::compander::{Bend, clip};
use crate::control::Controls;
use crate::drive::knob;
use crate::one_pole::OnePole;
use crate::oversample::Frame;
use crate::{Descriptor, Effect, Kind, ParamSpec};

static PARAMS: [ParamSpec; 3] = [
    knob("reduction", "Peak Reduction", 5.0),
    knob("gain", "Gain", 2.35),
    knob("emphasis", "Emphasis", 2.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "candela",
    name: "Candela",
    kind: Kind::Compressor,
    about: "Slow, gentle levelling by a light and a photocell. Evens out picking and \
            sustains notes without being heard at work.",
    inspired_by: Some("Teletronix LA-2A (1962)"),
    params: &PARAMS,
    create: |rate| Box::new(Candela::new(rate)),
};

/// Decibels of reduction for each at the output.
const SLOPE: f32 = 2.0;
/// Decibels over which the slope sets in.
const KNEE: f32 = 12.0;
const MOST: f32 = 40.0;
/// Seconds: the first half of the release, and the range of the rest.
const FAST: f32 = 0.027;
const SLOW: [f32; 2] = [0.17, 2.2];
const ATTACK: f32 = 0.03;
/// Seconds of light until the cell has forgotten how to be quick.
const MEMORY: f32 = 4.0;
const EMPHASIS_HZ: f32 = 880.0;

fn coefficients([reduction, gain, emphasis]: [f32; 3]) -> [f32; 3] {
    [
        // Gain into the panel, as a threshold in decibels.
        4.0 - 5.2 * reduction,
        // Up to 40 dB, from silence.
        100.0 * (gain / 10.0).powi(3),
        10.0_f32.powf(-15.0 / 20.0 * emphasis / 10.0),
    ]
}

/// How much is asked for, by a level over the threshold.
fn wanted(over: f32) -> f32 {
    let over = if over < -0.5 * KNEE {
        0.0
    } else if over < 0.5 * KNEE {
        (over + 0.5 * KNEE).powi(2) / (2.0 * KNEE)
    } else {
        over
    };
    // The loop sees its own output, so all of the slope is not enough.
    (SLOPE * over).min(MOST * (1.0 + SLOPE))
}

struct Candela {
    controls: Controls<3, 3>,
    rate: f32,
    emphasis: (f32, OnePole),
    /// Mean of the light, decibels of the quick and the slow part, and how much of its memory the
    /// cell has filled.
    light: f32,
    parts: [f32; 2],
    memory: f32,
    shares: [f32; 4],
    tubes: Bend,
}

impl Candela {
    fn new(rate: f32) -> Self {
        let share = |seconds: f32| 1.0 - (-1.0 / (seconds * rate)).exp();
        Self {
            controls: Controls::new(&PARAMS, rate, coefficients),
            rate,
            emphasis: (OnePole::coefficient(EMPHASIS_HZ, rate), OnePole::default()),
            light: 0.0,
            parts: [0.0; 2],
            memory: 0.0,
            shares: [share(0.012), share(ATTACK), share(FAST), share(MEMORY)],
            tubes: Bend::fine(rate, 30.0, |x| {
                // 0.2 % at the level of a strong note.
                let y = clip(3.0)(x);
                y + 0.008 * y * y
            }),
        }
    }

    #[inline]
    fn frame(&mut self, input: Frame, [threshold, gain, bass]: [f32; 3]) -> Frame {
        let reduction = self.parts[0] + self.parts[1];
        let opened = 10.0_f32.powf(-reduction / 20.0);
        let x = input.map(|x| x * opened);

        let low = self.emphasis.1.low(self.emphasis.0, x);
        let seen = std::array::from_fn::<f32, 2, _>(|i| (x[i] - low[i] + bass * low[i]).abs());
        let [brighten, attack, fade, memorise] = self.shares;
        self.light += brighten * (seen[0].max(seen[1]) - self.light);
        // The mean of a sine is 3.9 dB below its peak.
        let level = 20.0 * (self.light + 1e-6).log10() + 3.9;
        let target = wanted(level - threshold);
        // The quick part is a little larger, as it falls to half within a moment.
        let targets = [0.55 * target, 0.45 * target];

        let [fast, slow] = &mut self.parts;
        *fast += (if targets[0] > *fast { attack } else { fade }) * (targets[0] - *fast);
        *slow += if targets[1] > *slow {
            attack * (targets[1] - *slow)
        } else {
            let seconds = SLOW[0] * (SLOW[1] / SLOW[0]).powf(self.memory);
            (targets[1] - *slow) / (seconds * self.rate)
        };
        let filled = (reduction / 10.0).min(1.0);
        self.memory += memorise * (filled - self.memory);
        self.tubes.tick(x.map(|x| x * gain))
    }
}

impl Effect for Candela {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap(coefficients);
        self.emphasis.1 = OnePole::default();
        self.light = 0.0;
        self.parts = [0.0; 2];
        self.memory = 0.0;
        self.tubes.reset();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            let values = *self.controls.tick(coefficients);
            [*l, *r] = self.frame([*l, *r], values);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::{db, effect, run, sine, tone_level};

    const RATE: f32 = 48_000.0;

    /// Reduction of a loud tone at every sample after it has fallen by 40 dB.
    fn release(seconds: f32, rate: f32) -> Vec<f32> {
        let mut fx = Candela::new(rate);
        fx.set_param(0, 5.0);
        fx.reset();
        for x in sine(1000.0, 0.5, rate, (seconds * rate) as usize) {
            fx.frame([x; 2], coefficients([5.0, 3.5, 0.0]));
        }
        (0..(8.0 * rate) as usize)
            .map(|_| {
                let before = fx.parts[0] + fx.parts[1];
                fx.frame([0.0; 2], coefficients([5.0, 3.5, 0.0]));
                before
            })
            .collect()
    }

    #[test]
    fn release_is_as_the_manual_says() {
        for rate in [44_100.0, 192_000.0] {
            let time = |curve: &[f32], share: f32| {
                let end = curve.iter().position(|x| *x < share * curve[0]);
                end.unwrap() as f32 / rate
            };
            let [short, long] = [0.1, 20.0].map(|seconds| release(seconds, rate));
            println!("{:.1} dB, {:.1} dB", short[0], long[0]);
            for curve in [&short, &long] {
                let half = time(curve, 0.5);
                println!("{half:.3} s, {:.2} s", time(curve, 0.05));
                assert!((0.04..0.08).contains(&half), "{half}");
            }
            assert!((0.4..0.9).contains(&time(&short, 0.05)));
            assert!((2.5..5.0).contains(&time(&long, 0.05)));
        }
    }

    #[test]
    fn loud_notes_are_levelled_and_soft_ones_left_alone() {
        let settings = [("reduction", 6.0), ("gain", 2.1544), ("emphasis", 0.0)];
        let level = |amplitude: f32| {
            let input = sine(500.0, amplitude, RATE, 96_000);
            let output = run(&mut *effect("candela", RATE, &settings), &input);
            db(tone_level(&output[48_000..], 500.0, RATE))
        };
        assert!((level(0.002) - db(0.002)).abs() < 0.2);
        let ratio = 12.0 / (level(0.8) - level(0.2));
        println!("{ratio:.2}:1");
        assert!((2.7..3.3).contains(&ratio), "{ratio}");
    }

    #[test]
    fn up_to_40_db_of_reduction() {
        let settings = [("reduction", 10.0), ("gain", 2.1544)];
        let output = run(
            &mut *effect("candela", RATE, &settings),
            &sine(1000.0, 1.0, RATE, 96_000),
        );
        let reduction = -db(tone_level(&output[48_000..], 1000.0, RATE));
        println!("{reduction:.1} dB");
        assert!((30.0..40.5).contains(&reduction), "{reduction}");
    }

    #[test]
    fn distortion_is_below_the_limit() {
        for hz in [100.0, 1000.0] {
            let output = run(
                &mut *effect("candela", RATE, &[]),
                &sine(hz, 0.4, RATE, 96_000),
            );
            let tail = &output[48_000..];
            let sum: f32 = (2..8)
                .map(|n| tone_level(tail, hz * n as f32, RATE).powi(2))
                .sum();
            let thd = 100.0 * sum.sqrt() / tone_level(tail, hz, RATE);
            println!("{hz} Hz: {thd:.2} %");
            assert!(thd < 0.35, "{hz} Hz: {thd} %");
        }
    }

    #[test]
    fn emphasis_spares_the_bass() {
        let reduction = |hz: f32, emphasis: f32| {
            let settings = [("emphasis", emphasis), ("gain", 2.1544)];
            let output = run(
                &mut *effect("candela", RATE, &settings),
                &sine(hz, 0.5, RATE, 96_000),
            );
            db(0.5) - db(tone_level(&output[48_000..], hz, RATE))
        };
        assert!((reduction(80.0, 0.0) - reduction(4000.0, 0.0)).abs() < 1.0);
        let spared = reduction(4000.0, 10.0) - reduction(80.0, 10.0);
        println!("{spared:.1} dB");
        assert!((7.0..12.0).contains(&spared), "{spared}");
    }
}
