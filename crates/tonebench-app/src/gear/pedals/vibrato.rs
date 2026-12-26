//! Vibrato: strings that shake over the soundhole of a guitar.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "vibrato",
    source: include_str!("vibrato.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(98.0, LENGTH));
    let places = [
        ("rate", "RATE", 0.0, 37.0, 11.0),
        ("depth", "DEPTH", -35.0, 81.0, 6.6),
        ("spread", "SPREAD", -12.0, 81.0, 6.6),
        ("tone", "TONE", 12.0, 81.0, 6.6),
        ("mix", "MIX", 35.0, 81.0, 6.6),
    ];
    let knob = |id: &str| match id {
        "rate" => KnobStyle::Capped(rgb(0xE4C27A)),
        _ => KnobStyle::Cream,
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xFFF0D0))?;
    let name = (Font::Pacifico, Print::Foil, rgb(0xF1D694));
    builder.title((-14.0, 109.0), effect.name, 8.0, name);
    builder.led(16.0, 109.0, 2.2, rgb(0xFFC861));
    builder.footswitch(34.0, 108.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x8A5A2C));
    Some(builder.finish_with(THICKNESS, 8.0, finish, ART))
}
