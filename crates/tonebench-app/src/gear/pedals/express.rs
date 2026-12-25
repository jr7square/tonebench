//! Express: a steam locomotive waits head-on at dusk. The gain knob is the wheel of
//! its smokebox door, and the status light its headlamp.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "express",
    source: include_str!("express.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(150.0, LENGTH));
    let places = [
        ("gain", "GAIN", -34.0, 51.0, 12.5),
        ("bass", "BASS", 11.0, 26.0, 8.0),
        ("middle", "MIDDLE", 35.5, 26.0, 8.0),
        ("treble", "TREBLE", 60.0, 26.0, 8.0),
        ("level", "LEVEL", 60.0, 62.0, 8.0),
    ];
    let knob = |id: &str| match id {
        "gain" => KnobStyle::Anodized(rgb(0xC9963E)),
        _ => KnobStyle::Capped(rgb(0xC9963E)),
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xFFE9C4))?;
    let name = (Font::RacingSansOne, Print::Foil, rgb(0xFFD890));
    builder.title((14.0, 109.5), effect.name, 9.5, name);
    builder.led(-34.0, 27.5, 2.6, rgb(0xFFD070));
    builder.footswitch(60.0, 108.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x14202E));
    Some(builder.finish_with(THICKNESS, 5.0, finish, ART))
}
