//! Digital Delay: a corridor of frames, each an exact copy of the last.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "digital",
    source: include_str!("digital.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(122.0, LENGTH));
    let places = [
        ("time", "TIME", 0.0, 44.0, 11.0),
        ("feedback", "FEEDBACK", -47.0, 19.0, 6.2),
        ("duck", "DUCK", -47.0, 47.5, 6.2),
        ("mix", "MIX", -47.0, 76.0, 6.2),
        ("low_cut", "LOW CUT", 47.0, 19.0, 6.2),
        ("tone", "TONE", 47.0, 47.5, 6.2),
        ("modulation", "MOD", 47.0, 76.0, 6.2),
    ];
    let knob = |id: &str| match id {
        "time" => KnobStyle::Metal,
        _ => KnobStyle::Fluted,
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xDDF6F4))?;
    let name = (Font::Orbitron, Print::Neon, rgb(0x5CF7E4));
    builder.title((0.0, 92.0), effect.name, 5.6, name);
    builder.led(-20.0, 109.0, 2.2, rgb(0x35E6D0));
    builder.footswitch(0.0, 109.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x0A1A22));
    Some(builder.finish_with(THICKNESS, 4.0, finish, ART))
}
