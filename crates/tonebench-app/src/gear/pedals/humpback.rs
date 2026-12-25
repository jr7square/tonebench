//! Humpback: a whale and her calf in the blue, lit by the sun from above.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "humpback",
    source: include_str!("humpback.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(140.0, LENGTH));
    let places = [
        ("sustain", "SUSTAIN", 56.0, 20.0, 9.0),
        ("tone", "TONE", 56.0, 51.0, 7.0),
        ("volume", "VOLUME", 56.0, 78.0, 7.0),
    ];
    let knob = |_: &str| KnobStyle::Anodized(rgb(0x3E8FB8));
    knobs(&mut builder, effect, &places, knob, rgb(0xE6FBF8))?;
    let name = (Font::Bold, Print::Foil, rgb(0xDDF6F4));
    builder.title((-22.0, 110.5), effect.name, 8.4, name);
    builder.led(39.0, 110.5, 2.0, rgb(0x8FF0FF));
    builder.footswitch(56.0, 110.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x0C3A5E));
    Some(builder.finish_with(THICKNESS, 8.0, finish, ART))
}
