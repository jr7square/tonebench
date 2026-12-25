use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "capstan",
    source: include_str!("capstan.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(132.0, LENGTH));
    // Two of them are the hubs of the reels.
    let places = [
        ("time", "DELAY", 0.0, 18.5, 8.5),
        ("sustain", "SUSTAIN", -37.0, 35.5, 8.5),
        ("volume", "VOLUME", 37.0, 35.5, 8.5),
    ];
    knobs(&mut builder, effect, &places, |_| KnobStyle::Bakelite, rgb(0xFBEBCB))?;
    let title = (Font::Shrikhand, Print::Foil, rgb(0xF4CF90));
    builder.title((-22.0, 104.5), effect.name, 8.4, title);
    builder.led(33.0, 106.0, 1.8, rgb(0xFF9B4A));
    builder.footswitch(50.0, 106.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x4A2717));
    Some(builder.finish_with(THICKNESS, 3.0, finish, ART))
}
