//! Nimbus: the sun breaks through towers of cloud, and the big knob is the sun.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "cloud",
    source: include_str!("cloud.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(130.0, LENGTH));
    let places = [
        ("size", "BLOOM", 0.0, 36.5, 11.0),
        ("decay", "DECAY", -54.0, 73.5, 6.6),
        ("duck", "DUCK", -34.0, 82.5, 6.6),
        ("low_cut", "LOW CUT", -12.0, 86.5, 6.6),
        ("tone", "TONE", 12.0, 86.5, 6.6),
        ("modulation", "MOD", 34.0, 82.5, 6.6),
        ("mix", "MIX", 54.0, 73.5, 6.6),
    ];
    let knob = |id: &str| match id {
        "size" => KnobStyle::Capped(rgb(0xFFD27A)),
        _ => KnobStyle::Cream,
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xFFF1EA))?;
    let name = (Font::Pacifico, Print::Foil, rgb(0xFFE3C0));
    builder.title((-24.0, 110.0), effect.name, 8.6, name);
    builder.led(10.0, 111.0, 2.2, rgb(0xFFB9A0));
    builder.footswitch(42.0, 109.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x27305E));
    Some(builder.finish_with(THICKNESS, 11.0, finish, ART))
}
