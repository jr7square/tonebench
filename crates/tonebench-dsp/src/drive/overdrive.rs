//! Soft overdrive: a non-inverting op-amp with diodes in its feedback loop.
//!
//! The output is the input plus the voltage across the diodes, so the clean
//! signal always comes through and picking softly cleans up. A capacitor in
//! the gain leg keeps lows out of the clipping, and the tone filter after it
//! takes off the matching amount of treble. Together they give the mid focus.
//! Circuit analysis follows Yeh, Abel and Smith (DAFx-07), see `diode.rs`.

use super::{DC_BLOCK_HZ, LEVEL, VOLTS, calibration, knob, sweep};
use crate::control::Controls;
use crate::diode::{DiodePair, Omega, THERMAL};
use crate::one_pole::OnePole;
use crate::oversample::Oversampler;
use crate::{Descriptor, Effect, Kind, ParamSpec, db_to_gain};

static PARAMS: [ParamSpec; 4] = [
    knob("drive", "Drive", 4.5),
    knob("body", "Body", 3.0),
    knob("tone", "Tone", 5.0),
    LEVEL,
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "overdrive",
    name: "Overdrive",
    kind: Kind::Overdrive,
    about: "Warm, touch-sensitive drive with a body control. Cleans up when you play softly.",
    inspired_by: None,
    params: &PARAMS,
    create: |rate| Box::new(Overdrive::new(rate)),
};

/// Resistor from the inverting input towards ground.
const GAIN_LEG: f32 = 4.7e3;
const FEEDBACK_CAPACITOR: f64 = 51e-12;
const TONE_HZ: f32 = 720.0;
/// Output gain in dB that keeps loudness constant over the drive knob.
const MAKEUP: [f32; 6] = [-1.7, -3.2, -4.3, -4.7, -4.9, -5.0];

struct Overdrive {
    rate: f32,
    controls: Controls<4, 6>,
    omega: Omega,
    oversampler: Oversampler,
    gain_leg: OnePole,
    diodes: [f64; 2],
    tone: OnePole,
    tone_coefficient: f32,
    dc: OnePole,
    dc_coefficient: f32,
}

impl Overdrive {
    fn new(rate: f32) -> Self {
        let oversampler = Oversampler::new(rate);
        let inner = rate * oversampler.factor();
        Self {
            rate,
            controls: Controls::new(&PARAMS, rate, |p| coefficients(p, rate, inner)),
            omega: Omega::new(),
            oversampler,
            gain_leg: OnePole::default(),
            diodes: [0.0; 2],
            tone: OnePole::default(),
            tone_coefficient: OnePole::coefficient(TONE_HZ, rate),
            dc: OnePole::default(),
            dc_coefficient: OnePole::coefficient(DC_BLOCK_HZ, rate),
        }
    }
}

fn pair(drive: f32, inner: f32) -> DiodePair {
    let resistance = sweep(8e3, 500e3, drive);
    DiodePair::new(f64::from(resistance), FEEDBACK_CAPACITOR, f64::from(inner))
}

fn coefficients([drive, body, tone, level]: [f32; 4], rate: f32, inner: f32) -> [f32; 6] {
    let diodes = pair(drive, inner);
    [
        OnePole::coefficient(sweep(1100.0, 180.0, body), rate),
        diodes.scale as f32,
        diodes.offset as f32,
        diodes.leak as f32,
        sweep(0.06, 1.0, tone),
        db_to_gain(level + calibration(&MAKEUP, drive)) / VOLTS,
    ]
}

impl Effect for Overdrive {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        let (rate, inner) = (self.rate, self.rate * self.oversampler.factor());
        self.controls.snap(|p| coefficients(p, rate, inner));
        self.oversampler.reset();
        self.gain_leg = OnePole::default();
        self.diodes = [0.0; 2];
        self.tone = OnePole::default();
        self.dc = OnePole::default();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let (rate, inner) = (self.rate, self.rate * self.oversampler.factor());
        for (l, r) in left.iter_mut().zip(right) {
            let &[leg, scale, offset, leak, treble, gain] =
                self.controls.tick(|p| coefficients(p, rate, inner));
            let pair = DiodePair {
                capacitor: FEEDBACK_CAPACITOR * f64::from(inner),
                scale: f64::from(scale),
                offset: f64::from(offset),
                leak: f64::from(leak),
                thermal: THERMAL,
            };
            let input = [*l * VOLTS, *r * VOLTS];
            let current = self.gain_leg.high(leg, input).map(|v| v / GAIN_LEG);
            let clipped = self.oversampler.process(current, |current| {
                pair.tick(&self.omega, &mut self.diodes, current.map(f64::from));
                self.diodes.map(|v| v as f32)
            });
            let sum = [input[0] + clipped[0], input[1] + clipped[1]];
            let low = self.tone.low(self.tone_coefficient, sum);
            let voiced = std::array::from_fn(|i| (low[i] + treble * (sum[i] - low[i])) * gain);
            [*l, *r] = self.dc.high(self.dc_coefficient, voiced);
        }
    }
}
