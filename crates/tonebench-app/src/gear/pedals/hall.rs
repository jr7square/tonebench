//! Hall: the chandelier of a great concert hall, seen from below.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "hall",
    source: include_str!("hall.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(156.0, LENGTH));
    let places = [
        ("decay", "DECAY", 0.0, 40.0, 11.0),
        ("size", "SIZE", -65.0, 20.0, 6.6),
        ("pre_delay", "PRE", -65.0, 49.0, 6.6),
        ("low_cut", "LOW CUT", -65.0, 78.0, 6.6),
        ("tone", "TONE", 65.0, 20.0, 6.6),
        ("modulation", "MOD", 65.0, 49.0, 6.6),
        ("mix", "MIX", 65.0, 78.0, 6.6),
    ];
    let knob = |id: &str| match id {
        "decay" => KnobStyle::Metal,
        _ => KnobStyle::Anodized(rgb(0xD9A648)),
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xFFEBC6))?;
    let name = (Font::Limelight, Print::Foil, rgb(0xF6D28A));
    builder.title((0.0, 89.5), effect.name, 7.4, name);
    builder.led(-20.0, 109.0, 2.2, rgb(0xFFB454));
    builder.footswitch(0.0, 109.0, 6.3);
    let finish = Finish::MetalFlake(rgb(0x2A0A10));
    Some(builder.finish_with(THICKNESS, 5.0, finish, ART))
}
