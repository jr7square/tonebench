use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "candela",
    source: include_str!("candela.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(94.0, LENGTH));
    let places = [
        ("reduction", "REDUCTION", -29.0, 74.0, 8.5),
        ("emphasis", "EMPHASIS", 0.0, 74.0, 6.6),
        ("gain", "GAIN", 29.0, 74.0, 8.5),
    ];
    knobs(&mut builder, effect, &places, |_| KnobStyle::Bakelite, rgb(0xFFE6B8))?;
    let title = (Font::CinzelDecorative, Print::Foil, rgb(0xFFD795));
    builder.title((-15.5, 106.5), effect.name, 6.0, title);
    builder.led(19.0, 107.0, 1.8, rgb(0xFFB04A));
    builder.footswitch(34.0, 107.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x2A1A12));
    Some(builder.finish_with(THICKNESS, 5.0, finish, ART))
}
