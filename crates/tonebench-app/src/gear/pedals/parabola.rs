use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::Builder;
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "parabola",
    source: include_str!("parabola.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(150.0, LENGTH));
    let places = [
        ("mode", "MODE", 10.5, 25.0, 9.5),
        ("time", "REPEAT RATE", 37.8, 25.0, 9.5),
        ("reverb", "REVERB", 63.5, 25.0, 6.4),
        ("intensity", "INTENSITY", 6.0, 54.5, 6.4),
        ("bass", "BASS", 25.4, 54.5, 6.4),
        ("treble", "TREBLE", 44.7, 54.5, 6.4),
        ("echo", "ECHO", 63.5, 54.5, 6.4),
    ];
    let style = |id: &str| match id {
        "mode" | "time" => KnobStyle::Capped(rgb(0xE8743B)),
        _ => KnobStyle::Pointer(rgb(0xF4E7D2)),
    };
    knobs(&mut builder, effect, &places, style, rgb(0xFFEBD0))?;
    let title = (Font::Orbitron, Print::Foil, rgb(0xFFDDB4));
    builder.title((-24.0, 105.5), effect.name, 8.0, title);
    builder.led(43.0, 106.5, 1.8, rgb(0xFF7A45));
    builder.footswitch(60.0, 106.5, 6.3);
    let finish = Finish::PowderCoat(rgb(0x1B1838));
    Some(builder.finish_with(THICKNESS, 6.0, finish, ART))
}
