use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "breakwater",
    source: include_str!("breakwater.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(108.0, LENGTH));
    let places = [
        ("dwell", "DWELL", -39.0, 25.0, 8.5),
        ("mixer", "MIXER", -14.0, 25.0, 8.5),
        ("tone", "TONE", 11.0, 25.0, 8.5),
    ];
    knobs(&mut builder, effect, &places, |_| KnobStyle::Metal, rgb(0xFFF3DC))?;
    let title = (Font::Pacifico, Print::Foil, rgb(0xFFF1D6));
    builder.title((-16.0, 105.0), effect.name, 6.6, title);
    builder.led(25.0, 107.0, 1.8, rgb(0xFFD27A));
    builder.footswitch(40.0, 107.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x10324A));
    Some(builder.finish_with(THICKNESS, 5.0, finish, ART))
}
