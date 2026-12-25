//! Plate: a steel sheet hung in its frame, ringing.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder};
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
        ("decay", "DECAY", -55.0, 80.0, 7.0),
        ("pre_delay", "PRE", -33.0, 80.0, 7.0),
        ("low_cut", "LOW CUT", -11.0, 80.0, 7.0),
        ("tone", "TONE", 11.0, 80.0, 7.0),
        ("modulation", "MOD", 33.0, 80.0, 7.0),
        ("mix", "MIX", 55.0, 80.0, 7.0),
    ];
    let knob = |_: &str| KnobStyle::Metal;
    let ink = rgb(0xE8F0F0);
    knobs(&mut builder, effect, &places, knob, ink)?;
    let name = (Font::Michroma, Print::Ink, rgb(0xE8F0F0));
    builder.title((-32.0, 109.0), effect.name, 6.4, name);
    builder.led(18.0, 108.5, 2.2, rgb(0x7FE8FF));
    builder.footswitch(48.0, 107.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x24333A));
    Some(builder.finish_with(THICKNESS, 4.0, finish, ART))
}
