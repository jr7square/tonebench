//! Escapement: the movement of a fine watch, with its balance wheel, an escape
//! wheel and an anchor with ruby pallets under polished bridges.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder, Name};
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use super::knobs;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "escapement",
    source: include_str!("escapement.wgsl"),
};

pub fn face(effect: &Descriptor) -> Option<Face> {
    let mut builder = Builder::new(Vec2::new(108.0, LENGTH));
    let places = [
        ("drive", "DRIVE", -24.0, 34.0, 12.0),
        ("tone", "TONE", 14.0, 24.0, 7.5),
        ("volume", "VOLUME", 40.0, 24.0, 7.5),
    ];
    let peak = effect.params.iter().position(|p| p.id == "high_peak")?;
    let turned = Descriptor {
        params: effect.params.get(..peak)?,
        ..*effect
    };
    let ink = rgb(0xF4F1E6);
    let blue = |_: &str| KnobStyle::Anodized(rgb(0x2B4C9C));
    knobs(&mut builder, &turned, &places, blue, ink)?;
    let text = "HIGH PEAK";
    builder.toggle(-37.5, 78.0, Name { param: peak, text }, ink);
    let name = (Font::Limelight, Print::Foil, rgb(0xFFDF9E));
    builder.title((-10.5, 109.0), effect.name, 6.0, name);
    builder.led(39.0, 94.5, 1.9, rgb(0xFF4A5E));
    builder.footswitch(39.0, 108.0, 6.3);
    let finish = Finish::BrushedMetal(rgb(0x9FA4A8));
    Some(builder.finish_with(THICKNESS, 10.0, finish, ART))
}
