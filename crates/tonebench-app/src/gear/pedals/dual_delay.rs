//! Dual Delay: two drops fall into one pool, each with rings of its own.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder};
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
        ("time", "LEFT", -34.0, 34.0, 11.0),
        ("time_right", "RIGHT", 34.0, 34.0, 11.0),
        ("feedback", "FEEDBACK", -52.0, 80.0, 7.0),
        ("tone", "TONE", -26.0, 80.0, 7.0),
        ("modulation", "MOD", 0.0, 80.0, 7.0),
        ("width", "WIDTH", 26.0, 80.0, 7.0),
        ("mix", "MIX", 52.0, 80.0, 7.0),
    ];
    let knob = |id: &str| match id {
        "time" | "time_right" => KnobStyle::Metal,
        _ => KnobStyle::Anodized(rgb(0x4E7FA8)),
    };
    let ink = rgb(0xE9F6FF);
    knobs(&mut builder, effect, &places, knob, ink)?;
    let name = (Font::Audiowide, Print::Foil, rgb(0xDCEBF5));
    builder.title((-20.0, 111.0), effect.name, 6.0, name);
    builder.led(26.0, 110.0, 2.2, rgb(0x66D9FF));
    builder.footswitch(50.0, 109.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x082036));
    Some(builder.finish_with(THICKNESS, 8.0, finish, ART))
}
