//! Cremona: an old violin in its velvet-lined case, one string still ringing.
//! The bow lies between the knobs and the name.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder, Name};
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "cremona",
    source: include_str!("cremona.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let find = |id| effect.params.iter().position(|p| p.id == id);
    let mut builder = Builder::new(Vec2::new(148.0, LENGTH));
    let ivory = rgb(0xF9EBC8);
    let gold = rgb(0xD9A441);
    for (id, text, x, y) in [
        ("level", "LEVEL", -58.0, 19.0),
        ("intensity", "INTENSITY", -28.0, 19.0),
        ("depth", "DEPTH", -58.0, 49.0),
        ("rate", "RATE", -28.0, 49.0),
    ] {
        let name = Name {
            param: find(id)?,
            text,
        };
        builder.bare_knob((x, y), 8.2, KnobStyle::Capped(gold), name, ivory);
    }
    let name = Name {
        param: find("vibrato")?,
        text: "VIBRATO",
    };
    builder.toggle(-60.0, 104.5, name, ivory);
    let title = (Font::Shrikhand, Print::Foil, rgb(0xFFDF94));
    builder.title((-37.0, 85.5), effect.name, 8.4, title);
    builder.led(-43.5, 106.5, 1.8, rgb(0xFFC04A));
    builder.footswitch(-26.0, 106.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x123A2E));
    Some(builder.finish_with(THICKNESS, 9.0, finish, ART))
}
