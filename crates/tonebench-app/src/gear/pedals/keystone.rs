//! Keystone: a stone bridge over a gorge in the first sun. The light sits in
//! the stone that holds the arch together.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "keystone",
    source: include_str!("keystone.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(156.0, LENGTH));
    let places = [
        ("output", "OUTPUT", -58.0, 41.0, 10.0),
        ("sensitivity", "SENSITIVITY", 58.0, 41.0, 10.0),
    ];
    let knob = |_: &str| KnobStyle::Metal;
    knobs(&mut builder, effect, &places, knob, rgb(0xFFF1D6))?;
    let name = (Font::Limelight, Print::Foil, rgb(0xFFDFA0));
    builder.title((-22.0, 110.0), &effect.name.to_uppercase(), 9.0, name);
    builder.led(0.0, 27.0, 2.4, rgb(0xFFC45A));
    builder.footswitch(58.0, 109.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x2B2A2C));
    Some(builder.finish_with(THICKNESS, 4.0, finish, ART))
}
