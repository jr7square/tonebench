//! Waterlily: a garden pond from above. The one knob sits in a lotus, koi swim
//! around it, and the switches stand on stepping stones.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder, Name};
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "waterlily",
    source: include_str!("waterlily.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let [rate, color] =
        ["rate", "color_switch"].map(|id| effect.params.iter().position(|p| p.id == id));
    let mut builder = Builder::new(Vec2::new(92.0, LENGTH));
    let plum = rgb(0x4A1231);
    let name = Name {
        param: rate?,
        text: "RATE",
    };
    let gold = KnobStyle::Anodized(rgb(0xE8B04A));
    builder.bare_knob((0.0, 39.0), 11.5, gold, name, plum);
    let name = Name {
        param: color?,
        text: "COLOR",
    };
    builder.toggle(-28.5, 103.5, name, rgb(0x14241F));
    let pale = rgb(0xFFF4E6);
    builder.title((0.0, 81.5), effect.name, 8.6, (Font::Pacifico, Print::Ink, pale));
    builder.led(34.0, 12.0, 1.7, rgb(0xFFD36A));
    builder.footswitch(20.0, 105.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x0F3B3C));
    Some(builder.finish_with(THICKNESS, 13.0, finish, ART))
}
