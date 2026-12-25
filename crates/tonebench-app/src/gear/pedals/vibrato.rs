//! Vibrato: a plucked string, blurred by its own swing.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder};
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
        ("rate", "RATE", -23.0, 24.0, 10.0),
        ("depth", "DEPTH", 23.0, 24.0, 10.0),
        ("spread", "SPREAD", -30.0, 56.0, 7.0),
        ("tone", "TONE", 0.0, 56.0, 7.0),
        ("mix", "MIX", 30.0, 56.0, 7.0),
    ];
    let knob = |_: &str| KnobStyle::Capped(rgb(0xE4C27A));
    let ink = rgb(0xFFF0D0);
    knobs(&mut builder, effect, &places, knob, ink)?;
    let name = (Font::Pacifico, Print::Foil, rgb(0xF1D694));
    builder.title((-14.0, 109.0), effect.name, 8.0, name);
    builder.led(16.0, 109.0, 2.2, rgb(0xFFC861));
    builder.footswitch(34.0, 107.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x123A34));
    Some(builder.finish_with(THICKNESS, 8.0, finish, ART))
}
