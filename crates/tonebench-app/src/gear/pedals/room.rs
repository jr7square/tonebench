//! Room: a wooden room with a window, a rug and an amp in the corner.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder};
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "room",
    source: include_str!("room.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(128.0, LENGTH));
    let places = [
        ("decay", "DECAY", -45.0, 68.0, 7.0),
        ("size", "SIZE", -15.0, 68.0, 7.0),
        ("pre_delay", "PRE", 15.0, 68.0, 7.0),
        ("early", "EARLY", 45.0, 68.0, 7.0),
        ("low_cut", "LOW CUT", -45.0, 92.0, 7.0),
        ("tone", "TONE", -15.0, 92.0, 7.0),
        ("mix", "MIX", 15.0, 92.0, 7.0),
    ];
    let knob = |_: &str| KnobStyle::Cream;
    let ink = rgb(0xFFEBCB);
    knobs(&mut builder, effect, &places, knob, ink)?;
    let name = (Font::Bold, Print::Ink, rgb(0xFFEBCB));
    builder.title((-22.0, 115.0), effect.name, 5.4, name);
    builder.led(20.0, 115.0, 2.2, rgb(0xFFB454));
    builder.footswitch(45.0, 100.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x3A2418));
    Some(builder.finish_with(THICKNESS, 6.0, finish, ART))
}
