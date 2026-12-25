//! Galilean: Jupiter, and around the knob its four large moons, one for each of
//! the original's four buttons.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder, Name};
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "galilean",
    source: include_str!("galilean.wgsl"),
};

/// The knob, and the numbers of the moons around it.
const KNOB: (f32, f32) = (-34.5, 40.5);
const NUMBERS: f32 = 31.0;

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mode = effect.params.iter().position(|p| p.id == "mode")?;
    let mut builder = Builder::new(Vec2::new(132.0, LENGTH));
    let pale = rgb(0xF4E6CF);
    let name = Name {
        param: mode,
        text: "DIMENSION",
    };
    let copper = KnobStyle::Anodized(rgb(0xD79A62));
    builder.bare_knob(KNOB, 10.5, copper, name, pale);
    for (text, turn) in [("1", -150.0_f32), ("2", -50.0), ("3", 50.0), ("4", 150.0)] {
        let (sin, cos) = turn.to_radians().sin_cos();
        let (x, y) = (KNOB.0 + NUMBERS * sin, KNOB.1 - NUMBERS * cos);
        builder.label(x, y, text, 2.4, pale);
    }
    let title = (Font::CinzelDecorative, Print::Foil, rgb(0xF7E3C0));
    builder.title((-32.0, 85.5), effect.name, 7.4, title);
    builder.led(-50.0, 107.5, 1.8, rgb(0xFF9A4A));
    builder.footswitch(-31.0, 107.5, 6.3);
    let finish = Finish::MetalFlake(rgb(0x10182E));
    Some(builder.finish_with(THICKNESS, 5.0, finish, ART))
}
