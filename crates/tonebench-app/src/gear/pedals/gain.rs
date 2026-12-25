//! Gain: one enormous knob in the loop of a seventies rainbow.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "gain",
    source: include_str!("gain.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(94.0, LENGTH));
    let places = [("gain", "GAIN", 0.0, 47.5, 20.5)];
    let knob = |_: &str| KnobStyle::Capped(rgb(0xE08A3C));
    knobs(&mut builder, effect, &places, knob, rgb(0xFBE3B4))?;
    let name = (Font::Shrikhand, Print::Ink, rgb(0x3A140A));
    builder.title((-4.0, 107.0), effect.name, 11.0, name);
    builder.led(33.0, 91.0, 2.2, rgb(0xFF5A14));
    builder.footswitch(33.0, 107.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0xF1DDB4));
    Some(builder.finish_with(THICKNESS, 11.0, finish, ART))
}
