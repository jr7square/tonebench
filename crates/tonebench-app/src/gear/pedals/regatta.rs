//! Regatta: a yacht under full sail with a second one just behind it, dressed
//! in the same colours. The status light is the lamp at the masthead.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "regatta",
    source: include_str!("regatta.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(86.0, LENGTH));
    let places = [
        ("rate", "RATE", -26.0, 27.0, 9.5),
        ("depth", "DEPTH", 26.0, 27.0, 9.5),
    ];
    let navy = rgb(0x12294D);
    let knob = |_: &str| KnobStyle::Pointer(rgb(0xF4F1E8));
    knobs(&mut builder, effect, &places, knob, navy)?;
    let name = (Font::RacingSansOne, Print::Ink, rgb(0xFFF6E2));
    builder.title((-12.0, 111.5), effect.name, 8.6, name);
    builder.led(4.1, 10.2, 1.7, rgb(0xFF5A3C));
    builder.footswitch(28.5, 107.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x174E78));
    Some(builder.finish_with(THICKNESS, 6.0, finish, ART))
}
