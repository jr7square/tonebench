//! Ping Pong: a match under floodlights, and the big knob is the ball.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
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
        ("time", "TIME", 0.0, 32.5, 10.8),
        ("feedback", "FEEDBACK", -60.0, 86.0, 6.6),
        ("swing", "SWING", -36.0, 86.0, 6.6),
        ("width", "WIDTH", -12.0, 86.0, 6.6),
        ("tone", "TONE", 12.0, 86.0, 6.6),
        ("modulation", "MOD", 36.0, 86.0, 6.6),
        ("mix", "MIX", 60.0, 86.0, 6.6),
    ];
    let knob = |_: &str| KnobStyle::Cream;
    knobs(&mut builder, effect, &places, knob, rgb(0xFFF6E3))?;
    let name = (Font::Shrikhand, Print::Foil, rgb(0xFFE0A8));
    builder.title((-24.0, 111.0), effect.name, 8.4, name);
    builder.led(24.0, 111.0, 2.2, rgb(0xFF9A3C));
    builder.footswitch(52.0, 110.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x0E3B4A));
    Some(builder.finish_with(THICKNESS, 7.0, finish, ART))
}
