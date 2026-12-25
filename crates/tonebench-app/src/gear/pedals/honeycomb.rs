//! Honeycomb: a bee at work on cells full of glowing honey.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "honeycomb",
    source: include_str!("honeycomb.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(112.0, LENGTH));
    let places = [
        ("fuzz", "FUZZ", -27.0, 33.0, 15.0),
        ("volume", "VOLUME", 29.0, 68.0, 9.0),
    ];
    let knob = |_: &str| KnobStyle::Capped(rgb(0xF2B23C));
    knobs(&mut builder, effect, &places, knob, rgb(0xFFEFC8))?;
    let name = (Font::Pacifico, Print::Foil, rgb(0xFFD27A));
    builder.title((-15.0, 107.0), effect.name, 7.8, name);
    builder.led(27.5, 108.5, 2.2, rgb(0xFFB52E));
    builder.footswitch(42.0, 107.5, 6.3);
    let finish = Finish::MetalFlake(rgb(0x3A1D08));
    Some(builder.finish_with(THICKNESS, 7.0, finish, ART))
}
