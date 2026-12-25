//! Phaser: a ringed giant whose rings sweep past the window.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "phaser",
    source: include_str!("phaser.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(150.0, LENGTH));
    // Along the middle of the rings, larger the closer they come.
    let places = [
        ("rate", "RATE", -58.6, 70.0, 6.8),
        ("depth", "DEPTH", -38.1, 79.6, 7.0),
        ("center", "CENTER", -15.5, 80.3, 8.0),
        ("feedback", "FEEDBACK", 8.5, 77.0, 9.4),
        ("spread", "SPREAD", 37.5, 69.2, 11.5),
        ("mix", "MIX", 62.0, 59.8, 8.5),
    ];
    let knob = |_: &str| KnobStyle::Metal;
    knobs(&mut builder, effect, &places, knob, rgb(0xFFEAD8))?;
    let name = (Font::Orbitron, Print::Foil, rgb(0xFFD9C2));
    builder.title((24.0, 107.0), effect.name, 11.0, name);
    builder.led(-32.0, 109.0, 2.2, rgb(0x7CFFD0));
    builder.footswitch(-51.0, 107.5, 6.3);
    let finish = Finish::MetalFlake(rgb(0x06211F));
    Some(builder.finish_with(THICKNESS, 14.0, finish, ART))
}
