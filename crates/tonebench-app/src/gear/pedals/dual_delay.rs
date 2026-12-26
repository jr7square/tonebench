//! Dual Delay: a moon and a sun over one sea, each with echoes of its own.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "dual_delay",
    source: include_str!("dual_delay.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(138.0, LENGTH));
    let places = [
        ("time", "LEFT", -34.0, 37.5, 11.0),
        ("time_right", "RIGHT", 34.0, 37.5, 11.0),
        ("feedback", "FEEDBACK", -52.0, 85.0, 6.8),
        ("tone", "TONE", -26.0, 85.0, 6.8),
        ("modulation", "MOD", 0.0, 85.0, 6.8),
        ("width", "WIDTH", 26.0, 85.0, 6.8),
        ("mix", "MIX", 52.0, 85.0, 6.8),
    ];
    let knob = |id: &str| match id {
        "time" => KnobStyle::Metal,
        "time_right" => KnobStyle::Capped(rgb(0xFFC266)),
        _ => KnobStyle::Fluted,
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xE9F6FF))?;
    let name = (Font::Audiowide, Print::Foil, rgb(0xE8F0F5));
    builder.title((-20.0, 111.0), effect.name, 6.6, name);
    builder.led(26.0, 111.0, 2.2, rgb(0x66D9FF));
    builder.footswitch(48.0, 110.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x082036));
    Some(builder.finish_with(THICKNESS, 8.0, finish, ART))
}
