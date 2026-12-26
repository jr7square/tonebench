//! Plate: a steel sheet on springs, with sand that shows how it rings.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "plate",
    source: include_str!("plate.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(142.0, LENGTH));
    let places = [
        ("decay", "DECAY", 0.0, 38.5, 11.0),
        ("pre_delay", "PRE", -54.0, 85.5, 6.8),
        ("low_cut", "LOW CUT", -27.0, 85.5, 6.8),
        ("tone", "TONE", 0.0, 85.5, 6.8),
        ("modulation", "MOD", 27.0, 85.5, 6.8),
        ("mix", "MIX", 54.0, 85.5, 6.8),
    ];
    let knob = |_: &str| KnobStyle::Metal;
    knobs(&mut builder, effect, &places, knob, rgb(0xE8F4F8))?;
    let name = (Font::Michroma, Print::Foil, rgb(0xE4F0F5));
    builder.title((-26.0, 111.0), effect.name, 7.0, name);
    builder.led(20.0, 111.0, 2.2, rgb(0x7FE8FF));
    builder.footswitch(46.0, 110.0, 6.3);
    let finish = Finish::BrushedMetal(rgb(0x24333A));
    Some(builder.finish_with(THICKNESS, 5.0, finish, ART))
}
