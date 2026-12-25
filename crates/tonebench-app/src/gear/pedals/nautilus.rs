//! Nautilus: a shell cut in half, in the blue light of a reef. The knob sits where its
//! spiral begins.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "nautilus",
    source: include_str!("nautilus.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(104.0, LENGTH));
    let places = [("pedal", "PEDAL", -10.0, 46.0, 10.5)];
    let pearl = |_: &str| KnobStyle::Cream;
    knobs(&mut builder, effect, &places, pearl, rgb(0xFFF4DE))?;
    let name = (Font::Pacifico, Print::Foil, rgb(0xFFE3B4));
    builder.title((-17.0, 107.0), effect.name, 10.0, name);
    builder.led(20.0, 107.0, 2.2, rgb(0xFFB06A));
    builder.footswitch(37.0, 107.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x0B3A5A));
    Some(builder.finish_with(THICKNESS, 9.0, finish, ART))
}
