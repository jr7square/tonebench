//! Flanger: the fan of a jet engine, with its burner lit behind the blades.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "flanger",
    source: include_str!("flanger.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(140.0, LENGTH));
    // The small knobs follow the engine's cowling.
    let places = [
        ("rate", "RATE", -20.0, 51.0, 13.5),
        ("depth", "DEPTH", 36.7, 10.0, 6.5),
        ("delay", "DELAY", 47.4, 32.0, 6.5),
        ("feedback", "FEEDBACK", 50.0, 54.0, 6.5),
        ("spread", "SPREAD", 45.4, 76.0, 6.5),
        ("mix", "MIX", 31.9, 98.0, 6.5),
    ];
    let knob = |id: &str| match id {
        "rate" => KnobStyle::Metal,
        _ => KnobStyle::Anodized(rgb(0xD9743C)),
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xFFE6CF))?;
    let name = (Font::Audiowide, Print::Foil, rgb(0xFFC79A));
    builder.title((-27.0, 113.0), effect.name, 9.5, name);
    builder.led(60.0, 92.5, 2.2, rgb(0xFF7A22));
    builder.footswitch(56.5, 108.0, 6.3);
    let finish = Finish::BrushedMetal(rgb(0x2C3038));
    Some(builder.finish_with(THICKNESS, 9.0, finish, ART))
}
