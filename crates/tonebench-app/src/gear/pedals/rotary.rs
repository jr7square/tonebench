//! Rotary: a night of stars, exposed for so long that they circle above a lake.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "rotary",
    source: include_str!("rotary.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(138.0, LENGTH));
    let places = [
        ("rate", "RATE", 0.0, 43.0, 13.0),
        ("ramp", "RAMP", -55.0, 29.5, 6.6),
        ("horn", "HORN", -55.0, 56.5, 6.6),
        ("depth", "DEPTH", 55.0, 16.0, 6.6),
        ("width", "WIDTH", 55.0, 43.0, 6.6),
        ("mix", "MIX", 55.0, 70.0, 6.6),
    ];
    let knob = |id: &str| match id {
        "rate" => KnobStyle::Anodized(rgb(0x2F86D8)),
        _ => KnobStyle::Metal,
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xE4F3FF))?;
    let name = (Font::Limelight, Print::Foil, rgb(0xDDF0FF));
    builder.title((-28.0, 108.5), effect.name, 9.5, name);
    builder.led(23.0, 109.0, 2.2, rgb(0x6FD0FF));
    builder.footswitch(46.0, 107.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x071A3A));
    Some(builder.finish_with(THICKNESS, 10.0, finish, ART))
}
