//! Branchline: a small steam train crosses a viaduct between autumn hills, on a
//! clear afternoon.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "branchline",
    source: include_str!("branchline.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(112.0, LENGTH));
    let places = [
        ("gain", "GAIN", -36.0, 24.0, 8.5),
        ("tone", "TONE", 0.0, 24.0, 8.5),
        ("volume", "VOLUME", 36.0, 24.0, 8.5),
    ];
    let knob = |_: &str| KnobStyle::Cream;
    knobs(&mut builder, effect, &places, knob, rgb(0xFFF3DC))?;
    let name = (Font::Pacifico, Print::Foil, rgb(0xFFE3A6));
    builder.title((-14.0, 108.0), effect.name, 7.0, name);
    builder.led(40.0, 94.5, 1.9, rgb(0xFFB85A));
    builder.footswitch(40.0, 108.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x7A3E1E));
    Some(builder.finish_with(THICKNESS, 8.0, finish, ART))
}
