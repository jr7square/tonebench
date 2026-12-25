//! Glasshouse: a palm house of iron and glass at dusk, lit from inside. The
//! glazing bars fan out from the knobs, and the status light is the lantern on
//! top of the dome.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder, Name};
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "glasshouse",
    source: include_str!("glasshouse.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let [rate, range, color, matrix] = ["rate", "range", "color", "filter_matrix"]
        .map(|id| effect.params.iter().position(|p| p.id == id));
    let mut builder = Builder::new(Vec2::new(114.0, LENGTH));
    let green = rgb(0x12362C);
    let mut knob = |param, text, x, y, radius, style| {
        builder.bare_knob((x, y), radius, style, Name { param, text }, green);
    };
    knob(rate?, "RATE", -38.0, 48.0, 7.8, KnobStyle::Metal);
    knob(range?, "RANGE", 0.0, 35.0, 11.5, KnobStyle::Jewel(rgb(0x1E8F6A)));
    knob(color?, "COLOR", 38.0, 48.0, 7.8, KnobStyle::Metal);
    let pale = rgb(0xF6F3E2);
    let name = Name {
        param: matrix?,
        text: "MATRIX",
    };
    builder.toggle(-45.0, 101.0, name, pale);
    builder.title((-2.0, 110.5), effect.name, 7.0, (Font::Limelight, Print::Foil, pale));
    builder.led(0.0, 10.5, 1.8, rgb(0xFFC76A));
    builder.footswitch(43.8, 107.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x123B3A));
    Some(builder.finish_with(THICKNESS, 7.0, finish, ART))
}
