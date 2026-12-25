//! Ping Pong: a ball that bounces from one side of the table to the other.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder};
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "ping_pong",
    source: include_str!("ping_pong.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(152.0, LENGTH));
    let places = [
        ("time", "TIME", -60.0, 83.0, 6.6),
        ("feedback", "FEEDBACK", -40.0, 83.0, 6.6),
        ("swing", "SWING", -20.0, 83.0, 6.6),
        ("width", "WIDTH", 0.0, 83.0, 6.6),
        ("tone", "TONE", 20.0, 83.0, 6.6),
        ("modulation", "MOD", 40.0, 83.0, 6.6),
        ("mix", "MIX", 60.0, 83.0, 6.6),
    ];
    let knob = |_: &str| KnobStyle::Cream;
    let ink = rgb(0xFFF6E3);
    knobs(&mut builder, effect, &places, knob, ink)?;
    let name = (Font::Shrikhand, Print::Ink, rgb(0xFFF6E3));
    builder.title((-24.0, 111.0), effect.name, 7.6, name);
    builder.led(28.0, 109.0, 2.2, rgb(0xFF9A3C));
    builder.footswitch(56.0, 108.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x0E3B4A));
    Some(builder.finish_with(THICKNESS, 7.0, finish, ART))
}
