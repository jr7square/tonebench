//! Distortion: a storm at sea, with lightning striking the big knob.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "distortion",
    source: include_str!("distortion.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(110.0, LENGTH));
    let places = [
        ("gain", "GAIN", 14.0, 45.0, 14.0),
        ("tight", "TIGHT", -41.0, 82.0, 7.5),
        ("mid", "MID", -14.0, 82.0, 7.5),
        ("tone", "TONE", 14.0, 82.0, 7.5),
        ("level", "LEVEL", 41.0, 82.0, 7.5),
    ];
    let knob = |id: &str| match id {
        "gain" => KnobStyle::Anodized(rgb(0x6A5CF0)),
        _ => KnobStyle::Fluted,
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xEEF1FF))?;
    let name = (Font::Audiowide, Print::Foil, rgb(0xE4E9FF));
    builder.title((-17.0, 108.5), effect.name, 7.6, name);
    builder.led(25.5, 108.5, 2.2, rgb(0x8FA8FF));
    builder.footswitch(41.0, 108.5, 6.3);
    let finish = Finish::MetalFlake(rgb(0x141B28));
    Some(builder.finish_with(THICKNESS, 6.0, finish, ART))
}
