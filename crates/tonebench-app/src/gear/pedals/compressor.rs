//! Compressor: a plain blue box, with waves squeezed to one size by two plates.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "compressor",
    source: include_str!("compressor.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(108.0, LENGTH));
    let places = [
        ("threshold", "THRESHOLD", -34.0, 18.0, 8.0),
        ("ratio", "RATIO", 0.0, 18.0, 8.0),
        ("makeup", "MAKEUP", 34.0, 18.0, 8.0),
        ("attack", "ATTACK", -34.0, 45.0, 8.0),
        ("release", "RELEASE", 0.0, 45.0, 8.0),
        ("blend", "BLEND", 34.0, 45.0, 8.0),
    ];
    let ink = rgb(0xF5EFE0);
    knobs(&mut builder, effect, &places, |_| KnobStyle::Cream, ink)?;
    let name = (Font::Michroma, Print::Ink, ink);
    builder.title((-15.0, 108.5), effect.name, 5.4, name);
    builder.led(23.0, 108.5, 2.2, rgb(0xFFB547));
    builder.footswitch(39.0, 108.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x1F4470));
    Some(builder.finish_with(THICKNESS, 5.0, finish, ART))
}
