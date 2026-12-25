use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "stillwater",
    source: include_str!("stillwater.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(136.0, LENGTH));
    let places = [
        ("level", "LEVEL", -53.5, 73.0, 7.0),
        ("blend", "BLEND", -32.1, 73.0, 7.0),
        ("feedback", "FEEDBACK", -10.7, 73.0, 7.0),
        ("time", "DELAY", 10.7, 73.0, 7.0),
        ("depth", "DEPTH", 32.1, 73.0, 7.0),
        ("rate", "RATE", 53.5, 73.0, 7.0),
    ];
    let style = |id: &str| match id {
        "time" => KnobStyle::Anodized(rgb(0x1FA98C)),
        _ => KnobStyle::Fluted,
    };
    knobs(&mut builder, effect, &places, style, rgb(0xDDF7EC))?;
    let title = (Font::Limelight, Print::Foil, rgb(0xCFF5E2));
    builder.title((-20.0, 106.0), effect.name, 7.6, title);
    builder.led(37.0, 107.5, 1.8, rgb(0x7CFFC4));
    builder.footswitch(53.5, 107.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x071A2B));
    Some(builder.finish_with(THICKNESS, 4.0, finish, ART))
}
