//! Noise gate: a plain grey box, with a trembling line that ends at a gate.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "gate",
    source: include_str!("gate.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(100.0, LENGTH));
    let places = [
        ("threshold", "THRESHOLD", -31.0, 20.0, 9.0),
        ("hysteresis", "HYSTERESIS", 0.0, 20.0, 7.5),
        ("range", "RANGE", 31.0, 20.0, 7.5),
        ("hold", "HOLD", -15.5, 47.0, 7.5),
        ("release", "RELEASE", 15.5, 47.0, 7.5),
    ];
    let ink = rgb(0x1B1E20);
    knobs(&mut builder, effect, &places, |_| KnobStyle::Fluted, ink)?;
    let name = (Font::Bold, Print::Ink, ink);
    builder.title((-17.0, 107.5), effect.name, 6.0, name);
    builder.led(17.0, 107.5, 2.2, rgb(0x35F08F));
    builder.footswitch(34.0, 107.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0xC3C8C8));
    Some(builder.finish_with(THICKNESS, 5.0, finish, ART))
}
