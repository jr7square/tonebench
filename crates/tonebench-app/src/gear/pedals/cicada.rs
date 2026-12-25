//! Cicada: the insect at rest on old bark, its wings veined with gold.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "cicada",
    source: include_str!("cicada.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(88.0, LENGTH));
    let places = [
        ("volume", "VOLUME", -27.5, 79.5, 8.5),
        ("attack", "ATTACK", 27.5, 79.5, 8.5),
    ];
    let knob = |_: &str| KnobStyle::Bakelite;
    knobs(&mut builder, effect, &places, knob, rgb(0xFFE4B0))?;
    let name = (Font::Limelight, Print::Foil, rgb(0xFFD590));
    builder.title((-12.5, 110.0), effect.name, 7.6, name);
    builder.led(17.5, 110.0, 1.9, rgb(0xFFB84A));
    builder.footswitch(31.5, 110.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x4A2812));
    Some(builder.finish_with(THICKNESS, 6.0, finish, ART))
}
