//! Beacon: a lighthouse in the last light. The status light is its lamp, and it
//! throws its beams while the pedal is on.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "beacon",
    source: include_str!("beacon.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(84.0, LENGTH));
    let places = [("boost", "BOOST", -19.0, 66.0, 10.5)];
    let knob = |_: &str| KnobStyle::Capped(rgb(0xD9A34A));
    knobs(&mut builder, effect, &places, knob, rgb(0xFFEBC4))?;
    let name = (Font::Limelight, Print::Foil, rgb(0xFFDDA0));
    builder.title((-9.0, 107.5), effect.name, 8.2, name);
    builder.led(17.0, 21.5, 2.2, rgb(0xFFDC8C));
    builder.footswitch(29.0, 107.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x14264E));
    Some(builder.finish_with(THICKNESS, 7.0, finish, ART))
}
