//! Skylark: a lark climbing over the meadow at sunrise, with the knob for a sun.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "skylark",
    source: include_str!("skylark.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(64.0, LENGTH));
    let places = [("boost", "BOOST", 0.0, 66.0, 10.0)];
    let knob = |_: &str| KnobStyle::Anodized(rgb(0xF2A93B));
    knobs(&mut builder, effect, &places, knob, rgb(0xFFE9C0))?;
    let name = (Font::Pacifico, Print::Ink, rgb(0xFFF0CC));
    builder.title((0.0, 90.6), effect.name, 5.6, name);
    builder.led(-15.0, 108.0, 1.8, rgb(0xFFC04A));
    builder.footswitch(0.0, 109.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x4C8AC0));
    Some(builder.finish_with(THICKNESS, 10.0, finish, ART))
}
