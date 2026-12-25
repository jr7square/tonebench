//! Polder: a windmill among tulip fields. The knob is the hub of its sails.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "polder",
    source: include_str!("polder.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(100.0, LENGTH));
    let places = [("pedal", "PEDAL", 0.0, 41.0, 9.5)];
    let cream = |_: &str| KnobStyle::Cream;
    knobs(&mut builder, effect, &places, cream, rgb(0xFFF6E0))?;
    let name = (Font::RacingSansOne, Print::Ink, rgb(0xFFF6E0));
    builder.title((-16.0, 108.0), effect.name, 10.5, name);
    builder.led(20.0, 108.0, 2.2, rgb(0xFF6A3C));
    builder.footswitch(36.0, 108.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x2B5F86));
    Some(builder.finish_with(THICKNESS, 7.0, finish, ART))
}
