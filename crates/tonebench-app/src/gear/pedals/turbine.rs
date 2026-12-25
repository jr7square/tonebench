//! Turbine: the front of a jet engine, its blades turning around the Dist knob.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "turbine",
    source: include_str!("turbine.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(130.0, LENGTH));
    let places = [
        ("level", "LEVEL", -51.0, 18.0, 7.5),
        ("low", "LOW", -51.0, 73.0, 7.5),
        ("high", "HIGH", 51.0, 73.0, 7.5),
        ("dist", "DIST", 0.0, 46.0, 11.0),
    ];
    let knob = |id: &str| match id {
        "dist" => KnobStyle::Anodized(rgb(0xF2762E)),
        _ => KnobStyle::Metal,
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xF4F8FA))?;
    let name = (Font::RacingSansOne, Print::Foil, rgb(0xE8F2F8));
    builder.title((-19.0, 107.0), effect.name, 13.0, name);
    builder.led(27.0, 107.0, 2.2, rgb(0xFF7A2A));
    builder.footswitch(47.0, 107.0, 6.3);
    let finish = Finish::BrushedMetal(rgb(0x5C6C78));
    Some(builder.finish_with(THICKNESS, 5.0, finish, ART))
}
