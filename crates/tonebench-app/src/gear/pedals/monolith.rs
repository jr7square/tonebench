//! Monolith: basalt columns that stand in the sea, with one beam of light.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "monolith",
    source: include_str!("monolith.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(104.0, LENGTH));
    let places = [
        ("distortion", "DISTORTION", -17.0, 57.0, 14.0),
        ("filter", "FILTER", 32.0, 44.0, 8.0),
        ("volume", "VOLUME", 32.0, 76.0, 8.0),
    ];
    let knob = |id: &str| match id {
        "distortion" => KnobStyle::Capped(rgb(0xD9C79A)),
        _ => KnobStyle::Metal,
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xF4EFE2))?;
    let name = (Font::Bold, Print::Foil, rgb(0xEFE3C2));
    builder.title((-17.0, 108.0), &effect.name.to_uppercase(), 6.6, name);
    builder.led(19.5, 108.0, 2.2, rgb(0xFFE3A0));
    builder.footswitch(36.5, 107.5, 6.3);
    let finish = Finish::MetalFlake(rgb(0x1C2A33));
    Some(builder.finish_with(THICKNESS, 3.0, finish, ART))
}
