//! Noise gate: northern lights over a lake without a ripple.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "gate",
    source: include_str!("gate.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(130.0, LENGTH));
    let places = [
        ("threshold", "THRESHOLD", -43.0, 75.0, 12.5),
        ("hysteresis", "HYSTERESIS", -9.0, 73.0, 7.0),
        ("hold", "HOLD", 14.0, 73.0, 7.0),
        ("release", "RELEASE", 34.0, 73.0, 7.0),
        ("range", "RANGE", 54.0, 73.0, 7.0),
    ];
    let knob = |id: &str| match id {
        "threshold" => KnobStyle::Anodized(rgb(0x2FA98C)),
        _ => KnobStyle::Metal,
    };
    knobs(&mut builder, effect, &places, knob, rgb(0xE6F5F2))?;
    let name = (Font::Michroma, Print::Foil, rgb(0xDDF3EE));
    builder.title((-15.0, 107.5), effect.name, 7.0, name);
    builder.led(35.0, 107.5, 2.2, rgb(0x4DFFC0));
    builder.footswitch(51.0, 107.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x0B1E2A));
    Some(builder.finish_with(THICKNESS, 4.0, finish, ART))
}
