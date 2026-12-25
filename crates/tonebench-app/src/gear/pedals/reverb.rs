//! Reverb: looking down the nave of an endless cathedral at night.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "reverb",
    source: include_str!("reverb.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(122.0, LENGTH));
    let places = [
        ("decay", "DECAY", -45.0, 24.0, 10.0),
        ("size", "SIZE", -45.0, 53.0, 7.5),
        ("pre_delay", "PRE-DELAY", -45.0, 79.0, 7.5),
        ("tone", "TONE", 45.0, 53.0, 7.5),
        ("modulation", "MOD", 45.0, 79.0, 7.5),
        ("width", "WIDTH", 45.0, 104.0, 7.5),
        ("mix", "MIX", 45.0, 24.0, 10.0),
    ];
    let knob = |id: &str| match id {
        "decay" | "mix" => KnobStyle::Jewel(rgb(0x5A8CFF)),
        _ => KnobStyle::Anodized(rgb(0xC9A45C)),
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xF3E7C8))?;
    let name = (Font::CinzelDecorative, Print::Foil, rgb(0xF2D793));
    builder.title((0.0, 88.0), effect.name, 7.4, name);
    builder.led(-45.0, 101.0, 2.2, rgb(0x4C86FF));
    builder.footswitch(0.0, 107.5, 6.3);
    let finish = Finish::MetalFlake(rgb(0x11143A));
    Some(builder.finish_with(THICKNESS, 5.0, finish, ART))
}
