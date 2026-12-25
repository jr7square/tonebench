use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "governor",
    source: include_str!("governor.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(118.0, LENGTH));
    // The ratio sits on the wheel that drives the governor.
    let places = [
        ("input", "INPUT", -43.0, 26.0, 9.5),
        ("output", "OUTPUT", 43.0, 26.0, 9.5),
        ("attack", "ATTACK", -43.0, 60.0, 7.5),
        ("release", "RELEASE", 43.0, 60.0, 7.5),
        ("ratio", "RATIO", 0.0, 73.0, 7.0),
    ];
    let style = |id: &str| match id {
        "ratio" => KnobStyle::Metal,
        _ => KnobStyle::Fluted,
    };
    knobs(&mut builder, effect, &places, style, rgb(0xFFE9C2))?;
    let title = (Font::RacingSansOne, Print::Foil, rgb(0xFFD98F));
    builder.title((-18.0, 107.0), effect.name, 8.6, title);
    builder.led(28.0, 108.0, 1.8, rgb(0xFFC04D));
    builder.footswitch(44.0, 108.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x16302B));
    Some(builder.finish_with(THICKNESS, 3.5, finish, ART))
}
