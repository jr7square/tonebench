//! Clerestory: a church window high in a stone wall. Its glass shows the sun over
//! mountains and a river, and throws colours on the sill.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "clerestory",
    source: include_str!("clerestory.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(112.0, LENGTH));
    let places = [
        ("drive", "DRIVE", -41.0, 31.0, 8.0),
        ("volume", "VOLUME", 41.0, 31.0, 8.0),
        ("bass_cut", "BASS CUT", -40.2, 66.0, 7.0),
        ("treble_cut", "TREBLE CUT", 40.2, 66.0, 7.0),
    ];
    let ink = rgb(0xFFF2D8);
    knobs(&mut builder, effect, &places, |_| KnobStyle::Bakelite, ink)?;
    let name = (Font::CinzelDecorative, Print::Foil, rgb(0xFFE2A4));
    builder.title((-15.0, 109.0), effect.name, 6.4, name);
    builder.led(41.0, 95.0, 1.8, rgb(0x8FD0FF));
    builder.footswitch(41.0, 108.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x8C8578));
    Some(builder.finish_with(THICKNESS, 4.0, finish, ART))
}
