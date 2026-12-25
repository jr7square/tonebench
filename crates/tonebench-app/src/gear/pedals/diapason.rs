//! Diapason: the front of a pipe organ, from the lowest pipes to the highest, each
//! band above its own. The knobs are the stops.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::{Place, knobs};
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "diapason",
    source: include_str!("diapason.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(150.0, LENGTH));
    let band = |id, text, step: f32| -> Place { (id, text, 18.4 * step, 75.5, 6.0) };
    let places = [
        band("hz100", "100", -3.0),
        band("hz200", "200", -2.0),
        band("hz400", "400", -1.0),
        band("hz800", "800", 0.0),
        band("hz1600", "1.6K", 1.0),
        band("hz3200", "3.2K", 2.0),
        band("hz6400", "6.4K", 3.0),
        ("level", "LEVEL", 27.0, 102.5, 7.2),
    ];
    let knob = |id: &str| match id {
        "level" => KnobStyle::Bakelite,
        _ => KnobStyle::Cream,
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xFFF0CC))?;
    let name = (Font::CinzelDecorative, Print::Foil, rgb(0xFFD689));
    builder.title((-31.0, 107.0), effect.name, 8.2, name);
    builder.led(43.0, 107.0, 2.1, rgb(0xFFC04A));
    builder.footswitch(58.0, 107.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x4A2412));
    Some(builder.finish_with(THICKNESS, 3.0, finish, ART))
}
