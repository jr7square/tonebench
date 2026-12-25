//! Lays out a pedal for any number of parameters.

use glam::{Vec2, Vec3};
use tonebench_dsp::Descriptor;

use super::builder::{
    Builder, KNOB_CLEARANCE, LABEL_CAP, LABEL_OFFSET, Name, cell_width, text_width,
};
use super::design::{Design, design};
use super::glyph;
use crate::scene::{Face, Finish};

/// Length of every pedal.
pub const LENGTH: f32 = 125.0;
/// Thickness of every pedal.
pub const THICKNESS: f32 = 32.0;
/// Where the controls go, measured from the top.
pub const KNOBS_TOP: f32 = 6.5;
pub const KNOBS_BOTTOM: f32 = 64.5;
const MIN_WIDTH: f32 = 70.0;
/// From here on the name sits beside the footswitch instead of above it.
const WIDE: f32 = 120.0;
const MARGIN: f32 = 5.0;
const NAME_CAP: f32 = 5.4;
const WIDE_NAME_CAP: f32 = 7.0;
const WIDE_GLYPH: f32 = 1.3;
const SMALLEST_NAME_CAP: f32 = 3.6;

/// Knobs in the upper and lower row, and their radii. Upper ones are larger:
/// effects list their most important parameters first.
fn rows(count: usize) -> [(usize, f32); 2] {
    match count {
        1 => [(1, 16.0), (0, 0.0)],
        2 => [(2, 11.0), (0, 0.0)],
        3 => [(1, 11.5), (2, 7.0)],
        4 => [(2, 9.5), (2, 7.0)],
        5 => [(2, 10.0), (3, 7.0)],
        _ => [(count / 2, 8.5), (count.div_ceil(2), 7.0)],
    }
}

pub fn face(effect: &Descriptor) -> Face {
    let design = design(effect.id);
    let labels: Vec<String> = effect
        .params
        .iter()
        .map(|p| p.name.to_uppercase())
        .collect();
    let rows = rows(labels.len());
    let (upper, lower) = labels.split_at(rows[0].0.min(labels.len()));

    let row_width = |labels: &[String], radius: f32| {
        let widest = labels.iter().map(|l| cell_width(l, radius));
        widest.fold(0.0, f32::max) * labels.len() as f32
    };
    let title = design.lettering.apply(effect.name);
    let width = MIN_WIDTH
        .max(row_width(upper, rows[0].1) + 2.0 * MARGIN)
        .max(row_width(lower, rows[1].1) + 2.0 * MARGIN)
        .max(text_width(&title, SMALLEST_NAME_CAP) + 2.0 * MARGIN)
        .ceil();

    let mut builder = Builder::new(Vec2::new(width, LENGTH));
    let mut ink = design.ink;
    if let Some((finish, panel_ink)) = design.panel {
        let size = Vec2::new(width - 7.0, KNOBS_BOTTOM - KNOBS_TOP + 4.5);
        let y = (KNOBS_TOP + KNOBS_BOTTOM) / 2.0 - 0.5;
        let corner = (design.corner - 2.5).max(1.5);
        builder.plate(0.0, y, size, corner, 0.8, finish);
        ink = panel_ink;
    }

    // Leave as much space between the rows as above and below them together.
    let row_height = |radius: f32| 2.0 * radius + KNOB_CLEARANCE + LABEL_OFFSET + LABEL_CAP / 2.0;
    let used: f32 = rows
        .iter()
        .filter(|r| r.0 > 0)
        .map(|r| row_height(r.1))
        .sum();
    let spare = KNOBS_BOTTOM - KNOBS_TOP - used;
    let (mut top, gap) = if lower.is_empty() {
        (KNOBS_TOP + spare / 2.0, 0.0)
    } else {
        (KNOBS_TOP + spare / 4.0, spare / 2.0)
    };
    let mut param = 0;
    for (labels, (_, radius)) in [upper, lower].into_iter().zip(rows) {
        let pitch = (width - 2.0 * MARGIN) / labels.len().max(1) as f32;
        for (column, text) in labels.iter().enumerate() {
            let x = (column as f32 - (labels.len() - 1) as f32 / 2.0) * pitch;
            let y = top + KNOB_CLEARANCE + radius;
            builder.knob(x, y, radius, design.knob, Name { param, text }, ink);
            param += 1;
        }
        top += row_height(radius) + gap;
    }

    lower_deck(&mut builder, width, effect.id, &title, &design);
    builder.finish(THICKNESS, design.corner, design.finish)
}

/// Adds the glyph, name, light and footswitch.
pub fn lower_deck(builder: &mut Builder, width: f32, id: &str, title: &str, design: &Design) {
    let glyph_colors = [design.accent, design.accent2];
    let space = width - 2.0 * MARGIN;
    let wide = width >= WIDE && text_width(title, SMALLEST_NAME_CAP) < space - 40.0;
    let (name_x, name_space, switch_x) = if wide {
        let glyph = glyph::WIDTH * WIDE_GLYPH;
        let largest = (space - 40.0).max(glyph);
        let block = text_width(title, WIDE_NAME_CAP).clamp(glyph, largest);
        ((block - space) / 2.0 + 3.0, block, space / 2.0 - 15.0)
    } else {
        (0.0, space, 0.0)
    };
    let (largest_cap, scale, glyph_y, name_y) = if wide {
        (WIDE_NAME_CAP, WIDE_GLYPH, 85.0, 104.0)
    } else {
        (NAME_CAP, 1.0, 72.0, 83.0)
    };
    let cap = largest_cap.min(name_space / text_width(title, 1.0));

    if design.treads {
        let rubber = Finish::PowderCoat(Vec3::splat(0.012));
        for tread in 0..5 {
            let y = 98.0 + tread as f32 * 4.7;
            let size = Vec2::new(if wide { 34.0 } else { width - 14.0 }, 2.6);
            builder.plate(switch_x, y, size, 1.3, 0.9, rubber);
        }
    }
    glyph::inlay(builder, Vec2::new(name_x, glyph_y), scale, id, glyph_colors);
    builder.label(name_x, name_y, title, cap, design.ink);
    builder.led(switch_x, 91.5, 2.0, design.led);
    builder.footswitch(switch_x, 107.5, 6.3);
}
