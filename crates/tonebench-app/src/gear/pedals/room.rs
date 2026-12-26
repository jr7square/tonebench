//! Room: a timbered loft, with the sunset in its round window.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "room",
    source: include_str!("room.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(128.0, LENGTH));
    let places = [
        ("decay", "DECAY", 0.0, 41.0, 10.0),
        ("size", "SIZE", -52.5, 84.5, 6.2),
        ("pre_delay", "PRE", -31.5, 84.5, 6.2),
        ("early", "EARLY", -10.5, 84.5, 6.2),
        ("low_cut", "LOW CUT", 10.5, 84.5, 6.2),
        ("tone", "TONE", 31.5, 84.5, 6.2),
        ("mix", "MIX", 52.5, 84.5, 6.2),
    ];
    let knob = |id: &str| match id {
        "decay" => KnobStyle::Capped(rgb(0xE8B46A)),
        _ => KnobStyle::Cream,
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xFFEBCB))?;
    let name = (Font::Shrikhand, Print::Foil, rgb(0xF7CF92));
    builder.title((-22.0, 111.0), effect.name, 8.0, name);
    builder.led(14.0, 111.0, 2.2, rgb(0xFFB454));
    builder.footswitch(42.0, 109.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x3A2418));
    Some(builder.finish_with(THICKNESS, 6.0, finish, ART))
}
