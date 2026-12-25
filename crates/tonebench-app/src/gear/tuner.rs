//! The tuner: a wide floor unit with a large recessed display. It is not an
//! effect, and never on the board.

use std::sync::LazyLock;

use glam::Vec2;

use super::builder::{Builder, Name};
use super::design::rgb;
use crate::scene::{Face, Finish, Font, KnobStyle, Print};

const SIZE: Vec2 = Vec2::new(250.0, 158.0);
/// Middle of the display, relative to the middle of the unit.
pub const DISPLAY_CENTER: Vec2 = Vec2::new(0.0, -20.5);
/// Size of the display.
pub const DISPLAY_SIZE: Vec2 = Vec2::new(222.0, 96.0);
/// Corner radius of the display.
pub const DISPLAY_CORNER: f32 = 4.0;
/// Knob that sets the reference pitch, by its place in the controls.
pub const REFERENCE: usize = 0;
/// Knob that chooses the tuning.
pub const TUNING: usize = 1;

/// The tuner's design.
#[must_use]
pub fn face() -> &'static Face {
    static FACE: LazyLock<Face> = LazyLock::new(build);
    &FACE
}

fn build() -> Face {
    let ink = rgb(0xEFE6D2);
    let brass = Finish::BrushedMetal(rgb(0xC9A766));
    let glass = Finish::PowderCoat(rgb(0x060708));
    let mut builder = Builder::new(SIZE);
    let display = SIZE.y / 2.0 + DISPLAY_CENTER.y;
    let bezel = DISPLAY_SIZE + Vec2::splat(5.0);
    builder.plate(0.0, display, bezel, DISPLAY_CORNER + 2.5, 1.0, brass);
    builder.plate(0.0, display, DISPLAY_SIZE, DISPLAY_CORNER, -1.4, glass);

    let row = SIZE.y - 27.0;
    let knob = |builder: &mut Builder, x, param, text| {
        let name = Name { param, text };
        builder.knob(x, row - 2.5, 9.5, KnobStyle::Metal, name, ink);
    };
    knob(&mut builder, -96.0, REFERENCE, "PITCH");
    knob(&mut builder, 96.0, TUNING, "TUNING");
    let name = (Font::Audiowide, Print::Foil, rgb(0xF0CB84));
    builder.title((-50.0, row), "TUNER", 8.0, name);
    builder.led(24.0, row, 2.6, rgb(0xFF3B24));
    builder.label(38.0, row, "MUTE", 2.6, ink);
    builder.footswitch(0.0, row, 9.0);
    builder.finish(34.0, 8.0, Finish::MetalFlake(rgb(0x23282E)))
}
