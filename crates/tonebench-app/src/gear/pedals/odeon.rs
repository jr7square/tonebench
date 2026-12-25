use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "odeon",
    source: include_str!("odeon.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(112.0, LENGTH));
    let places = [
        ("damper", "DAMPER", -40.5, 76.0, 7.2),
        ("pre_delay", "PRE-DELAY", -13.5, 76.0, 7.2),
        ("low_cut", "LOW CUT", 13.5, 76.0, 7.2),
        ("mix", "MIX", 40.5, 76.0, 7.2),
    ];
    let style = |_: &str| KnobStyle::Jewel(rgb(0xC22A3A));
    knobs(&mut builder, effect, &places, style, rgb(0xFFE7BD))?;
    let title = (Font::Limelight, Print::Foil, rgb(0xFFD88F));
    builder.title((-18.0, 107.0), effect.name, 9.0, title);
    builder.led(24.0, 108.0, 1.8, rgb(0xFFCE7A));
    builder.footswitch(41.0, 108.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x3A0D14));
    Some(builder.finish_with(THICKNESS, 7.0, finish, ART))
}
