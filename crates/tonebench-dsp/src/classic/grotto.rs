//! Spring reverb after Fender's separate Reverb Unit, model 6G15, of 1961.
//!
//! Schematic: thetubestore.com/fender-reverb-6g15-schematic, read in December 2026.
//! Two triodes with Dwell between them and a 6K6 drive the tank of `springs.rs`
//! through a transformer. A third triode brings the signal back, Tone takes some of
//! its treble, and Mixer is a pot between it and the dry signal, which comes from
//! a follower. As 250 pF lead to that pot, only the upper half of the reverb gets
//! through and the bass always stays dry.
//!
//! Tone is the wiper of a linear pot of 50k with 10 nF from its lower end to ground.
//! The level falls from 179 Hz on, at any setting, up to where the part of the pot
//! below the wiper stops it: 318 Hz with the knob at 10, 1.6 kHz at 2, never at 0.
//! So it is that upper corner which moves. Fully down, 4 dB are gone at 400 Hz but
//! 18 dB at 2.5 kHz, which leaves the body and takes the drip.
//!
//! What limits the drive is the core of the tank's coil. R. Elliott measured where:
//! about 250 mA for one of 8 ohms (sound-au.com/articles/reverb.htm, read in
//! December 2026). With 2.3 mA/V of a 6K6 and the 53:1 of a transformer from 22.8k to
//! 8 ohms, 2 V at the grid would be enough for that. Those two numbers are typical,
//! not from the schematic, and so are the triodes' gains. With all of them every note
//! would saturate the springs even with Dwell far down, so that soft playing drowned
//! in reverb. Four times as much leaves Dwell a range to work in.
//!
//! The tank's own sound, measured on a real one, falls with frequency, which the small
//! capacitor before Mixer makes up for.
//!
//! Assumed: how loud the tank comes back, as its data only gives an order of
//! magnitude, and that the core saturates as gently as most. Left out: distortion
//! of the triodes themselves, hum, and what happens if you kick it.

use super::analog::Analog;
use super::compander::Bend;
use super::springs::Springs;
use crate::control::Controls;
use crate::drive::{VOLTS, knob};
use crate::one_pole::OnePole;
use crate::oversample::Frame;
use crate::{Descriptor, Effect, Kind, ParamSpec};

static PARAMS: [ParamSpec; 3] = [
    knob("dwell", "Dwell", 3.0),
    knob("mixer", "Mixer", 4.0),
    knob("tone", "Tone", 6.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "grotto",
    name: "Grotto",
    kind: Kind::Reverb,
    about: "Splashy, dripping spring reverb. Dwell drives the springs harder, \
            for anything from a hint of room to a cave full of falling drops.",
    inspired_by: Some("Fender Reverb Unit 6G15 (1961)"),
    params: &PARAMS,
    create: |rate| Box::new(Grotto::new(rate)),
};

/// From the input to the grid of the 6K6: a 12AT7 with a tenth of its load tapped,
/// and one without a capacitor at its cathode.
const DRIVE: f32 = 4.2 * 22.0;
/// Volts at that grid which saturate the core.
const SATURATION: f32 = 8.0;
/// Volts at the last plate from the saturated tank.
const RETURN: f32 = 1.4;

/// 39k of the plate and a 50k pot into 10 nF.
const TONE_HZ: f32 = 179.0;
/// 250 pF into the 250k of Mixer.
const MIXER_HZ: f32 = 2546.0;

fn coefficients([dwell, mixer, tone]: [f32; 3]) -> [f32; 3] {
    [
        DRIVE / SATURATION * dwell / 10.0,
        mixer / 10.0,
        // The part of the pot that stays above the capacitor.
        tone / 10.0 * 50.0 / 89.0,
    ]
}

struct Grotto {
    controls: Controls<3, 3>,
    coupling: [Analog; 2],
    core: Bend,
    springs: Springs,
    /// Coefficient and state of Tone, then of Mixer.
    tone: (f32, OnePole),
    mixer: (f32, OnePole),
}

impl Grotto {
    fn new(rate: f32) -> Self {
        Self {
            controls: Controls::new(&PARAMS, rate, coefficients),
            coupling: [
                // 10 nF into 260k, 2 nF into 280k.
                Analog::high_pass(61.0, rate),
                Analog::high_pass(284.0, rate),
            ],
            core: Bend::fine(rate, 300.0, |x| x / (1.0 + x * x).sqrt()),
            springs: Springs::new(rate),
            tone: (OnePole::coefficient(TONE_HZ, rate), OnePole::default()),
            mixer: (OnePole::coefficient(MIXER_HZ, rate), OnePole::default()),
        }
    }

    #[inline]
    fn frame(&mut self, dry: Frame, [drive, mixer, tone]: [f32; 3]) -> Frame {
        let mut x = dry.map(|x| x * drive);
        for filter in &mut self.coupling {
            x = filter.tick(x);
        }
        let wet = self.springs.tick(self.core.tick(x));
        let low = self.tone.1.low(self.tone.0, wet);
        let wet: Frame = std::array::from_fn(|i| RETURN * (low[i] + tone * (wet[i] - low[i])));
        let across = std::array::from_fn(|i| wet[i] - dry[i]);
        let through = self.mixer.1.high(self.mixer.0, across);
        std::array::from_fn(|i| dry[i] + mixer * through[i])
    }
}

impl Effect for Grotto {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap(coefficients);
        self.coupling.iter_mut().for_each(Analog::reset);
        self.core.reset();
        self.springs.reset();
        self.tone.1 = OnePole::default();
        self.mixer.1 = OnePole::default();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            let values = *self.controls.tick(coefficients);
            [*l, *r] = self
                .frame([*l * VOLTS, *r * VOLTS], values)
                .map(|y| y / VOLTS);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::measure::{db, effect, loudness, noise, pluck, run, sine, tone_level};
    use crate::{Coefficients, Svf};

    const RATE: f32 = 48_000.0;

    /// 250 pF and 250k let the bass through even with Mixer all the way up.
    #[test]
    fn bass_stays_dry() {
        let settings = [("dwell", 0.0), ("mixer", 10.0)];
        for (hz, expected) in [(100.0, 0.0), (2546.0, -3.01)] {
            let output = run(
                &mut *effect("grotto", RATE, &settings),
                &sine(hz, 0.1, RATE, 24_000),
            );
            let level = db(tone_level(&output, hz, RATE) / 0.1);
            assert!((level - expected).abs() < 0.2, "{hz} Hz: {level}");
        }
    }

    /// Against the whole network solved node by node, from the plate to the output,
    /// with Mixer at 4: what Tone takes away from the tail, as nothing else is left.
    #[test]
    fn tone_takes_the_drip_and_leaves_the_body() {
        let mut input = noise(0.02, 2400);
        input.resize(48_000, 0.0);
        let tail = |tone: f32, hz: f32| {
            let output = run(&mut *effect("grotto", RATE, &[("tone", tone)]), &input);
            let band = [
                Coefficients::high_pass(0.9 * hz, 0.7, RATE),
                Coefficients::low_pass(1.1 * hz, 0.7, RATE),
            ];
            let mut states = [[Svf::default(); 2]; 3];
            let heard = output[9600..].iter().map(|x| {
                states
                    .iter_mut()
                    .fold(*x, |x, [a, b]| b.tick(&band[1], a.tick(&band[0], x)))
            });
            10.0 * heard.map(|x| x * x).sum::<f32>().log10()
        };
        for (hz, expected) in [
            (400.0, [2.8, 4.3]),
            (1000.0, [5.0, 10.4]),
            (2500.0, [5.8, 17.7]),
        ] {
            let full = tail(10.0, hz);
            let lost = [5.0, 0.0].map(|tone| full - tail(tone, hz));
            println!("{hz} Hz: {lost:.1?}");
            for (lost, expected) in lost.iter().zip(expected) {
                assert!((lost - expected).abs() < 1.0, "{hz} Hz: {lost}");
            }
        }
    }

    #[test]
    fn dwell_and_mixer_make_more_reverb() {
        let input = pluck(196.0, 0.3, 0.8, RATE, 96_000);
        let added = |settings: &[(&str, f32)]| {
            let mut output = run(&mut *effect("grotto", RATE, settings), &input);
            for (y, x) in output.iter_mut().zip(&input) {
                *y -= x;
            }
            loudness(&output, RATE) - loudness(&input, RATE)
        };
        let levels = [
            added(&[("mixer", 1.0)]),
            added(&[]),
            added(&[("mixer", 10.0), ("dwell", 10.0)]),
        ];
        println!("{levels:.1?}");
        assert!(levels[0] < levels[1] - 6.0 && levels[1] < levels[2] - 3.0);
        assert!((-20.0..-3.0).contains(&levels[1]));
    }
}
