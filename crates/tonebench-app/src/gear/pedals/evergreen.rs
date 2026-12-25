//! Evergreen: morning sun falls through the mist between tall firs, onto a clearing
//! with ferns.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "evergreen",
    source: include_str!("evergreen.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(100.0, LENGTH));
    let places = [
        ("spectrum", "SPECTRUM", -34.0, 60.0, 8.5),
        ("drive", "DRIVE", 0.0, 66.0, 11.5),
        ("level", "LEVEL", 34.0, 60.0, 8.5),
    ];
    let knob = |id: &str| match id {
        "drive" => KnobStyle::Anodized(rgb(0xD9A441)),
        _ => KnobStyle::Fluted,
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xF6F0CF))?;
    let name = (Font::Shrikhand, Print::Foil, rgb(0xFFE7A0));
    builder.title((-13.0, 108.0), effect.name, 7.4, name);
    builder.led(20.0, 95.0, 1.9, rgb(0xC8FF6A));
    builder.footswitch(36.0, 107.5, 6.3);
    let finish = Finish::MetalFlake(rgb(0x16321F));
    Some(builder.finish_with(THICKNESS, 9.0, finish, ART))
}
