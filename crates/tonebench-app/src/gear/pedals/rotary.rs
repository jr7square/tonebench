//! Rotary: the horn turning behind the louvres of its cabinet.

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
        ("ramp", "RAMP", -31.5, 79.0, 6.8),
        ("horn", "HORN", -10.5, 79.0, 6.8),
        ("depth", "DEPTH", 10.5, 79.0, 6.8),
        ("width", "WIDTH", 31.5, 79.0, 6.8),
        ("mix", "MIX", 52.5, 79.0, 6.8),
    ];
    let knob = |_: &str| KnobStyle::Bakelite;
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
    builder.toggle(-52.5, 79.0, name, ink);
    let name = (Font::Limelight, Print::Foil, rgb(0xF0C777));
    builder.title((-20.0, 110.0), effect.name, 7.4, name);
    builder.led(26.0, 109.0, 2.2, rgb(0xFFB04A));
    builder.footswitch(50.0, 107.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x3B1C0D));
    Some(builder.finish_with(THICKNESS, 4.0, finish, ART))
}
