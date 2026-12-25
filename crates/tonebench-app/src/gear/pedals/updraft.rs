//! Updraft: a hot-air balloon rising into the morning. The status light is its
//! burner.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "updraft",
    source: include_str!("updraft.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(86.0, LENGTH));
    let places = [("gain", "GAIN", 0.0, 36.0, 10.5)];
    let knob = |_: &str| KnobStyle::Cream;
    knobs(&mut builder, effect, &places, knob, rgb(0xFFF3D8))?;
    let name = (Font::Shrikhand, Print::Ink, rgb(0x5A2433));
    builder.title((-11.5, 109.0), effect.name, 7.0, name);
    builder.led(0.0, 71.0, 1.7, rgb(0xFFB347));
    builder.footswitch(30.0, 107.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x8EC4DC));
    Some(builder.finish_with(THICKNESS, 9.0, finish, ART))
}
