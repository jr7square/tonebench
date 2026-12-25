//! Shimmer: steps of light that climb into the night sky.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder};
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
        ("low_cut", "LOW CUT", -55.5, 89.0, 6.5),
        ("tone", "TONE", -37.0, 80.0, 6.5),
        ("decay", "DECAY", -18.5, 71.0, 6.5),
        ("modulation", "MOD", 0.0, 62.0, 6.5),
        ("fifth", "FIFTH", 18.5, 53.0, 6.5),
        ("octave", "OCTAVE", 37.0, 44.0, 6.5),
        ("mix", "MIX", 55.5, 35.0, 6.5),
    ];
    let knob = |_: &str| KnobStyle::Jewel(rgb(0xFFD98A));
    let ink = rgb(0xFFF3D6);
    knobs(&mut builder, effect, &places, knob, ink)?;
    let name = (Font::CinzelDecorative, Print::Foil, rgb(0xF7DFA2));
    builder.title((-14.0, 113.0), effect.name, 7.0, name);
    builder.led(28.0, 113.0, 2.2, rgb(0xFFD98A));
    builder.footswitch(50.0, 107.5, 6.3);
    let finish = Finish::MetalFlake(rgb(0x141A40));
    Some(builder.finish_with(THICKNESS, 9.0, finish, ART))
}
