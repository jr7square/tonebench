//! What lights up behind the tuner's glass. Lengths are millimetres from the
//! middle of the display, as on the unit itself.

use std::f32::consts::{FRAC_PI_2, TAU};

use eframe::egui::{
    Align, Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};

use super::needle::{Needle, name};
use crate::{
    app::style,
    gear::tuner::{DISPLAY_CORNER, DISPLAY_SIZE},
};

/// The light behind a note that is right.
const RIGHT: Color32 = Color32::from_rgb(22, 178, 84);
/// The middle lamp.
const MIDDLE: Color32 = Color32::from_rgb(104, 245, 150);
/// The other lamps.
const OFF: Color32 = Color32::from_rgb(255, 150, 40);
/// The note, and words in place of it.
const INK: Color32 = Color32::from_rgb(250, 246, 238);
const DIM: Color32 = Color32::from_rgb(176, 173, 166);
/// Lamps that are off.
const UNLIT: Color32 = Color32::from_rgb(38, 40, 43);
/// Height of capitals relative to the font size.
const CAPITAL: f32 = 0.727;
/// Lamps on each side of the middle one, for 50 cents.
const LAMPS: i32 = 5;
const LAMP_PITCH: f32 = 5.7;
/// Height of the middle lamp, and how far the outermost ones are below it.
const LAMPS_Y: f32 = -21.5;
const LAMPS_DROP: f32 = 5.0;
/// Middle and height of the letter.
const NOTE_Y: f32 = 6.0;
const NOTE_HEIGHT: f32 = 32.0;

/// The display on screen.
#[derive(Clone, Copy)]
pub struct Glass {
    pub center: Pos2,
    /// Points per millimetre.
    pub scale: f32,
}

impl Glass {
    pub fn at(self, x: f32, y: f32) -> Pos2 {
        self.center + vec2(x, y) * self.scale
    }

    pub fn rect(self, x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect::from_center_size(self.at(x, y), vec2(width, height) * self.scale)
    }

    /// The whole display.
    pub fn whole(self) -> Rect {
        self.rect(0.0, 0.0, DISPLAY_SIZE.x, DISPLAY_SIZE.y)
    }

    /// Where the lamps are.
    pub fn lamps(self) -> Rect {
        let width = (2 * LAMPS + 1) as f32 * LAMP_PITCH;
        let height = LAMPS_DROP + LAMP_PITCH;
        self.rect(0.0, LAMPS_Y + LAMPS_DROP / 2.0, width, height)
    }

    /// Font whose capitals have this height.
    pub fn font(self, capital: f32) -> FontId {
        style::strong(capital * self.scale / CAPITAL)
    }
}

/// Mixes towards `to`.
fn mix(from: Color32, to: Color32, share: f32) -> Color32 {
    from.lerp_to_gamma(to, share.clamp(0.0, 1.0))
}

/// Paints the lamps, and the note if there is one.
pub fn paint(painter: &Painter, glass: Glass, needle: &Needle) {
    let corner = DISPLAY_CORNER * glass.scale;
    // Darkens the paint of the recess into glass.
    painter.rect_filled(glass.whole(), corner, Color32::from_black_alpha(205));
    // The whole display is green when the note is right, to be seen from the
    // other end of the room.
    let green = needle.green * needle.glow;
    if green > 0.0 {
        backlight(painter, glass, green);
    }
    lamps(painter, glass, needle);
    if let Some(note) = needle.note {
        let ink = mix(INK, Color32::WHITE, needle.green).gamma_multiply(needle.glow);
        big_name(painter, glass, name(note), ink);
    }
}

/// Fills the display with light that is weaker towards its edges.
fn backlight(painter: &Painter, glass: Glass, strength: f32) {
    const STEPS: u32 = 8;
    let rect = glass.whole();
    let corner = DISPLAY_CORNER * glass.scale;
    painter.rect_filled(rect, corner, RIGHT.gamma_multiply(strength));
    let shade = Color32::from_black_alpha(120).gamma_multiply(strength);
    let mut mesh = Mesh::default();
    for (quarter, (x, y)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
        .into_iter()
        .enumerate()
    {
        let middle = rect.center() + vec2(x, y) * (rect.size() / 2.0 - Vec2::splat(corner));
        for step in 0..=STEPS {
            let angle = (quarter as f32 + step as f32 / STEPS as f32) * FRAC_PI_2;
            let edge = middle + vec2(angle.cos(), angle.sin()) * corner;
            for (reach, light) in [(1.0, 1.0), (0.9, 0.4), (0.72, 0.0)] {
                let at = rect.center() + (edge - rect.center()) * reach;
                mesh.colored_vertex(at, shade.gamma_multiply(light));
            }
        }
    }
    let count = mesh.vertices.len() as u32;
    for outer in (0..count).step_by(3) {
        for band in [outer, outer + 1] {
            let next = (band + 3) % count;
            mesh.add_triangle(band, next, band + 1);
            mesh.add_triangle(next, next + 1, band + 1);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// Place of a distance in cents among the lamps. Those near the middle stand for
/// less, where it matters more.
fn place(cents: f64) -> f32 {
    /// How quickly the lamps begin to stand for more, in cents.
    const BEND: f32 = 4.0;
    let cents = cents.clamp(-50.0, 50.0) as f32;
    let share = (cents.abs() / BEND).ln_1p() / (50.0 / BEND).ln_1p();
    share.copysign(cents) * LAMPS as f32
}

fn lamps(painter: &Painter, glass: Glass, needle: &Needle) {
    // In tune, only the middle one is lit.
    let position = place(needle.cents) * (1.0 - needle.green);
    let green = needle.green * needle.glow;
    for lamp in -LAMPS..=LAMPS {
        let side = lamp as f32 / LAMPS as f32;
        let center = glass.at(lamp as f32 * LAMP_PITCH, LAMPS_Y + LAMPS_DROP * side * side);
        let light = (1.0 - (position - lamp as f32).abs()).clamp(0.0, 1.0);
        let light = light * light * (3.0 - 2.0 * light) * needle.glow;
        let (color, radius) = if lamp == 0 { (MIDDLE, 2.8) } else { (OFF, 2.3) };
        let radius = radius * glass.scale;
        let unlit = if lamp == 0 {
            mix(UNLIT, MIDDLE, 0.22)
        } else {
            UNLIT
        };
        let unlit = mix(unlit, mix(RIGHT, Color32::BLACK, 0.35), green);
        if light > 0.0 {
            shine(
                painter,
                center,
                radius * 2.6,
                color.gamma_multiply(0.5 * light),
            );
        }
        painter.circle_filled(center, radius, mix(unlit, color, light));
        // A lens with a bright core.
        let core = mix(color, Color32::WHITE, 0.75).gamma_multiply(light);
        shine(painter, center, radius, core);
        let glint = center - vec2(0.35, 0.4) * radius;
        shine(painter, glint, radius * 0.5, Color32::from_white_alpha(46));
    }
}

/// Paints light that gets weaker away from its middle.
fn shine(painter: &Painter, center: Pos2, radius: f32, color: Color32) {
    const CORNERS: u32 = 32;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    for (reach, strength) in [(0.5, 0.35), (1.0, 0.0)] {
        for corner in 0..CORNERS {
            let angle = corner as f32 / CORNERS as f32 * TAU;
            let at = center + vec2(angle.cos(), angle.sin()) * radius * reach;
            mesh.colored_vertex(at, color.gamma_multiply(strength));
        }
    }
    for corner in 0..CORNERS {
        let next = (corner + 1) % CORNERS;
        let (inner, inner_next) = (1 + corner, 1 + next);
        let (outer, outer_next) = (inner + CORNERS, inner_next + CORNERS);
        mesh.add_triangle(0, inner, inner_next);
        mesh.add_triangle(inner, outer, inner_next);
        mesh.add_triangle(inner_next, outer, outer_next);
    }
    painter.add(Shape::mesh(mesh));
}

/// The letter in the middle, which stays there if a sharp is added.
fn big_name(painter: &Painter, glass: Glass, (letter, sharp): (char, bool), ink: Color32) {
    let middle = glass.at(0.0, NOTE_Y);
    let font = glass.font(NOTE_HEIGHT);
    let letter = painter.text(middle, Align2::CENTER_CENTER, letter, font, ink);
    if sharp {
        let left = letter.right() + 0.5 * glass.scale;
        let height = 13.0;
        let y = glass.at(0.0, NOTE_Y - (NOTE_HEIGHT - height) / 2.0).y;
        paint_sharp(painter, pos2(left, y), height * glass.scale, ink);
    }
}

/// Paints a sharp of the given height, with its left edge in the middle at
/// `left`, because the interface's font has no musical signs.
fn paint_sharp(painter: &Painter, left: Pos2, height: f32, color: Color32) {
    let at = |x: f32, y: f32| left + vec2(x, y) * height;
    let line = |points: Vec<Pos2>, width: f32| {
        painter.line(points, Stroke::new(width * height, color));
    };
    line(vec![at(0.17, -0.42), at(0.17, 0.5)], 0.09);
    line(vec![at(0.45, -0.5), at(0.45, 0.42)], 0.09);
    line(vec![at(0.0, -0.1), at(0.62, -0.24)], 0.14);
    line(vec![at(0.0, 0.24), at(0.62, 0.1)], 0.14);
}

/// Paints words in place of a note. `y` is where they begin.
pub fn message(painter: &Painter, glass: Glass, y: f32, title: &str, text: &str) {
    let lines = |y: f32, text: &str, capital: f32, color: Color32| {
        let mut job = LayoutJob::simple(
            text.to_owned(),
            glass.font(capital),
            color,
            (DISPLAY_SIZE.x - 8.0) * glass.scale,
        );
        job.halign = Align::Center;
        job.wrap = TextWrapping {
            max_rows: 3,
            ..job.wrap
        };
        let galley = painter.layout_job(job);
        painter.galley(glass.at(0.0, y), galley, color);
    };
    lines(y, title, 5.0, INK);
    lines(y + 10.0, text, 2.8, DIM);
}

/// Paints the light that the glass reflects.
pub fn reflection(painter: &Painter, glass: Glass) {
    let half = DISPLAY_SIZE / 2.0;
    let corners = [
        (-half.x + 1.0, -half.y),
        (8.0, -half.y),
        (-16.0, half.y),
        (-half.x + 1.0, half.y),
    ];
    let mut mesh = Mesh::default();
    for ((x, y), light) in corners.into_iter().zip([5, 9, 0, 0]) {
        mesh.colored_vertex(glass.at(x, y), Color32::from_white_alpha(light));
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lamps_tell_small_distances_apart() {
        assert_eq!(place(0.0), 0.0);
        assert_eq!(place(-50.0), -5.0);
        assert_eq!(place(80.0), 5.0);
        // As soon as a note is no longer in tune, the next lamp is lit.
        assert!((place(3.0) - 1.0).abs() < 0.1);
    }
}
