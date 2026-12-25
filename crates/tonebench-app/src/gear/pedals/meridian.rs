//! Meridian: an old globe on a desk, in front of a sea chart.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "meridian",
    source: include_str!("meridian.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(98.0, LENGTH));
    let places = [
        ("gain", "GAIN", -32.0, 83.0, 8.5),
        ("tone", "TONE", 0.0, 83.0, 8.5),
        ("level", "LEVEL", 32.0, 83.0, 8.5),
    ];
    let knob = |_: &str| KnobStyle::Anodized(rgb(0x2458A8));
    knobs(&mut builder, effect, &places, knob, rgb(0xFFEBC2))?;
    let title = (Font::CinzelDecorative, Print::Foil, rgb(0xF2CB7C));
    builder.title((-14.5, 111.0), effect.name, 6.6, title);
    builder.led(21.2, 111.0, 1.7, rgb(0x6FB4FF));
    builder.footswitch(36.5, 110.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x3A2014));
    Some(builder.finish_with(THICKNESS, 6.0, finish, ART))
}
