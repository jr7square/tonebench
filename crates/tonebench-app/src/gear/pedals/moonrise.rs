//! Moonrise: a full moon over desert dunes. The moon itself is the pedal's
//! lamp and carries the control for how far it swells and fades.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder, Name};
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "moonrise",
    source: include_str!("moonrise.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let [volume, intensity, speed, vibrato] = ["volume", "intensity", "speed", "vibrato"]
        .map(|id| effect.params.iter().position(|p| p.id == id));
    let mut builder = Builder::new(Vec2::new(122.0, LENGTH));
    let pale = rgb(0xFFEFD0);
    let mut knob = |param, text, x, y, radius, style, ink| {
        builder.bare_knob((x, y), radius, style, Name { param, text }, ink);
    };
    let brass = KnobStyle::Capped(rgb(0xD9B36A));
    knob(volume?, "VOLUME", -43.0, 31.0, 8.5, brass, pale);
    knob(
        intensity?,
        "INTENSITY",
        0.0,
        35.0,
        12.5,
        KnobStyle::Cream,
        rgb(0x3B2E4A),
    );
    knob(speed?, "SPEED", 43.0, 31.0, 8.5, brass, pale);
    let name = Name {
        param: vibrato?,
        text: "VIBRATO",
    };
    builder.toggle(-48.0, 100.0, name, pale);
    builder.title((-4.0, 110.0), effect.name, 8.4, (Font::Pacifico, Print::Foil, pale));
    builder.led(48.0, 92.0, 1.7, rgb(0xFFC36B));
    builder.footswitch(48.0, 107.5, 6.3);
    let finish = Finish::MetalFlake(rgb(0x1B2350));
    Some(builder.finish_with(THICKNESS, 9.0, finish, ART))
}
