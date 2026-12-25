//! Breaker: a great wave with the sun behind it, curling over the drive knob.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "breaker",
    source: include_str!("breaker.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(102.0, LENGTH));
    let places = [
        ("over_drive", "OVER DRIVE", 9.0, 47.0, 11.0),
        ("level", "LEVEL", -34.0, 83.0, 8.5),
    ];
    let knob = |_: &str| KnobStyle::Fluted;
    knobs(&mut builder, effect, &places, knob, rgb(0xF2FCFA))?;
    let name = (Font::RacingSansOne, Print::Ink, rgb(0xF4FFFC));
    builder.title((-9.0, 109.0), effect.name, 7.8, name);
    builder.led(22.5, 108.5, 1.9, rgb(0x7CF6E8));
    builder.footswitch(38.5, 108.0, 6.3);
    let finish = Finish::MetalFlake(rgb(0x0B4A5C));
    Some(builder.finish_with(THICKNESS, 11.0, finish, ART))
}
