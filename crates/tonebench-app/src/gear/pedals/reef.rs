//! Reef: a coral reef in shallow water. Every knob sits on a dome of brain coral.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "reef",
    source: include_str!("reef.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(150.0, LENGTH));
    let places = [
        ("volume", "VOLUME", -59.0, 76.0, 7.0),
        ("gate", "GATE", -29.0, 70.0, 7.0),
        ("comp", "COMP", 0.0, 76.0, 7.0),
        ("drive", "DRIVE", 29.0, 70.0, 7.0),
        ("stab", "STAB", 59.0, 76.0, 7.0),
    ];
    let knob = |_: &str| KnobStyle::Cream;
    knobs(&mut builder, effect, &places, knob, rgb(0xFFF0D2))?;
    let name = (Font::Chango, Print::Ink, rgb(0xFFE7B8));
    builder.title((-34.0, 110.0), effect.name, 9.5, name);
    builder.led(40.0, 110.0, 2.1, rgb(0xFF8F6A));
    builder.footswitch(58.0, 110.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x0F4A66));
    Some(builder.finish_with(THICKNESS, 12.0, finish, ART))
}
