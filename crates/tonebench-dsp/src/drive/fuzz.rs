//! Fuzz: a smooth high-gain diode stage slams a badly biased transistor.
//!
//! The first stage clips to diodes and rounds off the edges, for long, thick
//! sustain. The second is a common-emitter stage. With an emitter resistor its
//! current is a Wright omega function of the base voltage (from Ic = Is
//! e^((Vb - Ic Re)/Vt)), softly cut off on one side, and it saturates in the
//! same way on the other. The bias control moves its resting point towards
//! cutoff: first the wave becomes lopsided and gains even harmonics, then quiet
//! parts of the note fall below cutoff and it sputters. The tone control blends
//! a low-pass and a high-pass that leave a gap in the mids. The equations and
//! their sources are in `diode.rs`.

use std::array::from_fn;
use std::f64::consts::TAU;

use super::{DC_BLOCK_HZ, LEVEL, VOLTS, calibration, knob, sweep};
use crate::control::Controls;
use crate::diode::{conduction, diode_clip};
use crate::one_pole::OnePole;
use crate::oversample::Oversampler;
use crate::shaper::{Shaper, ShaperState};
use crate::{Descriptor, Effect, Kind, ParamSpec, db_to_gain};

static PARAMS: [ParamSpec; 5] = [
    knob("fuzz", "Fuzz", 6.5),
    knob("bias", "Bias", 3.0),
    knob("body", "Body", 6.0),
    knob("tone", "Tone", 5.5),
    LEVEL,
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "fuzz",
    name: "Fuzz",
    kind: Kind::Fuzz,
    about: "Thick fuzz that keeps notes clear. Bias goes from smooth to sputtering.",
    inspired_by: None,
    params: &PARAMS,
    create: |rate| {
        let mut fuzz = Fuzz::new(rate);
        fuzz.reset();
        Box::new(fuzz)
    },
};

const SERIES_RESISTOR: f64 = 10e3;
/// Input range of the first stage, in volts.
const RAIL: f64 = 3.5;
/// Rounds the first stage's edges before the transistor, but leaves the upper mids
/// that let notes be told apart.
const BETWEEN_HZ: f64 = 2800.0;
/// Rounds off the pickup's top end before the gain.
const INPUT_LOW_PASS_HZ: f32 = 3500.0;
const TONE_LOW_HZ: f32 = 500.0;
const TONE_HIGH_HZ: f32 = 1400.0;
/// Gain into the transistor.
const DRIVE: f64 = 3.5;
/// Softness of cutoff and saturation, relative to half the output swing.
const KNEE: f64 = 0.1;
const TRANSISTOR_RANGE: f64 = 5.0;
/// Resting point at full bias. Conduction starts at -1.
const REST: f32 = -2.0;
/// Output gain in dB that keeps loudness constant over the fuzz knob.
const MAKEUP: [f32; 6] = [11.9, 4.6, 0.4, -1.4, -2.0, -2.3];
/// The same over the bias knob, held back at the end where only loud notes
/// get through.
const BIAS_MAKEUP: [f32; 6] = [-0.8, -0.5, 0.7, 2.7, 5.5, 8.0];
/// The same over the tone knob, for playing all over the neck. A low chord on its
/// own loses level towards the bright end, and high notes gain some.
const TONE_MAKEUP: [f32; 5] = [-6.1, -3.5, -0.4, 1.8, 0.2];

struct Fuzz {
    rate: f32,
    controls: Controls<5, 6>,
    diodes: Shaper,
    diode_state: ShaperState,
    between: [f64; 2],
    between_coefficient: f64,
    transistor: Shaper,
    transistor_state: ShaperState,
    oversampler: Oversampler,
    body: OnePole,
    input: OnePole,
    input_coefficient: f32,
    tone_low: OnePole,
    tone_low_coefficient: f32,
    tone_high: OnePole,
    tone_high_coefficient: f32,
    dc: OnePole,
    dc_coefficient: f32,
}

impl Fuzz {
    fn new(rate: f32) -> Self {
        let oversampler = Oversampler::new(rate);
        let inner = f64::from(rate * oversampler.factor());
        let diodes = Shaper::new(RAIL, |x| diode_clip(x, SERIES_RESISTOR));
        let transistor = Shaper::new(TRANSISTOR_RANGE, transistor);
        Self {
            rate,
            controls: Controls::new(&PARAMS, rate, |p| coefficients(p, &transistor, rate)),
            diode_state: diodes.state(0.0),
            diodes,
            between: [0.0; 2],
            between_coefficient: 1.0 - (-TAU * BETWEEN_HZ / inner).exp(),
            transistor_state: transistor.state(0.0),
            transistor,
            oversampler,
            body: OnePole::default(),
            input: OnePole::default(),
            input_coefficient: OnePole::coefficient(INPUT_LOW_PASS_HZ, rate),
            tone_low: OnePole::default(),
            tone_low_coefficient: OnePole::coefficient(TONE_LOW_HZ, rate),
            tone_high: OnePole::default(),
            tone_high_coefficient: OnePole::coefficient(TONE_HIGH_HZ, rate),
            dc: OnePole::default(),
            dc_coefficient: OnePole::coefficient(DC_BLOCK_HZ, rate),
        }
    }
}

fn coefficients([fuzz, bias, body, tone, level]: [f32; 5], stage: &Shaper, rate: f32) -> [f32; 6] {
    let rest = REST * bias / 10.0;
    let makeup = calibration(&MAKEUP, fuzz)
        + calibration(&BIAS_MAKEUP, bias)
        + calibration(&TONE_MAKEUP, tone);
    let gain = db_to_gain(level + makeup) / VOLTS;
    [
        OnePole::coefficient(sweep(400.0, 40.0, body), rate),
        sweep(0.25, 60.0, fuzz) * VOLTS,
        rest,
        stage.value([f64::from(rest); 2])[0] as f32,
        (1.0 - tone / 10.0) * gain,
        tone / 10.0 * gain,
    ]
}

/// Output of the second stage, between about -1 and 1.
fn transistor(x: f64) -> f64 {
    1.0 - conduction(2.0 - conduction(x + 1.0, KNEE), KNEE)
}

impl Effect for Fuzz {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        let rate = self.rate;
        self.controls
            .snap(|p| coefficients(p, &self.transistor, rate));
        self.oversampler.reset();
        self.body = OnePole::default();
        self.input = OnePole::default();
        self.diode_state = self.diodes.state(0.0);
        self.between = [0.0; 2];
        // Starting anywhere but the resting point would click.
        self.transistor_state = self.transistor.state(f64::from(self.controls.current()[2]));
        self.tone_low = OnePole::default();
        self.tone_high = OnePole::default();
        self.dc = OnePole::default();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let rate = self.rate;
        for (l, r) in left.iter_mut().zip(right) {
            let &[body, gain, rest, idle, dark, bright] = self
                .controls
                .tick(|p| coefficients(p, &self.transistor, rate));
            let rest = f64::from(rest);
            let cut = self.body.high(body, [*l, *r]);
            let driven = self
                .input
                .low(self.input_coefficient, cut)
                .map(|x| x * gain);

            let clipped = self.oversampler.process(driven, |x| {
                let v = self.diodes.tick(&mut self.diode_state, x.map(f64::from));
                self.between = from_fn(|i| {
                    self.between[i] + (v[i] - self.between[i]) * self.between_coefficient
                });
                let x = self.between.map(|v| v * DRIVE + rest);
                self.transistor
                    .tick(&mut self.transistor_state, x)
                    .map(|y| y as f32 - idle)
            });

            let low = self.tone_low.low(self.tone_low_coefficient, clipped);
            let high = self.tone_high.high(self.tone_high_coefficient, clipped);
            let voiced = from_fn(|i| dark * low[i] + bright * high[i]);
            [*l, *r] = self.dc.high(self.dc_coefficient, voiced);
        }
    }
}
