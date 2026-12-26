//! Retro Tape: the whole pedal is a cassette, and its reels are knobs.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "cassette",
    source: include_str!("cassette.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(150.0, LENGTH));
    let places = [
        ("wow", "WOW", -33.0, 49.0, 11.0),
        ("flutter", "FLUTTER", 33.0, 49.0, 11.0),
        ("warmth", "WARMTH", -49.0, 98.0, 7.0),
        ("wear", "WEAR", -25.0, 98.0, 7.0),
        ("spread", "SPREAD", -1.0, 98.0, 7.0),
        ("mix", "MIX", 23.0, 98.0, 7.0),
    ];
    let knob = |id: &str| match id {
        "wow" | "flutter" => KnobStyle::Cream,
        _ => KnobStyle::Fluted,
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xFFF2DA))?;
    let name = (Font::Shrikhand, Print::Ink, rgb(0x3A1A2A));
    builder.title((0.0, 17.0), effect.name, 7.0, name);
    builder.led(41.0, 95.0, 2.2, rgb(0xFF7A45));
    builder.footswitch(50.0, 109.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x20262F));
    Some(builder.finish_with(THICKNESS, 6.0, finish, ART))
}
