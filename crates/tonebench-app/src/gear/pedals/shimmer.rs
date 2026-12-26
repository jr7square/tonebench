//! Shimmer: a great star over quiet hills.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "shimmer",
    source: include_str!("shimmer.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(140.0, LENGTH));
    let places = [
        ("octave", "OCTAVE", 0.0, 36.5, 11.0),
        ("low_cut", "LOW CUT", -57.0, 70.5, 6.6),
        ("tone", "TONE", -36.0, 80.0, 6.6),
        ("decay", "DECAY", -12.5, 86.0, 6.6),
        ("modulation", "MOD", 12.5, 86.0, 6.6),
        ("fifth", "FIFTH", 36.0, 80.0, 6.6),
        ("mix", "MIX", 57.0, 70.5, 6.6),
    ];
    let knob = |id: &str| match id {
        "octave" => KnobStyle::Metal,
        _ => KnobStyle::Jewel(rgb(0xFFD98A)),
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xFFF3D6))?;
    let name = (Font::CinzelDecorative, Print::Foil, rgb(0xF7DFA2));
    builder.title((-22.0, 111.0), effect.name, 8.0, name);
    builder.led(24.0, 111.0, 2.2, rgb(0xFFD98A));
    builder.footswitch(49.0, 109.0, 6.3);
    let finish = Finish::MetalFlake(rgb(0x141A40));
    Some(builder.finish_with(THICKNESS, 9.0, finish, ART))
}
