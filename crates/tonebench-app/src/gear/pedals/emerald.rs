//! Emerald: a great step-cut emerald set in banded midnight agate.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "emerald",
    source: include_str!("emerald.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(106.0, LENGTH));
    let places = [
        ("drive", "DRIVE", 0.0, 39.0, 11.5),
        ("tone", "TONE", -35.0, 98.0, 8.5),
        ("level", "LEVEL", 35.0, 98.0, 8.5),
    ];
    let knob = |_: &str| KnobStyle::Metal;
    knobs(&mut builder, effect, &places, knob, rgb(0xEAF5EE))?;
    let name = (Font::CinzelDecorative, Print::Foil, rgb(0xE9DDBB));
    builder.title((0.0, 87.0), effect.name, 6.4, name);
    builder.led(0.0, 95.6, 1.9, rgb(0x5CFFB0));
    builder.footswitch(0.0, 108.5, 6.3);
    let finish = Finish::MetalFlake(rgb(0x0C1016));
    Some(builder.finish_with(THICKNESS, 9.0, finish, ART))
}
