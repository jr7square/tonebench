//! Tremolo: a chequered field with a ball swelling out of it, op art in a deco frame.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "tremolo",
    source: include_str!("tremolo.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(110.0, LENGTH));
    let places = [
        ("rate", "RATE", 0.0, 53.5, 11.0),
        ("depth", "DEPTH", -41.0, 39.0, 7.0),
        ("shape", "SHAPE", 41.0, 39.0, 7.0),
        ("harmonic", "HARMONIC", -41.0, 69.0, 7.0),
        ("spread", "SPREAD", 41.0, 69.0, 7.0),
    ];
    let knob = |id: &str| match id {
        "rate" => KnobStyle::Anodized(rgb(0xF0301A)),
        _ => KnobStyle::Cream,
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xFFF3DC))?;
    let name = (Font::Limelight, Print::Ink, rgb(0xFFF1D6));
    builder.title((0.0, 11.0), effect.name, 9.5, name);
    builder.led(0.0, 91.5, 2.0, rgb(0xFF2A14));
    builder.footswitch(0.0, 107.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x0C0B0C));
    Some(builder.finish_with(THICKNESS, 3.0, finish, ART))
}
