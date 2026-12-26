//! The tuner: a compact pedal with a dark display. It is not an effect, and
//! never on the board.

use std::sync::LazyLock;

use glam::Vec2;

use super::builder::Builder;
use super::design::rgb;
use crate::scene::{Face, Finish, Font, Print};

const SIZE: Vec2 = Vec2::new(82.0, 130.0);
/// Middle of the display, relative to the middle of the unit.
pub const DISPLAY_CENTER: Vec2 = Vec2::new(0.0, -28.5);
/// Size of the display.
pub const DISPLAY_SIZE: Vec2 = Vec2::new(68.0, 58.0);
/// Corner radius of the display.
pub const DISPLAY_CORNER: f32 = 4.0;

/// The tuner's design.
#[must_use]
pub fn face() -> &'static Face {
    static FACE: LazyLock<Face> = LazyLock::new(build);
    &FACE
}

fn build() -> Face {
    let brass = Finish::BrushedMetal(rgb(0xC9A766));
    let glass = Finish::PowderCoat(rgb(0x060708));
    let mut builder = Builder::new(SIZE);
    let display = SIZE.y / 2.0 + DISPLAY_CENTER.y;
    let bezel = DISPLAY_SIZE + Vec2::splat(4.0);
    builder.plate(0.0, display, bezel, DISPLAY_CORNER + 2.0, 1.0, brass);
    builder.plate(0.0, display, DISPLAY_SIZE, DISPLAY_CORNER, -1.4, glass);

    let name = (Font::Audiowide, Print::Foil, rgb(0xF0CB84));
    builder.title((0.0, 75.5), "TUNER", 6.0, name);
    builder.led(0.0, 86.2, 2.0, rgb(0xFF3B24));
    builder.footswitch(0.0, 106.0, 8.3);
    builder.label(0.0, 123.4, "MUTE", 2.6, rgb(0xEFE6D2));
    builder.finish(34.0, 7.0, Finish::MetalFlake(rgb(0x23282E)))
}
