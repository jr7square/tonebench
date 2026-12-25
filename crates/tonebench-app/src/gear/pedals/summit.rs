//! Summit: a sharp white peak above a sea of clouds. The status light is the
//! first ray of the sun on its tip.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "summit",
    source: include_str!("summit.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(98.0, LENGTH));
    let places = [
        ("tone", "TONE", -34.0, 70.0, 8.0),
        ("dist", "DIST", 0.0, 77.0, 11.5),
        ("level", "LEVEL", 34.0, 70.0, 8.0),
    ];
    let ink = rgb(0x14233F);
    let knob = |id: &str| match id {
        "dist" => KnobStyle::Anodized(rgb(0x274B8C)),
        _ => KnobStyle::Metal,
    };
    knobs(&mut builder, effect, &places, knob, ink)?;
    let name = (Font::Michroma, Print::Ink, ink);
    builder.title((-13.0, 109.0), effect.name, 7.4, name);
    builder.led(7.0, 17.0, 1.8, rgb(0xFFD9A8));
    builder.footswitch(34.0, 107.5, 6.3);
    let finish = Finish::MetalFlake(rgb(0xD5E0EA));
    Some(builder.finish_with(THICKNESS, 8.0, finish, ART))
}
