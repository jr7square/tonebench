//! Metropolis: a city of towers at night, seen across the river. The clock of the
//! tallest one is the Dist knob.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "metropolis",
    source: include_str!("metropolis.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(150.0, LENGTH));
    // Along the quay.
    let places = [
        ("dist", "DIST", 0.0, 33.0, 10.5),
        ("level", "LEVEL", -57.0, 78.0, 7.8),
        ("low", "LOW", -28.5, 78.0, 7.8),
        ("middle", "MIDDLE", 0.0, 78.0, 7.8),
        ("mid_freq", "MID FREQ", 28.5, 78.0, 7.8),
        ("high", "HIGH", 57.0, 78.0, 7.8),
    ];
    let knob = |id: &str| match id {
        "dist" => KnobStyle::Anodized(rgb(0xF5BE55)),
        _ => KnobStyle::Capped(rgb(0xE9BE6A)),
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xFFEFC8))?;
    let name = (Font::Limelight, Print::Foil, rgb(0xFFD98A));
    builder.title((-20.0, 108.0), effect.name, 9.4, name);
    builder.led(39.0, 108.0, 2.2, rgb(0xFFC04A));
    builder.footswitch(57.0, 108.0, 6.3);
    let finish = Finish::MetalFlake(rgb(0x0C1428));
    Some(builder.finish_with(THICKNESS, 4.0, finish, ART))
}
