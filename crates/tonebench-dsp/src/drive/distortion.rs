//! Hard-clipping distortion: a high-gain op-amp stage that hits its supply
//! rails, then silicon diodes to ground.
//!
//! Lows are cut before the gain, which keeps palm mutes tight, and upper mids
//! are pushed so they clip first. Rails and diodes together form one
//! memoryless curve, which `shaper.rs` applies without aliasing. The diode
//! equation and its sources are in `diode.rs`.

use std::f32::consts::FRAC_1_SQRT_2;

use super::{DC_BLOCK_HZ, LEVEL, VOLTS, calibration, knob, sweep};
use crate::control::Controls;
use crate::diode::diode_clip;
use crate::one_pole::OnePole;
use crate::oversample::Oversampler;
use crate::shaper::{Shaper, ShaperState};
use crate::{Coefficients, Descriptor, Effect, Kind, ParamSpec, Svf, Taper, db_to_gain};

static PARAMS: [ParamSpec; 5] = [
    knob("gain", "Gain", 5.0),
    ParamSpec {
        id: "tight",
        name: "Tight",
        unit: "Hz",
        min: 30.0,
        max: 400.0,
        default: 110.0,
        taper: Taper::Log,
    },
    ParamSpec {
        id: "mid",
        name: "Mid",
        unit: "dB",
        min: -15.0,
        max: 12.0,
        default: 0.0,
        taper: Taper::Linear,
    },
    knob("tone", "Tone", 5.0),
    ParamSpec {
        // A distorted sound lasts, which makes it seem louder than what went in.
        default: -4.0,
        ..LEVEL
    },
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "distortion",
    name: "Distortion",
    kind: Kind::Distortion,
    about: "Tight, saturated gain with its own mid control, for rhythm parts that need to cut.",
    inspired_by: None,
    params: &PARAMS,
    create: |rate| Box::new(Distortion::new(rate)),
};

/// Swing of an op-amp on a 9 V supply, in volts.
const RAIL: f64 = 3.5;
const SERIES_RESISTOR: f64 = 1e3;
/// Corner of the series resistor with the capacitor across the diodes.
const SHUNT_HZ: f32 = 7000.0;
const EMPHASIS_HZ: f32 = 700.0;
const TILT_HZ: f32 = 800.0;
const MID_HZ: f32 = 600.0;
/// Largest boost or cut of either end of the tone control.
const TILT_DB: f32 = 13.0;
/// Output gain in dB that keeps loudness constant over the gain knob.
const MAKEUP: [f32; 6] = [-1.3, -4.8, -6.4, -7.0, -7.2, -7.2];
/// The same over the tone knob.
const TONE_MAKEUP: [f32; 5] = [-12.1, -5.6, 0.0, -0.1, -5.8];

struct Distortion {
    rate: f32,
    controls: Controls<5, 6>,
    clipper: Shaper,
    oversampler: Oversampler,
    tight: [OnePole; 2],
    emphasis: OnePole,
    emphasis_coefficient: f32,
    clip_state: ShaperState,
    shunt: OnePole,
    shunt_coefficient: f32,
    tilt: OnePole,
    tilt_coefficient: f32,
    mid: [Svf; 2],
    mid_coefficients: Coefficients,
    dc: OnePole,
    dc_coefficient: f32,
}

impl Distortion {
    fn new(rate: f32) -> Self {
        let oversampler = Oversampler::new(rate);
        let clipper = Shaper::new(RAIL, |x| diode_clip(x, SERIES_RESISTOR));
        Self {
            rate,
            controls: Controls::new(&PARAMS, rate, |p| coefficients(p, rate)),
            clip_state: clipper.state(0.0),
            clipper,
            oversampler,
            tight: Default::default(),
            emphasis: OnePole::default(),
            emphasis_coefficient: OnePole::coefficient(EMPHASIS_HZ, rate),
            shunt: OnePole::default(),
            shunt_coefficient: OnePole::coefficient(SHUNT_HZ, rate),
            tilt: OnePole::default(),
            tilt_coefficient: OnePole::coefficient(TILT_HZ, rate),
            mid: Default::default(),
            // A gain of two, so that output minus input is a unity band-pass.
            mid_coefficients: Coefficients::bell(MID_HZ, FRAC_1_SQRT_2, 6.0206, rate),
            dc: OnePole::default(),
            dc_coefficient: OnePole::coefficient(DC_BLOCK_HZ, rate),
        }
    }
}

fn coefficients([gain, tight, mid, tone, level]: [f32; 5], rate: f32) -> [f32; 6] {
    let makeup = calibration(&MAKEUP, gain) + calibration(&TONE_MAKEUP, tone);
    let tilt = (tone / 5.0 - 1.0) * TILT_DB;
    [
        sweep(2.0, 400.0, gain) * VOLTS,
        OnePole::coefficient(tight, rate),
        db_to_gain(mid) - 1.0,
        db_to_gain(-tilt),
        db_to_gain(tilt),
        db_to_gain(level + makeup) / VOLTS,
    ]
}

impl Effect for Distortion {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        let rate = self.rate;
        self.controls.snap(|p| coefficients(p, rate));
        self.oversampler.reset();
        self.tight = Default::default();
        self.emphasis = OnePole::default();
        self.clip_state = self.clipper.state(0.0);
        self.shunt = OnePole::default();
        self.tilt = OnePole::default();
        self.mid = Default::default();
        self.dc = OnePole::default();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let rate = self.rate;
        for (l, r) in left.iter_mut().zip(right) {
            let &[gain, tight, mid, bass, treble, level] =
                self.controls.tick(|p| coefficients(p, rate));
            let [first, second] = &mut self.tight;
            let cut = second.high(tight, first.high(tight, [*l, *r]));
            let push = self.emphasis.high(self.emphasis_coefficient, cut);
            let driven = [(cut[0] + push[0]) * gain, (cut[1] + push[1]) * gain];

            let clipped = self.oversampler.process(driven, |x| {
                self.clipper
                    .tick(&mut self.clip_state, x.map(f64::from))
                    .map(|v| v as f32)
            });

            let clipped = self.shunt.low(self.shunt_coefficient, clipped);
            let low = self.tilt.low(self.tilt_coefficient, clipped);
            let voiced = std::array::from_fn(|i| {
                let tilted = bass * low[i] + treble * (clipped[i] - low[i]);
                let band = self.mid[i].tick(&self.mid_coefficients, tilted) - tilted;
                (tilted + mid * band) * level
            });
            [*l, *r] = self.dc.high(self.dc_coefficient, voiced);
        }
    }
}
