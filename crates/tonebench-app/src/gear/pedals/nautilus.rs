//! Nautilus: a shell cut open under water. The attack knob sits in the eye of its
//! spiral.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "nautilus",
    source: include_str!("nautilus.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(118.0, LENGTH));
    let places = [
        ("level", "LEVEL", 44.0, 80.5, 8.0),
        ("attack", "ATTACK", -9.0, 52.5, 10.0),
    ];
    let knob = |_: &str| KnobStyle::Capped(rgb(0xE8B77A));
    knobs(&mut builder, effect, &places, knob, rgb(0xFFEBCB))?;
    let name = (Font::CinzelDecorative, Print::Foil, rgb(0xFFDCA0));
    builder.title((-14.0, 109.5), effect.name, 8.2, name);
    builder.led(29.5, 109.5, 2.0, rgb(0x7FF0E0));
    builder.footswitch(44.0, 109.5, 6.3);
    let finish = Finish::MetalFlake(rgb(0x0A3350));
    Some(builder.finish_with(THICKNESS, 10.0, finish, ART))
}
