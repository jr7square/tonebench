//! Fuzz: a dandelion against the evening sun, letting go of its seeds.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "fuzz",
    source: include_str!("fuzz.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(126.0, LENGTH));
    let places = [
        ("fuzz", "FUZZ", -20.0, 44.0, 16.0),
        ("bias", "BIAS", 45.0, 14.0, 7.5),
        ("body", "BODY", 50.0, 38.7, 7.5),
        ("tone", "TONE", 50.0, 63.4, 7.5),
        ("level", "LEVEL", 45.0, 88.1, 7.5),
    ];
    let knob = |id: &str| match id {
        "fuzz" => KnobStyle::Capped(rgb(0xE9B65A)),
        _ => KnobStyle::Cream,
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xFFF3D6))?;
    let name = (Font::Chango, Print::Foil, rgb(0xFFE3A3));
    builder.title((-29.0, 107.5), effect.name, 12.0, name);
    builder.led(7.0, 107.5, 2.2, rgb(0xFFC24A));
    builder.footswitch(21.5, 107.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x1D4A48));
    Some(builder.finish_with(THICKNESS, 16.0, finish, ART))
}
