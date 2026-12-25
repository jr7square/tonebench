//! Cascade: a waterfall drops between mossy cliffs with tree ferns into a clear
//! pool.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "cascade",
    source: include_str!("cascade.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(90.0, LENGTH));
    let places = [
        ("drive", "DRIVE", -29.0, 34.0, 10.0),
        ("presence", "PRESENCE", 29.0, 22.0, 7.5),
        ("level", "LEVEL", 31.0, 54.0, 7.5),
    ];
    let ink = rgb(0xF0FBF4);
    knobs(&mut builder, effect, &places, |_| KnobStyle::Metal, ink)?;
    let name = (Font::Michroma, Print::Foil, rgb(0xE8FFF6));
    builder.title((0.0, 92.5), effect.name, 6.6, name);
    builder.led(18.0, 107.5, 1.9, rgb(0x7DF5FF));
    builder.footswitch(0.0, 108.5, 6.3);
    let finish = Finish::MetalFlake(rgb(0x0F3A40));
    Some(builder.finish_with(THICKNESS, 7.0, finish, ART))
}
