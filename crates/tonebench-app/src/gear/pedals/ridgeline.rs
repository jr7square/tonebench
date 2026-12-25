use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "ridgeline",
    source: include_str!("ridgeline.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(74.0, LENGTH));
    let places = [
        ("time", "REPEAT RATE", 0.0, 29.0, 11.0),
        ("intensity", "INTENSITY", -21.0, 61.0, 7.5),
        ("echo", "ECHO", 21.0, 61.0, 7.5),
    ];
    knobs(&mut builder, effect, &places, |_| KnobStyle::Cream, rgb(0x0C2B31))?;
    let title = (Font::Michroma, Print::Foil, rgb(0xFFE3B8));
    builder.title((0.0, 91.5), effect.name, 5.8, title);
    builder.led(-20.0, 109.0, 1.8, rgb(0xFFC36B));
    builder.footswitch(0.0, 109.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x174148));
    Some(builder.finish_with(THICKNESS, 8.0, finish, ART))
}
