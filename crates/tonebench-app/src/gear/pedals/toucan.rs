//! Toucan: the bird itself, on a branch in a sunlit rain forest.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::super::builder::{Builder, Name};
use super::super::design::rgb;
use super::super::pedal::{LENGTH, THICKNESS};
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const ART: Art = Art {
    name: "toucan",
    source: include_str!("toucan.wgsl"),
};

const ROW: f32 = 77.0;

pub fn face(effect: &Descriptor) -> Option<Face> {
    if effect.params.len() != 6 {
        return None;
    }
    let param = |id: &str| effect.params.iter().position(|p| p.id == id);
    let mut builder = Builder::new(Vec2::new(138.0, LENGTH));
    let ink = rgb(0xFFF8E0);
    for (id, text, x) in [
        ("gain", "GAIN", -55.0),
        ("peak", "PEAK", -33.0),
        ("mode", "MODE", -11.0),
        ("volume", "VOLUME", 55.0),
    ] {
        let name = Name {
            param: param(id)?,
            text,
        };
        let style = match id {
            "mode" => KnobStyle::Pointer(rgb(0xF4F0E0)),
            _ => KnobStyle::Anodized(rgb(0xFF9A1E)),
        };
        builder.bare_knob((x, ROW), 7.0, style, name, ink);
    }
    // Where the pointer stands for low, band and high pass.
    for (text, x, y) in [("LP", -18.6, 5.6), ("BP", -11.0, -9.4), ("HP", -3.4, 5.6)] {
        builder.label(x, ROW + y, text, 1.7, ink);
    }
    for (id, text, x) in [("range_high", "HIGH", 11.0), ("drive_down", "DOWN", 33.0)] {
        let name = Name {
            param: param(id)?,
            text,
        };
        builder.toggle(x, ROW, name, ink);
    }
    let name = (Font::Shrikhand, Print::Foil, rgb(0xFFC23C));
    builder.title((-25.0, 108.0), effect.name, 11.5, name);
    builder.led(27.0, 108.0, 2.2, rgb(0xFF9A1E));
    builder.footswitch(49.0, 108.0, 6.3);
    let finish = Finish::PowderCoat(rgb(0x0E3A2A));
    Some(builder.finish_with(THICKNESS, 11.0, finish, ART))
}
