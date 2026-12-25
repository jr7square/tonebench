//! Firefly: a jar in the evening meadow, open so that its lights can leave.
//! Foxgloves stand under the knobs and the name lies in the grass.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder, Name};
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "firefly",
    source: include_str!("firefly.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let find = |id| effect.params.iter().position(|p| p.id == id);
    let mut builder = Builder::new(Vec2::new(104.0, LENGTH));
    let pale = rgb(0xFFF3CF);
    for (id, text, x) in [("speed", "SPEED", -34.5), ("intensity", "INTENSITY", 34.5)] {
        let name = Name {
            param: find(id)?,
            text,
        };
        builder.bare_knob((x, 23.0), 10.0, KnobStyle::Cream, name, pale);
    }
    let title = (Font::Pacifico, Print::Neon, rgb(0xFFE36E));
    builder.title((-14.0, 107.0), effect.name, 10.5, title);
    builder.led(34.0, 93.5, 1.7, rgb(0xE9FF6B));
    builder.footswitch(34.0, 107.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x16283A));
    Some(builder.finish_with(THICKNESS, 6.0, finish, ART))
}
