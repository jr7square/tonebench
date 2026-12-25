//! Clipper: a tall ship under full sail, running before the evening wind.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "clipper",
    source: include_str!("clipper.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(120.0, LENGTH));
    let places = [
        ("level", "LEVEL", -38.0, 79.0, 8.5),
        ("tone", "TONE", 0.0, 79.0, 8.5),
        ("drive", "DRIVE", 38.0, 79.0, 8.5),
    ];
    let knob = |_: &str| KnobStyle::Bakelite;
    knobs(&mut builder, effect, &places, knob, rgb(0xFFE9C4))?;
    let name = (Font::CinzelDecorative, Print::Foil, rgb(0xFFDC9A));
    builder.title((-20.0, 108.5), effect.name, 8.6, name);
    builder.led(26.0, 108.5, 2.0, rgb(0xFFB04A));
    builder.footswitch(43.0, 108.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x3A2038));
    Some(builder.finish_with(THICKNESS, 6.0, finish, ART))
}
