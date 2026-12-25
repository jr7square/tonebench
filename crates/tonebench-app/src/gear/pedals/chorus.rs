//! Chorus: a breaking wave reaching for the moon, as a woodblock print.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "chorus",
    source: include_str!("chorus.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(118.0, LENGTH));
    let places = [
        ("rate", "RATE", 30.0, 29.0, 12.5),
        ("depth", "DEPTH", -9.0, 51.5, 9.0),
        ("tone", "TONE", -44.0, 97.5, 7.0),
        ("width", "WIDTH", -20.5, 97.5, 7.0),
        ("mix", "MIX", 3.0, 97.5, 7.0),
    ];
    let knob = |id: &str| match id {
        "rate" => KnobStyle::Anodized(rgb(0x1F5F78)),
        _ => KnobStyle::Cream,
    };
    knobs(&mut builder, effect, &places, knob, rgb(0x101C40))?;
    let name = (Font::Pacifico, Print::Foil, rgb(0xFFE9BE));
    builder.title((-15.0, 81.0), effect.name, 11.5, name);
    builder.led(-50.0, 12.5, 2.0, rgb(0xFFB070));
    builder.footswitch(36.0, 105.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x14305A));
    Some(builder.finish_with(THICKNESS, 10.0, finish, ART))
}
