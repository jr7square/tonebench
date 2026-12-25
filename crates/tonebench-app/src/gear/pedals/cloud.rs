//! Cloud: towers of cloud that swell in the last light.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder};
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "cloud",
    source: include_str!("cloud.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(130.0, LENGTH));
    let places = [
        ("decay", "DECAY", -48.0, 70.0, 7.5),
        ("size", "BLOOM", -16.0, 70.0, 7.5),
        ("duck", "DUCK", 16.0, 70.0, 7.5),
        ("mix", "MIX", 48.0, 70.0, 7.5),
        ("low_cut", "LOW CUT", -48.0, 94.0, 6.8),
        ("tone", "TONE", -16.0, 94.0, 6.8),
        ("modulation", "MOD", 16.0, 94.0, 6.8),
    ];
    let knob = |_: &str| KnobStyle::Cream;
    let ink = rgb(0xFFF1EA);
    knobs(&mut builder, effect, &places, knob, ink)?;
    let name = (Font::Pacifico, Print::Ink, rgb(0xFFF1EA));
    builder.title((-28.0, 115.0), effect.name, 6.2, name);
    builder.led(12.0, 115.0, 2.2, rgb(0xFFB9A0));
    builder.footswitch(48.0, 102.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x27305E));
    Some(builder.finish_with(THICKNESS, 11.0, finish, ART))
}
