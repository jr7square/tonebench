//! Comet: a great comet over fields of lavender. The status light is its head.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "comet",
    source: include_str!("comet.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(132.0, LENGTH));
    let places = [
        ("volume", "VOLUME", -47.0, 25.0, 8.5),
        ("boost", "BOOST", 45.0, 64.0, 12.0),
    ];
    let knob = |_: &str| KnobStyle::Metal;
    knobs(&mut builder, effect, &places, knob, rgb(0xFFE9CC))?;
    let name = (Font::Audiowide, Print::Foil, rgb(0xFFDDB0));
    builder.title((-22.0, 109.0), effect.name, 9.5, name);
    builder.led(-24.0, 58.5, 1.9, rgb(0xCFF4FF));
    builder.footswitch(50.0, 109.0, 6.3);
    let finish = Finish::MetalFlake(rgb(0x0E1740));
    Some(builder.finish_with(THICKNESS, 8.0, finish, ART))
}
