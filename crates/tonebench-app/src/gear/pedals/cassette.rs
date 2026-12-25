//! Retro Tape: a cassette whose reels are the knobs for how badly it runs.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder};
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "cassette",
    source: include_str!("cassette.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(150.0, LENGTH));
    let places = [
        ("wow", "WOW", -25.0, 43.0, 9.0),
        ("flutter", "FLUTTER", 25.0, 43.0, 9.0),
        ("warmth", "WARMTH", -56.0, 92.0, 7.0),
        ("wear", "WEAR", -31.0, 92.0, 7.0),
        ("spread", "SPREAD", -6.0, 92.0, 7.0),
        ("mix", "MIX", 19.0, 92.0, 7.0),
    ];
    let knob = |id: &str| match id {
        "wow" | "flutter" => KnobStyle::Cream,
        _ => KnobStyle::Fluted,
    };
    let ink = rgb(0xFFF2DA);
    knobs(&mut builder, effect, &places, knob, ink)?;
    let name = (Font::Shrikhand, Print::Ink, rgb(0x3A2A26));
    builder.title((0.0, 19.0), effect.name, 6.4, name);
    builder.led(52.0, 87.0, 2.2, rgb(0xFF7A45));
    builder.footswitch(52.0, 104.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x2F3B45));
    Some(builder.finish_with(THICKNESS, 6.0, finish, ART))
}
