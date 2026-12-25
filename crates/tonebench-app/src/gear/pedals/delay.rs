//! Tape Echo: a neon sun that sets again and again, further away each time.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "delay",
    source: include_str!("delay.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(150.0, LENGTH));
    let places = [
        // One in each sun.
        ("time", "TIME", -38.0, 36.0, 14.5),
        ("feedback", "FEEDBACK", 3.8, 38.7, 8.6),
        ("mix", "MIX", 30.5, 40.4, 6.6),
        ("tone", "TONE", 4.0, 99.0, 7.0),
        ("modulation", "MOD", 31.0, 99.0, 7.0),
        ("spread", "SPREAD", 58.0, 99.0, 7.0),
    ];
    let knob = |_: &str| KnobStyle::Fluted;
    knobs(&mut builder, effect, &places, knob, rgb(0xFFE3F4))?;
    let name = (Font::Monoton, Print::Neon, rgb(0xFF58C0));
    builder.title((0.0, 79.3), effect.name, 10.4, name);
    builder.led(-22.0, 105.0, 2.2, rgb(0x2FE6FF));
    builder.footswitch(-48.0, 105.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x0B0618));
    Some(builder.finish_with(THICKNESS, 3.5, finish, ART))
}
