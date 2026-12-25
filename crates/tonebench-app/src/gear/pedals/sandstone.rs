//! Sandstone: a slot canyon seen from its floor. Its layered walls lean in and
//! leave a strip of sky, from which light falls onto the sand.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "sandstone",
    source: include_str!("sandstone.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(72.0, LENGTH));
    let places = [
        ("output", "OUTPUT", -18.0, 30.0, 9.0),
        ("distortion", "DISTORTION", 18.0, 30.0, 9.0),
    ];
    let ink = rgb(0xFFEBCF);
    knobs(&mut builder, effect, &places, |_| KnobStyle::Fluted, ink)?;
    let name = (Font::Limelight, Print::Foil, rgb(0xFFE2B0));
    builder.title((0.0, 85.0), effect.name, 6.9, name);
    builder.led(18.0, 107.5, 1.8, rgb(0xFFB45E));
    builder.footswitch(0.0, 107.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0xA8542B));
    Some(builder.finish_with(THICKNESS, 6.0, finish, ART))
}
