//! The amp head and speaker cabinet: covered boxes with a cloth front and a
//! metal control panel. They are small for their kind, so they share a board
//! with pedals.

use glam::Vec2;
use tonebench_dsp::Descriptor;

use super::builder::{Builder, LABEL_OFFSET, Name, cell_width, text_width};
use super::design::rgb;
use super::{glyph, is_switch};
use crate::scene::{Face, Finish, KnobStyle};

const TEAL: u32 = 0x1C4347;
const BORDER: f32 = 11.0;
const PANEL_HEIGHT: f32 = 40.0;
/// Panel space at each end, for the lamp and the switch.
const PANEL_END: f32 = 32.0;
const NAME_CAP: f32 = 5.5;

pub fn amp(effect: &Descriptor) -> Face {
    face(effect, Vec2::new(236.0, 148.0), false)
}

pub fn cabinet(effect: &Descriptor) -> Face {
    face(effect, Vec2::new(196.0, 208.0), true)
}

fn face(effect: &Descriptor, smallest: Vec2, speakers: bool) -> Face {
    let ivory = Finish::PowderCoat(rgb(0xEDE3CC));
    let cloth = Finish::GrilleCloth(rgb(0xC9B992));
    let metal = Finish::BrushedMetal(rgb(0xD6D2C8));
    let ink = rgb(0x17282B);

    let labels: Vec<String> = effect
        .params
        .iter()
        .map(|p| p.name.to_uppercase())
        .collect();
    let radius = if labels.len() <= 4 { 9.5 } else { 8.0 };
    let cell = labels
        .iter()
        .map(|l| cell_width(l, radius))
        .fold(0.0, f32::max);
    let title = effect.name.to_uppercase();
    let badge = Vec2::new(text_width(&title, NAME_CAP) + 12.0, 13.0);
    let ends = 2.0 * (BORDER + PANEL_END);
    let width = smallest
        .x
        .max(cell * labels.len() as f32 + ends)
        .max(badge.x + 2.0 * BORDER + 16.0)
        .ceil();
    let size = Vec2::new(width, smallest.y);
    let mut builder = Builder::new(size);

    // Cloth front with ivory piping.
    let grille = Vec2::new(
        width - 2.0 * BORDER,
        size.y - 2.0 * BORDER - PANEL_HEIGHT - 6.0,
    );
    let grille_y = BORDER + grille.y / 2.0;
    builder.plate(0.0, grille_y, grille, 5.0, 0.8, ivory);
    let opening = grille - Vec2::splat(3.0);
    builder.plate(0.0, grille_y, opening, 3.5, -2.0, cloth);
    if !speakers {
        let teal = [rgb(TEAL); 2];
        let center = Vec2::new(0.0, grille_y - 7.0);
        glyph::inlay(&mut builder, center, 2.6, effect.id, teal);
    } else {
        // The cloth sinks a little where there is no baffle behind it.
        let across = opening.y - 12.0;
        let count = (opening.x / (across + 6.0)).floor().max(1.0);
        for i in 0..count as usize {
            let x = (i as f32 - (count - 1.0) / 2.0) * (opening.x / count);
            let shades = [(1.0, 0xA89770), (0.93, 0xB9A880), (0.34, 0xA89770)];
            for (scale, color) in shades {
                let d = across * scale;
                let finish = Finish::GrilleCloth(rgb(color));
                builder.plate(x, grille_y, Vec2::splat(d), d / 2.0, -2.4, finish);
            }
        }
    }
    let badge_x = (badge.x - grille.x) / 2.0 + 8.0;
    let badge_y = BORDER + grille.y - badge.y / 2.0 - 8.0;
    builder.plate(badge_x, badge_y, badge, 2.5, 1.0, metal);
    builder.label(badge_x, badge_y, &title, NAME_CAP, ink);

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
            builder.knob(x, knob_y, radius, KnobStyle::Bakelite, name, ink);
        }
    }
    let end_x = (panel.x - PANEL_END) / 2.0;
    builder.led(-end_x, panel_y, 3.2, rgb(0xFF7A1F));
    builder.footswitch(end_x, panel_y, 6.0);

    builder.finish(60.0, 9.0, Finish::Tolex(rgb(TEAL)))
}
