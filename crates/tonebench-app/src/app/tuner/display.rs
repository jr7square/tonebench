//! What lights up behind the tuner's glass. Lengths are millimetres from the
//! middle of the display, as on the unit itself.

use eframe::egui::{
    Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2,
    epaint::CubicBezierShape, pos2, vec2,
};

use super::needle::{Advice, Heard, Needle};
use crate::{
    app::{
        style,
        tuning::{Accidental, NoteName, Tuning},
    },
    gear::tuner::{DISPLAY_CORNER, DISPLAY_SIZE},
};

/// In tune.
const RIGHT: Color32 = Color32::from_rgb(104, 245, 150);
/// Not in tune.
const OFF: Color32 = Color32::from_rgb(255, 170, 66);
/// Captions.
const DIM: Color32 = Color32::from_rgb(150, 148, 142);
/// Lamps that are off.
const UNLIT: Color32 = Color32::from_rgb(23, 25, 27);
/// Height of capitals relative to the font size.
const CAPITAL: f32 = 0.727;
/// Half the width of the meter and the strobe.
const REACH: f32 = 101.0;
/// Lamps on each side of the middle one, for 50 cents.
const LAMPS: i32 = 25;
const METER_Y: f32 = 13.5;
const STROBE_Y: f32 = 23.5;
const NOTE_Y: f32 = -19.0;
const SIDE_X: f32 = 86.0;

/// The display on screen.
#[derive(Clone, Copy)]
pub struct Glass {
    pub center: Pos2,
    /// Points per millimetre.
    pub scale: f32,
}

/// What to say when there is no note.
pub struct Message<'a> {
    pub title: &'a str,
    pub text: &'a str,
}

impl Glass {
    pub fn at(self, x: f32, y: f32) -> Pos2 {
        self.center + vec2(x, y) * self.scale
    }

    pub fn rect(self, x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect::from_center_size(self.at(x, y), vec2(width, height) * self.scale)
    }

    /// Font whose capitals have this height.
    pub fn font(self, capital: f32) -> FontId {
        style::strong(capital * self.scale / CAPITAL)
    }

    /// Where a string's name is.
    pub fn string(self, index: usize, count: usize) -> Rect {
        let pitch = (2.0 * REACH / count as f32).min(34.0);
        let x = (index as f32 - (count - 1) as f32 / 2.0) * pitch;
        self.rect(x, 37.5, pitch - 4.0, 13.0)
    }
}

/// Mixes towards `to`.
fn mix(from: Color32, to: Color32, share: f32) -> Color32 {
    from.lerp_to_gamma(to, share.clamp(0.0, 1.0))
}

/// Paints the meter, and the note if there is one. `strobe` is off if the player
/// wants little movement.
pub fn paint(painter: &Painter, glass: Glass, needle: &Needle, tuning: &Tuning, strobe: bool) {
    // Darkens the paint of the recess into glass.
    let rect = glass.rect(0.0, 0.0, DISPLAY_SIZE.x, DISPLAY_SIZE.y);
    let shade = Color32::from_black_alpha(205);
    painter.rect_filled(rect, DISPLAY_CORNER * glass.scale, shade);
    let advice = needle.advice();
    let right = advice == Some(Advice::InTune);
    let color = if right { RIGHT } else { OFF };
    if right {
        wash(painter, glass, needle.glow);
    }
    meter(painter, glass, needle, color);
    if strobe {
        paint_strobe(painter, glass, needle, color);
    }
    if let (Some(heard), Some(advice)) = (needle.heard, advice) {
        note(painter, glass, needle, &heard, advice, tuning, color);
    }
}

/// Fills the display with light when the note is right, to be seen from the
/// other end of the room.
fn wash(painter: &Painter, glass: Glass, glow: f32) {
    let rect = glass.rect(0.0, 0.0, DISPLAY_SIZE.x, DISPLAY_SIZE.y);
    let corner = DISPLAY_CORNER * glass.scale;
    painter.rect_filled(rect, corner, RIGHT.gamma_multiply(0.13 * glow));
    // Rings that get weaker towards the middle.
    const RINGS: i32 = 16;
    let width = 0.5 * glass.scale;
    for ring in 0..RINGS {
        let inset = ring as f32 * width;
        let strength = (1.0 - ring as f32 / RINGS as f32).powi(3);
        let line = Stroke::new(width, RIGHT.gamma_multiply(0.75 * strength * glow));
        let corner = (corner - inset).max(0.0);
        painter.rect_stroke(rect.shrink(inset), corner, line, StrokeKind::Inside);
    }
}

fn meter(painter: &Painter, glass: Glass, needle: &Needle, color: Color32) {
    let pitch = REACH / LAMPS as f32;
    // Far from the string's note, the needle rests at the end.
    let cents = needle.distance().clamp(-50.0, 50.0) as f32;
    let position = cents / 50.0 * LAMPS as f32;
    for lamp in -LAMPS..=LAMPS {
        let distance = (position - lamp as f32).abs();
        let lit = (1.6 - distance).clamp(0.0, 1.0) * needle.glow;
        let height = match lamp {
            0 => 11.0,
            _ if lamp % 5 == 0 => 7.5,
            _ => 5.0,
        };
        let rect = glass.rect(lamp as f32 * pitch, METER_Y, pitch * 0.62, height);
        let unlit = if lamp == 0 {
            mix(UNLIT, RIGHT, 0.25)
        } else {
            mix(
                UNLIT,
                Color32::WHITE,
                if lamp % 5 == 0 { 0.12 } else { 0.04 },
            )
        };
        if lit > 0.0 {
            let halo = rect.expand(1.3 * glass.scale);
            painter.rect_filled(halo, 2.0 * glass.scale, color.gamma_multiply(0.2 * lit));
        }
        painter.rect_filled(rect, 0.6 * glass.scale, mix(unlit, color, lit));
    }
}

/// Bars that drift towards the side the note is off to, the faster the further.
fn paint_strobe(painter: &Painter, glass: Glass, needle: &Needle, color: Color32) {
    const PERIOD: f32 = 14.0;
    const HEIGHT: f32 = 6.0;
    /// Brightness over one period.
    const BAR: [(f32, f32); 4] = [(0.0, 0.0), (0.18, 1.0), (0.5, 1.0), (0.68, 0.0)];
    let color = mix(mix(UNLIT, Color32::WHITE, 0.08), color, needle.glow);
    let count = (REACH / PERIOD) as i32 + 1;
    let mut mesh = Mesh::default();
    for period in -count..=count {
        for (offset, light) in BAR {
            let x = (period as f32 + offset - 0.34 + needle.strobe as f32) * PERIOD;
            let edge = ((REACH - x.abs()) / 24.0).clamp(0.0, 1.0);
            let color = color.gamma_multiply(light * edge);
            let x = x.clamp(-REACH, REACH);
            for side in [-0.5, 0.5] {
                mesh.colored_vertex(glass.at(x, STROBE_Y + side * HEIGHT), color);
            }
        }
    }
    for i in (0..mesh.vertices.len() as u32 - 2).step_by(2) {
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i + 1, i + 2, i + 3);
    }
    painter.add(Shape::mesh(mesh));
}

fn note(
    painter: &Painter,
    glass: Glass,
    needle: &Needle,
    heard: &Heard,
    advice: Advice,
    tuning: &Tuning,
    color: Color32,
) {
    let glow = needle.glow;
    let ink = if advice == Advice::InTune {
        RIGHT
    } else {
        Color32::from_rgb(250, 246, 238)
    };
    let name = heard.name(tuning);
    big_name(painter, glass, name, ink.gamma_multiply(glow), glow);

    for (side, wanted) in [(-1.0, Advice::Up), (1.0, Advice::Down)] {
        let lit = advice == wanted || advice == Advice::InTune;
        let tip = glass.at(side * 38.0, NOTE_Y);
        let base = vec2(side * 13.0, 0.0) * glass.scale;
        let half = vec2(0.0, 8.5) * glass.scale;
        let points = vec![tip, tip + base + half, tip + base - half];
        let color = if lit {
            mix(UNLIT, color, glow)
        } else {
            mix(UNLIT, Color32::WHITE, 0.03)
        };
        painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
    }

    let words = match (advice, heard.wanted(tuning)) {
        (Advice::InTune, _) => "IN TUNE".to_owned(),
        (Advice::Up, None) => "TUNE UP".to_owned(),
        (Advice::Down, None) => "TUNE DOWN".to_owned(),
        (Advice::Up, Some(name)) => format!("TUNE UP TO {name}"),
        (Advice::Down, Some(name)) => format!("TUNE DOWN TO {name}"),
    };
    let center = Align2::CENTER_CENTER;
    let color = color.gamma_multiply(glow);
    painter.text(glass.at(0.0, 2.5), center, words, glass.font(4.6), color);

    let ink = Color32::from_rgb(250, 246, 238).gamma_multiply(glow);
    let dim = DIM.gamma_multiply(glow);
    let (distance, unit) = if heard.away == 0 {
        (needle.cents, "cents")
    } else {
        (needle.distance() / 100.0, "semitones")
    };
    // Rounded first, so that there is no minus zero.
    let distance = (distance * 10.0).round() / 10.0 + 0.0;
    let distance = format!("{distance:+.1}").replace('-', "\u{2212}");
    let frequency = format!("{:.1}", heard.frequency);
    for (x, value, unit) in [(-SIDE_X, frequency, "Hz"), (SIDE_X, distance, unit)] {
        let (above, below) = (glass.at(x, NOTE_Y - 2.0), glass.at(x, NOTE_Y + 8.0));
        painter.text(above, center, value, glass.font(7.0), ink);
        painter.text(below, center, unit, glass.font(3.0), dim);
    }
}

/// The letter in the middle, with its accidental and octave beside it.
fn big_name(painter: &Painter, glass: Glass, name: NoteName, ink: Color32, glow: f32) {
    let middle = glass.at(0.0, NOTE_Y);
    let letter = name.letter.to_string();
    let letter = painter.text(middle, Align2::CENTER_CENTER, letter, glass.font(29.0), ink);
    let right = letter.right() + 0.5 * glass.scale;
    let below = pos2(right, glass.at(0.0, NOTE_Y + 11.0).y);
    let side = Align2::LEFT_CENTER;
    let sign = pos2(right + 1.5 * glass.scale, glass.at(0.0, NOTE_Y - 8.0).y);
    paint_accidental(painter, sign, 13.0 * glass.scale, name.accidental, ink);
    let dim = DIM.gamma_multiply(glow);
    painter.text(below, side, name.octave.to_string(), glass.font(7.0), dim);
}

/// Paints a sharp or flat of the given height, with its left edge in the middle
/// at `left`.
fn paint_accidental(
    painter: &Painter,
    left: Pos2,
    height: f32,
    accidental: Accidental,
    color: Color32,
) {
    let at = |x: f32, y: f32| left + vec2(x, y) * height;
    let line = |points: Vec<Pos2>, width: f32| {
        painter.line(points, Stroke::new(width * height, color));
    };
    match accidental {
        Accidental::Natural => {}
        Accidental::Sharp => {
            line(vec![at(0.17, -0.42), at(0.17, 0.5)], 0.075);
            line(vec![at(0.43, -0.5), at(0.43, 0.42)], 0.075);
            line(vec![at(0.0, -0.1), at(0.6, -0.24)], 0.13);
            line(vec![at(0.0, 0.24), at(0.6, 0.1)], 0.13);
        }
        Accidental::Flat => {
            line(vec![at(0.05, -0.5), at(0.05, 0.47)], 0.085);
            let bowl = CubicBezierShape::from_points_stroke(
                [
                    at(0.05, 0.02),
                    at(0.36, -0.2),
                    at(0.62, 0.12),
                    at(0.05, 0.44),
                ],
                false,
                Color32::TRANSPARENT,
                Stroke::new(0.12 * height, color),
            );
            painter.add(bowl);
        }
    }
}

/// Paints a string's name. `number` is what guitarists call it.
pub fn string(
    painter: &Painter,
    glass: Glass,
    rect: Rect,
    (name, number): (NoteName, usize),
    state: StringState,
) {
    let corner = 2.4 * glass.scale;
    let StringState {
        lit,
        tuned,
        pinned,
        pointed,
    } = state;
    let base = if tuned { RIGHT } else { DIM };
    let fill = if tuned {
        RIGHT.gamma_multiply(0.16)
    } else {
        mix(UNLIT, Color32::WHITE, if pointed { 0.1 } else { 0.0 })
    };
    painter.rect_filled(rect, corner, fill);
    let line = if pinned { Color32::WHITE } else { base };
    let strength = (0.22 + lit).min(1.0).max(if pinned { 0.8 } else { 0.0 });
    let line = Stroke::new(
        (0.35 + 0.5 * lit) * glass.scale,
        line.gamma_multiply(strength),
    );
    painter.rect_stroke(rect, corner, line, StrokeKind::Inside);
    let ink = mix(base, if tuned { RIGHT } else { Color32::WHITE }, lit);
    let letter = name.letter.to_string();
    let center = Align2::CENTER_CENTER;
    let letter = painter.text(rect.center(), center, letter, glass.font(5.4), ink);
    let sign = pos2(
        letter.right() + 0.5 * glass.scale,
        rect.center().y - 1.0 * glass.scale,
    );
    paint_accidental(painter, sign, 4.4 * glass.scale, name.accidental, ink);
    let inset = vec2(1.8, 2.0) * glass.scale;
    let corner = rect.left_top() + inset;
    let small = glass.font(2.0);
    let dim = base.gamma_multiply(0.8);
    painter.text(corner, Align2::LEFT_TOP, number.to_string(), small, dim);
    if tuned {
        let at = rect.right_top() + vec2(-4.0, 3.6) * glass.scale;
        let point = |x: f32, y: f32| at + Vec2::new(x, y) * glass.scale;
        let check = vec![point(-1.4, 0.0), point(-0.4, 1.0), point(1.5, -1.2)];
        painter.line(check, Stroke::new(0.55 * glass.scale, RIGHT));
    }
}

/// How a string's name looks.
#[derive(Clone, Copy)]
pub struct StringState {
    /// How brightly it is lit as the string being played.
    pub lit: f32,
    pub tuned: bool,
    /// Whether the player has chosen it.
    pub pinned: bool,
    /// Whether the pointer or the keyboard is on it.
    pub pointed: bool,
}

/// Paints words in place of a note.
pub fn message(painter: &Painter, glass: Glass, message: &Message<'_>, strength: f32) {
    let center = Align2::CENTER_CENTER;
    let ink = Color32::from_rgb(250, 246, 238).gamma_multiply(0.92 * strength);
    let at = glass.at(0.0, -23.0);
    painter.text(at, center, message.title, glass.font(9.0), ink);
    let dim = DIM.gamma_multiply(strength);
    let at = glass.at(0.0, -9.5);
    painter.text(at, center, message.text, glass.font(3.4), dim);
}

/// Paints a caption at the top of the display.
pub fn caption(painter: &Painter, glass: Glass, x: f32, side: Align2, text: &str, bright: bool) {
    let color = if bright { Color32::WHITE } else { DIM };
    painter.text(glass.at(x, -41.0), side, text, glass.font(3.4), color);
}

/// Paints the light that the glass reflects.
pub fn reflection(painter: &Painter, glass: Glass) {
    let half = DISPLAY_SIZE / 2.0;
    let corners = [
        (-half.x + 2.0, -half.y),
        (-30.0, -half.y),
        (-78.0, half.y),
        (-half.x + 2.0, half.y),
    ];
    let mut mesh = Mesh::default();
    for ((x, y), light) in corners.into_iter().zip([5, 9, 0, 0]) {
        mesh.colored_vertex(glass.at(x, y), Color32::from_white_alpha(light));
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}
