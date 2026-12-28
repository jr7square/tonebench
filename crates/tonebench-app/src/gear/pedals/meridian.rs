//! Meridian: a globe of light above its projector, behind dark glass.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "meridian",
    source: include_str!("meridian.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(98.0, LENGTH));
    let places = [
        ("gain", "GAIN", 0.0, 43.0, 13.0),
        ("tone", "TONE", -33.0, 86.0, 8.0),
        ("level", "LEVEL", 33.0, 86.0, 8.0),
    ];
    let knob = |id: &str| match id {
        "gain" => KnobStyle::Anodized(rgb(0x1E7BFF)),
        _ => KnobStyle::Metal,
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xF4FBFF))?;
    let title = (Font::Michroma, Print::Foil, rgb(0xE2F2FF));
    builder.title((-14.0, 113.5), effect.name, 6.2, title);
    builder.led(19.5, 113.5, 1.7, rgb(0x4FC8FF));
    builder.footswitch(36.0, 113.5, 5.6);
    let finish = Finish::BrushedMetal(rgb(0x27364C));
    Some(builder.finish_with(THICKNESS, 6.0, finish, ART))
}
