//! Mammoth: a woolly mammoth crossing a snowy plain at dusk.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "mammoth",
    source: include_str!("mammoth.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(166.0, LENGTH));
    // All in the open sky the animal walks towards.
    let places = [
        ("sustain", "SUSTAIN", -60.0, 21.0, 13.0),
        ("tone", "TONE", -66.0, 54.0, 7.5),
        ("volume", "VOLUME", -60.0, 81.0, 7.5),
    ];
    let knob = |id: &str| match id {
        "sustain" => KnobStyle::Capped(rgb(0xF3DDBB)),
        _ => KnobStyle::Cream,
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xFFF1E0))?;
    let name = (Font::Audiowide, Print::Foil, rgb(0xFFEBD2));
    builder.title((-14.0, 109.0), &effect.name.to_uppercase(), 9.5, name);
    builder.led(48.0, 109.0, 2.2, rgb(0xFFB27A));
    builder.footswitch(65.0, 107.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x2A2C4E));
    Some(builder.finish_with(THICKNESS, 8.0, finish, ART))
}
