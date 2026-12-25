//! Wah: the eye of a huge reptile, wide open among its scales.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "wah",
    source: include_str!("wah.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(132.0, LENGTH));
    // Hung below the lower lid.
    let places = [
        ("position", "POSITION", 0.0, 81.0, 10.0),
        ("envelope", "ENVELOPE", -27.0, 77.5, 7.0),
        ("resonance", "RESONANCE", 27.0, 77.5, 7.0),
        ("attack", "ATTACK", -52.0, 68.0, 7.0),
        ("release", "RELEASE", 52.0, 68.0, 7.0),
    ];
    let knob = |id: &str| match id {
        "position" => KnobStyle::Jewel(rgb(0xFFA51E)),
        _ => KnobStyle::Capped(rgb(0xE8B84A)),
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xFFF2C4))?;
    let name = (Font::Bangers, Print::Foil, rgb(0xFFD45A));
    builder.title((-38.0, 106.5), effect.name, 17.0, name);
    builder.led(0.0, 108.0, 2.2, rgb(0xFFB01E));
    builder.footswitch(40.0, 107.0, 6.3);
    let finish = Finish::MetalFlake(rgb(0x06301C));
    Some(builder.finish_with(THICKNESS, 11.0, finish, ART))
}
