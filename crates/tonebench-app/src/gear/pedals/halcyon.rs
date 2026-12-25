//! Halcyon: a kingfisher diving into still water at first light.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "halcyon",
    source: include_str!("halcyon.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(132.0, LENGTH));
    let places = [
        ("gain", "GAIN", -44.0, 24.0, 11.0),
        ("treble", "TREBLE", 24.0, 97.0, 7.5),
        ("output", "OUTPUT", 48.0, 97.0, 7.5),
    ];
    let knob = |id: &str| match id {
        "gain" => KnobStyle::Anodized(rgb(0xE08A50)),
        _ => KnobStyle::Metal,
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xF3FBF8))?;
    let name = (Font::Pacifico, Print::Foil, rgb(0xFFD9B8));
    builder.title((-14.0, 107.0), effect.name, 8.0, name);
    builder.led(-39.5, 107.0, 2.0, rgb(0x66F2E4));
    builder.footswitch(-53.0, 107.0, 6.3);
    let finish = Finish::MetalFlake(rgb(0x0B2A33));
    Some(builder.finish_with(THICKNESS, 11.0, finish, ART))
}
