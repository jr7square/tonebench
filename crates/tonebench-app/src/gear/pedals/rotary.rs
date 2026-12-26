//! Rotary: the pair of horns that turns in an organ speaker, seen from above.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder, Name};
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};

use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "rotary",
    source: include_str!("rotary.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(138.0, LENGTH));
    let places = [
        ("horn", "HORN", 0.0, 47.0, 10.0),
        ("ramp", "RAMP", -57.0, 20.0, 6.6),
        ("depth", "DEPTH", 57.0, 20.0, 6.6),
        ("width", "WIDTH", 57.0, 50.0, 6.6),
        ("mix", "MIX", 57.0, 80.0, 6.6),
    ];
    let knob = |id: &str| match id {
        "horn" => KnobStyle::Capped(rgb(0xF0C777)),
        _ => KnobStyle::Bakelite,
    };
    let ink = rgb(0xFFE7BC);
    if effect.params.len() != places.len() + 1 {
        return None;
    }
    let find = |id: &str| effect.params.iter().position(|p| p.id == id);
    for (id, text, x, y, radius) in places {
        let name = Name {
            param: find(id)?,
            text,
        };
        builder.bare_knob((x, y), radius, knob(id), name, ink);
    }
    let name = Name {
        param: find("fast")?,
        text: "FAST",
    };
    builder.toggle(-57.0, 52.5, name, ink);
    let name = (Font::Limelight, Print::Foil, rgb(0xF0C777));
    builder.title((-28.0, 109.5), effect.name, 7.4, name);
    builder.led(20.0, 109.0, 2.2, rgb(0xFFB04A));
    builder.footswitch(44.0, 107.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x3B1C0D));
    Some(builder.finish_with(THICKNESS, 4.0, finish, ART))
}
