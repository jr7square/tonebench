//! Tri Chorus: three ribbons that wind around each other.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder};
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
        ("rate", "RATE", -38.0, 22.0, 8.0),
        ("depth", "DEPTH", 0.0, 22.0, 8.0),
        ("shimmer", "SHIMMER", 38.0, 22.0, 8.0),
        ("tone", "TONE", -44.0, 86.0, 7.2),
        ("width", "WIDTH", -16.0, 86.0, 7.2),
        ("mix", "MIX", 12.0, 86.0, 7.2),
    ];
    let knob = |_: &str| KnobStyle::Metal;
    let ink = rgb(0xF2F0FF);
    knobs(&mut builder, effect, &places, knob, ink)?;
    let name = (Font::Audiowide, Print::Ink, rgb(0xF2F0FF));
    builder.title((-18.0, 112.0), effect.name, 6.0, name);
    builder.led(44.0, 85.0, 2.2, rgb(0x9FB4FF));
    builder.footswitch(44.0, 103.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x171C3D));
    Some(builder.finish_with(THICKNESS, 8.0, finish, ART))
}
