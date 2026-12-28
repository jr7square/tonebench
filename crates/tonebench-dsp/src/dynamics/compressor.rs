//! Guitar compressor.
//!
//! A feed-forward design with a soft knee, smoothed in decibels: D.
//! Giannoulis, M. Massberg and J. D. Reiss, "Digital Dynamic Range Compressor
//! Design - A Tutorial and Analysis", JAES 60(6), 2012, using their decoupled
//! peak detector. On top of it a second, slower stage charges only while
//! compression is sustained. Single notes recover at the set release, while
//! held chords recover more slowly and do not pump. Both channels share one
//! gain.

use super::{approach, db, ms};
use crate::control::Controls;
use crate::{Descriptor, Effect, Kind, ParamSpec, Taper};

static PARAMS: [ParamSpec; 6] = [
    db("threshold", "Threshold", -50.0, 0.0, -32.0),
    ParamSpec {
        id: "ratio",
        name: "Ratio",
        unit: ":1",
        min: 1.0,
        max: 20.0,
        default: 4.0,
        taper: Taper::Log,
    },
    ms("attack", "Attack", 0.5, 100.0, 12.0),
    ms("release", "Release", 30.0, 1000.0, 150.0),
    db("makeup", "Make-up", 0.0, 30.0, 11.0),
    ParamSpec {
        id: "blend",
        name: "Blend",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: Taper::Linear,
    },
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "compressor",
    name: "Compressor",
    kind: Kind::Compressor,
    about: "Studio-style compression with every control within reach. Evens out picking and lets notes ring longer.",
    inspired_by: None,
    params: &PARAMS,
    create: |rate| Box::new(Compressor::new(rate)),
};

const KNEE_DB: f32 = 10.0;
/// How long compression must last before the slow release takes over.
const SUSTAIN_MS: f32 = 400.0;
/// How much slower than the set release it is.
const SUSTAINED_RELEASE: f32 = 4.0;
/// Decibels per natural-log unit of amplitude.
const DB_PER_NEPER: f32 = 20.0 / std::f32::consts::LN_10;

struct Compressor {
    rate: f32,
    controls: Controls<6, 7>,
    sustain: f32,
    /// Gain reductions in dB: instant attack, sustained, and final.
    peak: f32,
    sustained: f32,
    reduction: f32,
}

impl Compressor {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            controls: Controls::new(&PARAMS, rate, |p| coefficients(p, rate)),
            sustain: approach(SUSTAIN_MS, rate),
            peak: 0.0,
            sustained: 0.0,
            reduction: 0.0,
        }
    }
}

fn coefficients(
    [threshold, ratio, attack, release, makeup, blend]: [f32; 6],
    rate: f32,
) -> [f32; 7] {
    [
        threshold,
        1.0 - 1.0 / ratio,
        approach(attack, rate),
        approach(release, rate),
        approach(release * SUSTAINED_RELEASE, rate),
        makeup,
        blend / 100.0,
    ]
}

/// Static curve: reduction in dB for a level `over` dB above the threshold.
#[inline]
fn curve(over: f32, slope: f32) -> f32 {
    let into_knee = (over + KNEE_DB / 2.0).clamp(0.0, KNEE_DB);
    let above_knee = (over - KNEE_DB / 2.0).max(0.0);
    slope * (into_knee * into_knee / (2.0 * KNEE_DB) + above_knee)
}

impl Effect for Compressor {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        let rate = self.rate;
        self.controls.snap(|p| coefficients(p, rate));
        self.peak = 0.0;
        self.sustained = 0.0;
        self.reduction = 0.0;
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let rate = self.rate;
        for (l, r) in left.iter_mut().zip(right) {
            let &[
                threshold,
                slope,
                attack,
                release,
                slow_release,
                makeup,
                blend,
            ] = self.controls.tick(|p| coefficients(p, rate));
            let level = l.abs().max(r.abs()).max(1e-6).ln() * DB_PER_NEPER;
            let wanted = curve(level - threshold, slope);

            self.peak = settle(self.peak - self.peak * release).max(wanted);
            let speed = if self.peak > self.sustained {
                self.sustain
            } else {
                slow_release
            };
            self.sustained = settle(self.sustained + (self.peak - self.sustained) * speed);
            let target = self.peak.max(self.sustained);
            self.reduction = settle(self.reduction + (target - self.reduction) * attack);

            let wet = ((makeup - self.reduction) / DB_PER_NEPER).exp();
            let gain = 1.0 + (wet - 1.0) * blend;
            *l *= gain;
            *r *= gain;
        }
    }
}

/// Ends a decay long before it reaches slow denormals.
#[inline]
fn settle(db: f32) -> f32 {
    if db < 1e-9 { 0.0 } else { db }
}
