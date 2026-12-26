//! Tri Chorus: three polished rings, each woven through the other two.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "ensemble",
    source: include_str!("ensemble.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(124.0, LENGTH));
    let places = [
        ("rate", "RATE", 0.0, 43.0, 10.5),
        ("depth", "DEPTH", -49.0, 20.0, 6.8),
        ("tone", "TONE", -49.0, 49.0, 6.8),
        ("mix", "MIX", -49.0, 78.0, 6.8),
        ("shimmer", "SHIMMER", 49.0, 20.0, 6.8),
        ("width", "WIDTH", 49.0, 49.0, 6.8),
    ];
    let knob = |id: &str| match id {
        "rate" => KnobStyle::Metal,
        _ => KnobStyle::Anodized(rgb(0x7F8CE8)),
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xF2F0FF))?;
    let name = (Font::Audiowide, Print::Foil, rgb(0xE6E4FF));
    builder.title((0.0, 93.0), effect.name, 6.6, name);
    builder.led(49.0, 80.0, 2.2, rgb(0x9FB4FF));
    builder.footswitch(0.0, 109.0, 6.3);
    let finish = Finish::MetalFlake(rgb(0x10143A));
    Some(builder.finish_with(THICKNESS, 8.0, finish, ART))
}
