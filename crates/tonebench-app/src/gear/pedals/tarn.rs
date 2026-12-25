//! Tarn: mountains mirrored in a still lake. The rings spread from the knob, as
//! an echo would.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "tarn",
    source: include_str!("tarn.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(96.0, LENGTH));
    let places = [("volume", "VOLUME", 0.0, 73.0, 11.5)];
    let knob = |_: &str| KnobStyle::Metal;
    knobs(&mut builder, effect, &places, knob, rgb(0xEAF3F4))?;
    let name = (Font::Michroma, Print::Foil, rgb(0xE8F2F2));
    builder.title((-19.0, 107.5), &effect.name.to_uppercase(), 8.0, name);
    builder.led(11.5, 107.5, 1.9, rgb(0x9CF0E4));
    builder.footswitch(32.0, 107.5, 6.3);
    let finish = Finish::MetalFlake(rgb(0x1C4A56));
    Some(builder.finish_with(THICKNESS, 5.0, finish, ART))
}
