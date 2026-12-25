//! The family emblem: a row of inlaid bars that pictures an effect as if it
//! were a recorded waveform.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};

use super::builder::Builder;
use super::design::seed;
use crate::scene::Finish;

const BARS: usize = 23;
const PITCH: f32 = 2.35;
const BAR: f32 = 1.15;
/// Height of the tallest bar.
const HEIGHT: f32 = 8.5;
/// Width of the whole glyph at its normal size.
pub const WIDTH: f32 = (BARS - 1) as f32 * PITCH + BAR;

/// Inlays the glyph for `id`, centred on the given point.
pub fn inlay(builder: &mut Builder, center: Vec2, scale: f32, id: &str, colors: [Vec3; 2]) {
    bars(builder, center, scale, BARS, colors, |t| level(id, t));
}

/// Inlays `count` bars whose heights follow `level` over `0.0..=1.0`.
pub fn bars(
    builder: &mut Builder,
    center: Vec2,
    scale: f32,
    count: usize,
    colors: [Vec3; 2],
    level: impl Fn(f32) -> f32,
) {
    let last = (count - 1) as f32;
    for i in 0..count {
        let height = (level(i as f32 / last) * HEIGHT).clamp(BAR, HEIGHT);
        builder.plate(
            center.x + (i as f32 - last / 2.0) * PITCH * scale,
            center.y,
            Vec2::new(BAR, height) * scale,
            BAR * scale / 2.0,
            0.0,
            Finish::PowderCoat(colors[i % 2]),
        );
    }
}

fn level(id: &str, t: f32) -> f32 {
    let bump = |center: f32, width: f32| (-((t - center) / width).powi(2)).exp();
    let wave = |cycles: f32| (cycles * PI * t).sin().abs();
    match id {
        // Growing louder.
        "gain" => 0.12 + 0.88 * t.powf(1.6),
        // Three bands.
        "eq" => 0.12 + 0.55 * bump(0.12, 0.1) + 0.85 * bump(0.5, 0.12) + 0.65 * bump(0.88, 0.1),
        // Notes, then silence.
        "gate" if t < 0.6 => 0.35 + 0.6 * wave(5.0),
        "gate" => 0.0,
        // A peak, then held level.
        "compressor" => 0.48 + 0.52 * bump(0.0, 0.09) - 0.1 * t,
        // Rounded, flattened and torn waves.
        "overdrive" => (1.8 * wave(3.0)).tanh(),
        "distortion" => (4.0 * wave(4.0)).min(0.85),
        "fuzz" => 0.25 + 0.75 * (91.7 * t).sin().abs().powf(0.6),
        // Two voices drifting apart.
        "chorus" => 0.2 + 0.75 * wave(2.5),
        // Notches.
        "phaser" => 1.0 - 0.9 * (bump(0.18, 0.06) + bump(0.5, 0.06) + bump(0.82, 0.06)),
        // A comb closing up.
        "flanger" => 0.12 + 0.85 * (PI * (1.0 + 7.0 * t * t)).sin().abs(),
        "tremolo" => 0.55 - 0.42 * (TAU * 3.0 * t).cos(),
        // A resonant peak.
        "wah" => 0.1 + 0.25 * (1.0 - t) + 0.7 * bump(0.6, 0.12),
        // Fading repeats.
        "delay" => {
            let repeat = (t * 4.0).floor().min(3.0);
            let phase = t * 4.0 - repeat;
            (1.0 - 0.24 * repeat) * (-3.5 * phase).exp()
        }
        // A long tail.
        "reverb" => bump(0.0, 0.03) + 0.85 * (-2.6 * t).exp() * bump(0.0, 1.6),
        _ => {
            let seed = seed(id);
            let cycles = 2.0 + (seed >> 8 & 3) as f32;
            0.15 + 0.5 * wave(cycles) + 0.35 * wave(cycles * 1.5 + 1.0)
        }
    }
}
