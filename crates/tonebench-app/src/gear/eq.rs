//! The parametric equaliser.
//!
//! Read left to right it goes from low to high. The upper row boosts and cuts;
//! the lower row says where.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::builder::{Builder, LABEL_CAP, Name};
use super::design::{design, rgb};
use super::{glyph, pedal};
use crate::scene::{Face, Finish};

const WIDTH: f32 = 168.0;
const GAIN_Y: f32 = 24.5;
const FREQUENCY_Y: f32 = 51.0;

/// Returns nothing if the effect's parameters are not the ones designed for.
pub fn face(effect: &Descriptor) -> Option<Face> {
    // Identifier, printed name, position and radius.
    let knobs = [
        ("low_cut", "LOW CUT", -69.0, FREQUENCY_Y, 6.5),
        ("low_gain", "GAIN", -42.0, GAIN_Y, 8.5),
        ("low_freq", "FREQ", -42.0, FREQUENCY_Y, 6.5),
        ("mid_gain", "GAIN", 0.0, GAIN_Y, 8.5),
        ("mid_freq", "FREQ", -11.0, FREQUENCY_Y, 6.5),
        ("mid_q", "Q", 11.0, FREQUENCY_Y, 6.5),
        ("high_gain", "GAIN", 42.0, GAIN_Y, 8.5),
        ("high_freq", "FREQ", 42.0, FREQUENCY_Y, 6.5),
        ("high_cut", "HIGH CUT", 69.0, FREQUENCY_Y, 6.5),
    ];
    if effect.params.len() != knobs.len() {
        return None;
    }
    let design = design(effect.id);
    let mut builder = Builder::new(Vec2::new(WIDTH, pedal::LENGTH));

    let height = pedal::KNOBS_BOTTOM - pedal::KNOBS_TOP + 2.5;
    let y = pedal::KNOBS_TOP + height / 2.0 - 1.0;
    let bands = [
        (-42.0, 30.0, "LOW"),
        (0.0, 48.0, "MID"),
        (42.0, 30.0, "HIGH"),
    ];
    for (x, width, name) in bands {
        let size = Vec2::new(width, height);
        let well = Finish::PowderCoat(rgb(0x1D272F));
        builder.plate(x, y, size, 3.0, -0.8, well);
        builder.label(x, 9.5, name, LABEL_CAP, design.accent);
    }
    for (id, text, x, y, radius) in knobs {
        let param = effect.params.iter().position(|p| p.id == id)?;
        builder.knob(x, y, radius, design.knob, Name { param, text }, design.ink);
    }
    // What the cut filters do: everything beyond them fades out.
    let accent = [design.accent; 2];
    glyph::bars(
        &mut builder,
        Vec2::new(-69.0, GAIN_Y),
        1.0,
        7,
        accent,
        |t| t * t,
    );
    glyph::bars(&mut builder, Vec2::new(69.0, GAIN_Y), 1.0, 7, accent, |t| {
        (1.0 - t).powi(2)
    });

    let title = design.lettering.apply(effect.name);
    pedal::lower_deck(&mut builder, WIDTH, effect.id, &title, &design);
    Some(builder.finish(pedal::THICKNESS, design.corner, design.finish))
}
