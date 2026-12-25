use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "grotto",
    source: include_str!("grotto.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(112.0, LENGTH));
    // Each sits where a drop falls into the pool.
    let places = [
        ("dwell", "DWELL", 0.0, 68.0, 10.0),
        ("mixer", "MIXER", -35.0, 65.0, 8.0),
        ("tone", "TONE", 35.0, 65.0, 8.0),
    ];
    let style = |_: &str| KnobStyle::Anodized(rgb(0x2FB5B0));
    knobs(&mut builder, effect, &places, style, rgb(0x0B3A42))?;
    let title = (Font::CinzelDecorative, Print::Ink, rgb(0x0C3F48));
    builder.title((-18.0, 108.5), effect.name, 7.6, title);
    builder.led(24.0, 108.5, 1.8, rgb(0x5CF2E0));
    builder.footswitch(41.0, 108.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0xCDB48A));
    Some(builder.finish_with(THICKNESS, 7.0, finish, ART))
}
