//! Rotunda: the inside of a coffered dome, with the sun coming in at the top.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "rotunda",
    source: include_str!("rotunda.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(124.0, LENGTH));
    let places = [
        ("fuzz", "FUZZ", -43.0, 74.0, 10.0),
        ("volume", "VOLUME", 43.0, 74.0, 10.0),
    ];
    let knob = |_: &str| KnobStyle::Anodized(rgb(0xD9A045));
    knobs(&mut builder, effect, &places, knob, rgb(0xFFE6BC))?;
    let name = (Font::CinzelDecorative, Print::Foil, rgb(0xFFD48C));
    builder.title((-14.0, 111.5), effect.name, 7.6, name);
    builder.led(33.5, 111.5, 1.9, rgb(0xFFC765));
    builder.footswitch(48.0, 111.5, 6.3);
    let finish = Finish::BrushedMetal(rgb(0xB98748));
    Some(builder.finish_with(THICKNESS, 5.0, finish, ART))
}
