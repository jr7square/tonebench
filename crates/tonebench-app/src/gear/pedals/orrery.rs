//! Orrery: brass clockwork that turns the planets around the speed knob.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "orrery",
    source: include_str!("orrery.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(140.0, LENGTH));
    // The sun.
    let places = [("rate", "SPEED", -8.0, 51.0, 15.0)];
    let knob = |_: &str| KnobStyle::Anodized(rgb(0xF0AE3C));
    knobs(&mut builder, effect, &places, knob, rgb(0xFFEBC2))?;
    let name = (Font::CinzelDecorative, Print::Foil, rgb(0xFFD98C));
    builder.title((-24.0, 110.0), effect.name, 11.0, name);
    builder.led(34.0, 110.0, 2.2, rgb(0xFFC24A));
    builder.footswitch(53.0, 110.0, 6.3);
    let finish = Finish::MetalFlake(rgb(0x0A1230));
    Some(builder.finish_with(THICKNESS, 7.0, finish, ART))
}
