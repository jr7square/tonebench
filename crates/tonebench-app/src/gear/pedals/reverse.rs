//! Reverse Delay: a note that grows out of nothing, because it runs backwards.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder};
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "reverse",
    source: include_str!("reverse.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(122.0, LENGTH));
    let places = [
        ("time", "TIME", -41.0, 66.0, 7.4),
        ("feedback", "FEEDBACK", -14.0, 66.0, 7.4),
        ("smooth", "SMOOTH", 13.0, 66.0, 7.4),
        ("tone", "TONE", -41.0, 90.0, 7.4),
        ("spread", "SPREAD", -14.0, 90.0, 7.4),
        ("mix", "MIX", 13.0, 90.0, 7.4),
    ];
    let knob = |_: &str| KnobStyle::Fluted;
    let ink = rgb(0x2A1E2B);
    knobs(&mut builder, effect, &places, knob, ink)?;
    let name = (Font::RacingSansOne, Print::Ink, rgb(0x2A1E2B));
    builder.title((-19.0, 114.0), effect.name, 6.4, name);
    builder.led(43.0, 80.0, 2.2, rgb(0xFF5C49));
    builder.footswitch(43.0, 100.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0xEBDCC3));
    Some(builder.finish_with(THICKNESS, 6.0, finish, ART))
}
