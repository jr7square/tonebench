//! Luna: a luna moth in front of the full moon, over a birch wood.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "luna",
    source: include_str!("luna.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(102.0, LENGTH));
    let places = [
        ("volume", "VOLUME", -34.0, 76.0, 8.5),
        ("fuzz", "FUZZ", 34.0, 76.0, 8.5),
    ];
    let knob = |_: &str| KnobStyle::Pointer(rgb(0x8CCB9E));
    knobs(&mut builder, effect, &places, knob, rgb(0xF3F7DC))?;
    let name = (Font::Pacifico, Print::Foil, rgb(0xF4EDB8));
    builder.title((-14.0, 109.5), effect.name, 8.6, name);
    builder.led(20.0, 109.5, 1.9, rgb(0xBFFFC8));
    builder.footswitch(36.0, 109.5, 6.3);
    let finish = Finish::MetalFlake(rgb(0x12283E));
    Some(builder.finish_with(THICKNESS, 9.0, finish, ART))
}
