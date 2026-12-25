//! Parametric EQ: dawn over a mountain range that is a spectrum, from long low
//! swells on the left to sharp high peaks on the right.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder, LABEL_CAP};
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "eq",
    source: include_str!("eq.wgsl"),
};

const GAIN_Y: f32 = 24.5;
const FREQUENCY_Y: f32 = 52.0;

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(168.0, LENGTH));
    let places = [
        ("low_cut", "LOW CUT", -69.0, FREQUENCY_Y, 6.5),
        ("low_gain", "GAIN", -42.0, GAIN_Y, 9.0),
        ("low_freq", "FREQ", -42.0, FREQUENCY_Y, 6.5),
        ("mid_gain", "GAIN", 0.0, GAIN_Y, 9.0),
        ("mid_freq", "FREQ", -11.0, FREQUENCY_Y, 6.5),
        ("mid_q", "Q", 11.0, FREQUENCY_Y, 6.5),
        ("high_gain", "GAIN", 42.0, GAIN_Y, 9.0),
        ("high_freq", "FREQ", 42.0, FREQUENCY_Y, 6.5),
        ("high_cut", "HIGH CUT", 69.0, FREQUENCY_Y, 6.5),
    ];
    // Each band has a colour of its own.
    let [low, mid, high] = [rgb(0xE8577E), rgb(0xF2B04E), rgb(0x3FC2C9)];
    let knob = |id: &str| match id {
        "low_gain" | "low_freq" => KnobStyle::Anodized(low),
        "mid_gain" | "mid_freq" | "mid_q" => KnobStyle::Anodized(mid),
        "high_gain" | "high_freq" => KnobStyle::Anodized(high),
        _ => KnobStyle::Metal,
    };
    let ink = rgb(0xFFF3E6);
    knobs(&mut builder, effect, &places, knob, ink)?;
    for (x, name) in [(-42.0, "LOW"), (0.0, "MID"), (42.0, "HIGH")] {
        builder.label(x, 8.0, name, LABEL_CAP, ink);
    }
    let name = (Font::Orbitron, Print::Foil, rgb(0xFFE2C4));
    builder.title((-29.0, 109.0), &effect.name.to_uppercase(), 7.0, name);
    builder.led(46.0, 107.5, 2.2, rgb(0xFFB070));
    builder.footswitch(64.0, 107.5, 6.3);
    let finish = Finish::MetalFlake(rgb(0x1B1838));
    Some(builder.finish_with(THICKNESS, 5.5, finish, ART))
}
