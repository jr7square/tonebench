//! Overdrive: a mountain road at dusk, drawn by the lights of fast cars.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "overdrive",
    source: include_str!("overdrive.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(92.0, LENGTH));
    let places = [
        ("drive", "DRIVE", -21.0, 36.0, 13.0),
        ("body", "BODY", 30.0, 38.0, 7.5),
        ("tone", "TONE", -32.0, 74.0, 7.5),
        ("level", "LEVEL", 32.0, 74.0, 7.5),
    ];
    let knob = |id: &str| match id {
        "drive" => KnobStyle::Anodized(rgb(0xE8923A)),
        _ => KnobStyle::Metal,
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xF4F1EA))?;
    let name = (Font::RacingSansOne, Print::Foil, rgb(0xFFE7C4));
    builder.title((0.0, 10.5), effect.name, 9.0, name);
    builder.led(0.0, 91.0, 2.2, rgb(0xFFB03A));
    builder.footswitch(0.0, 107.5, 6.3);
    let finish = Finish::MetalFlake(rgb(0x10283A));
    Some(builder.finish_with(THICKNESS, 9.0, finish, ART))
}
