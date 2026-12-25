//! Compressor: a black hole pulls in light, space and six orbiting knobs.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "compressor",
    source: include_str!("compressor.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(112.0, LENGTH));
    // On a circle of 56 mm around the hole.
    let places = [
        ("threshold", "THRESHOLD", -30.8, 16.8, 8.8),
        ("ratio", "RATIO", -35.9, 43.9, 7.5),
        ("attack", "ATTACK", -28.0, 69.8, 7.5),
        ("release", "RELEASE", -8.8, 89.0, 7.5),
        ("makeup", "MAKEUP", 17.1, 96.9, 7.5),
        ("blend", "BLEND", 43.7, 91.8, 7.5),
    ];
    let knob = |id: &str| match id {
        "threshold" => KnobStyle::Metal,
        _ => KnobStyle::Anodized(rgb(0x6A5F7E)),
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xF1ECF4))?;
    let name = (Font::Michroma, Print::Foil, rgb(0xE9E4EE));
    builder.title((14.0, 116.5), &effect.name.to_uppercase(), 4.6, name);
    builder.led(-40.0, 90.5, 2.0, rgb(0xFF8A5C));
    builder.footswitch(-40.0, 107.5, 6.3);
    let finish = Finish::MetalFlake(rgb(0x0B0910));
    Some(builder.finish_with(THICKNESS, 3.5, finish, ART))
}
