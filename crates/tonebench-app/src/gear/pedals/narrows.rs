//! Narrows: a suspension bridge over a strait at nightfall. The status light is
//! the beacon on one of its towers.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "narrows",
    source: include_str!("narrows.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(130.0, LENGTH));
    let places = [
        ("gain", "GAIN", -34.0, 79.0, 9.5),
        ("level", "LEVEL", 34.0, 79.0, 9.5),
    ];
    let knob = |_: &str| KnobStyle::Capped(rgb(0xB8C4D0));
    knobs(&mut builder, effect, &places, knob, rgb(0xFFE6BE))?;
    let name = (Font::Monoton, Print::Neon, rgb(0xFFB658));
    builder.title((-14.0, 109.5), effect.name, 8.0, name);
    builder.led(-34.0, 9.5, 1.6, rgb(0xFF5A44));
    builder.footswitch(50.0, 109.0, 6.3);
    let finish = Finish::MetalFlake(rgb(0x122238));
    Some(builder.finish_with(THICKNESS, 4.0, finish, ART))
}
