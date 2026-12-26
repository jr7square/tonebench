//! Reverse Delay: looking down a spiral staircase that winds back to the light.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "reverse",
    source: include_str!("reverse.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(122.0, LENGTH));
    let places = [
        ("time", "TIME", 0.0, 46.0, 12.0),
        ("feedback", "FEEDBACK", -47.0, 20.0, 6.8),
        ("smooth", "SMOOTH", 47.0, 20.0, 6.8),
        ("tone", "TONE", -49.0, 101.0, 6.8),
        ("spread", "SPREAD", -25.0, 101.0, 6.8),
        ("mix", "MIX", -1.0, 101.0, 6.8),
    ];
    let knob = |id: &str| match id {
        "time" => KnobStyle::Metal,
        _ => KnobStyle::Capped(rgb(0xE8C48A)),
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xFFF1DA))?;
    let name = (Font::CinzelDecorative, Print::Foil, rgb(0xF6DDA8));
    builder.title((0.0, 86.0), effect.name, 6.0, name);
    builder.led(20.0, 103.0, 2.2, rgb(0xFFB65C));
    builder.footswitch(44.0, 105.5, 6.3);
    let finish = Finish::MetalFlake(rgb(0x1B1420));
    Some(builder.finish_with(THICKNESS, 7.0, finish, ART))
}
