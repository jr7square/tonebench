//! Digital Delay: one pulse and its exact copies, each a little lower.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder};
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "digital",
    source: include_str!("digital.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(108.0, LENGTH));
    let places = [
        ("time", "TIME", -37.5, 20.0, 7.2),
        ("feedback", "FEEDBACK", -12.5, 20.0, 7.2),
        ("duck", "DUCK", 12.5, 20.0, 7.2),
        ("mix", "MIX", 37.5, 20.0, 7.2),
        ("low_cut", "LOW CUT", -37.5, 45.0, 7.2),
        ("tone", "TONE", -12.5, 45.0, 7.2),
        ("modulation", "MOD", 12.5, 45.0, 7.2),
    ];
    let knob = |_: &str| KnobStyle::Fluted;
    let ink = rgb(0xDDF6F4);
    knobs(&mut builder, effect, &places, knob, ink)?;
    let name = (Font::Orbitron, Print::Ink, rgb(0xDDF6F4));
    builder.title((-13.0, 109.0), effect.name, 4.6, name);
    builder.led(37.5, 45.0, 2.2, rgb(0x35E6D0));
    builder.footswitch(38.0, 107.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x12242E));
    Some(builder.finish_with(THICKNESS, 4.0, finish, ART))
}
