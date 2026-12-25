//! The amp head and speaker cabinet: covered boxes with a window and a metal
//! control panel. They are small for their kind, so they share a board
//! with pedals.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::builder::{Builder, KNOB_CLEARANCE, LABEL_OFFSET, Name, cell_width, text_width};
use super::design::rgb;
use super::is_switch;
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

const AMP: Art = Art {
    name: "amp",
    source: include_str!("amp.wgsl"),
};
const CABINET: Art = Art {
    name: "cabinet",
    source: include_str!("cabinet.wgsl"),
};
/// `amp.wgsl` and `cabinet.wgsl` leave room for these.
const BORDER: f32 = 11.0;
const PANEL_HEIGHT: f32 = 40.0;
/// Panel space at each end, for the lamp and the switch.
const PANEL_END: f32 = 32.0;
const NAME_CAP: f32 = 4.6;

pub fn amp(effect: &Descriptor) -> Face {
    face(effect, Vec2::new(236.0, 148.0), AMP)
}

pub fn cabinet(effect: &Descriptor) -> Face {
    face(effect, Vec2::new(196.0, 208.0), CABINET)
}

fn face(effect: &Descriptor, smallest: Vec2, art: Art) -> Face {
    let metal = Finish::BrushedMetal(rgb(0x2B2A2C));
    let ink = rgb(0xFFF0D2);

    let labels: Vec<String> = effect
        .params
        .iter()
        .map(|p| p.name.to_uppercase())
        .collect();
    let radius = if labels.len() <= 4 { 9.5 } else { 8.0 };
    // Long names may reach under neighbours with short ones, but not past the ends.
    let cells: Vec<f32> = labels.iter().map(|l| cell_width(l, radius)).collect();
    let between = cells.windows(2).map(|pair| (pair[0] + pair[1]) / 2.0);
    let ends = [cells.first(), cells.last()].into_iter().flatten().copied();
    let knob = 2.0 * (radius + KNOB_CLEARANCE);
    let cell = between.chain(ends).fold(knob, f32::max);
    let title = effect.name.to_uppercase();
    let badge = Vec2::new(text_width(&title, NAME_CAP) * 1.35 + 12.0, 13.0);
    let ends = 2.0 * (BORDER + PANEL_END);
    let width = smallest
        .x
        .max(cell * labels.len() as f32 + ends)
        .max(badge.x + 2.0 * BORDER + 16.0)
        .ceil();
    let size = Vec2::new(width, smallest.y);
    let mut builder = Builder::new(size);

    // The art shows what is behind the window; its frame matches this one.
    let grille = Vec2::new(
        width - 2.0 * BORDER,
        size.y - 2.0 * BORDER - PANEL_HEIGHT - 6.0,
    );
    let badge_y = BORDER + grille.y - badge.y / 2.0 - 1.0;
    builder.plate(0.0, badge_y, badge, 2.5, 1.4, metal);
    let name = (Font::Michroma, Print::Foil, rgb(0xF0CB84));
    builder.title((0.0, badge_y), &title, NAME_CAP, name);

    let panel = Vec2::new(grille.x, PANEL_HEIGHT);
    let panel_y = size.y - BORDER - PANEL_HEIGHT / 2.0;
    builder.plate(0.0, panel_y, panel, 3.0, 0.8, metal);
    builder.screws(0.0, panel_y, panel);
    let pitch = ((width - ends) / labels.len().max(1) as f32).min(34.0);
    let knob_y = panel_y - LABEL_OFFSET / 2.0 - 0.6;
    for (param, text) in labels.iter().enumerate() {
        let x = (param as f32 - (labels.len() - 1) as f32 / 2.0) * pitch;
        let name = Name { param, text };
        if is_switch(&effect.params[param]) {
            builder.toggle(x, knob_y, name, ink);
        } else {
            builder.knob(
                x,
                knob_y,
                radius,
                KnobStyle::Capped(rgb(0xE2B468)),
                name,
                ink,
            );
        }
    }
    let end_x = (panel.x - PANEL_END) / 2.0;
    builder.led(-end_x, panel_y, 3.2, rgb(0xFF7A1F));
    builder.footswitch(end_x, panel_y, 6.0);

    builder.finish_with(60.0, 9.0, Finish::Tolex(rgb(0x1D1C1F)), art)
}
