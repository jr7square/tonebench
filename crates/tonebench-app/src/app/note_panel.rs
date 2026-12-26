//! Buttons for note lengths and for tapping, drawn like the lit push buttons and
//! switches of a real delay.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Mesh, Pos2, Rect, Response, Role, Sense, Shape, Stroke,
    StrokeKind, Ui, WidgetInfo, pos2, vec2,
};

use super::{
    keys::{self, Command},
    notes::{Feel, Note},
    style,
    tempo::name,
};

/// The lengths that nearly every song is played with. They come first.
pub const USUAL: [Note; 4] = [
    note(4, Feel::Straight),
    note(4, Feel::Dotted),
    note(8, Feel::Straight),
    Note::DOTTED_EIGHTH,
];

const fn note(division: u8, feel: Feel) -> Note {
    Note { division, feel }
}

/// What the player chose in a [`panel`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    /// Keep the time as it is, whatever the tempo.
    Free,
    /// Follow the tempo at this note length.
    Note(Note),
    /// Tapped the tempo.
    Tap,
}

/// Width of a [`panel`].
pub const WIDTH: f32 = 276.0;
/// Height of a [`panel`].
pub const HEIGHT: f32 = LARGE + 2.0 * SMALL + LAST + 3.0 * SPACE;
const LARGE: f32 = 50.0;
const SMALL: f32 = 25.0;
const LAST: f32 = 32.0;
const SPACE: f32 = 4.0;
/// Buttons in a row of the less usual lengths.
const COLUMNS: usize = 7;

const INK: Color32 = Color32::from_rgb(38, 22, 6);

/// All note lengths, free time and a button to tap with. `light` is how bright the
/// beat is. With `focus`, the keyboard goes to what is chosen.
pub fn panel(ui: &mut Ui, current: Option<Note>, light: f32, focus: bool) -> Option<Pick> {
    let mut pick = None;
    let (rect, _) = ui.allocate_exact_size(vec2(WIDTH, HEIGHT), Sense::hover());
    let mut top = rect.top();
    let mut row = |height: f32, count: usize| {
        let width = (rect.width() + SPACE) / count as f32;
        let y = top;
        top += height + SPACE;
        move |column: usize| {
            let at = pos2(rect.left() + column as f32 * width, y);
            Rect::from_min_size(at, vec2(width - SPACE, height))
        }
    };
    let place = row(LARGE, USUAL.len());
    for (column, note) in USUAL.into_iter().enumerate() {
        let chosen = current == Some(note);
        let button = note_button(ui, place(column), note, chosen);
        if chosen && focus {
            button.request_focus();
        }
        if button.clicked() {
            pick = Some(Pick::Note(note));
        }
    }
    let rest: Vec<_> = Note::all().filter(|note| !USUAL.contains(note)).collect();
    for notes in rest.chunks(COLUMNS) {
        let place = row(SMALL, COLUMNS);
        for (column, note) in notes.iter().enumerate() {
            let chosen = current == Some(*note);
            let button = push_button(ui, place(column), &name(*note), Some(chosen));
            text(
                ui,
                button.rect,
                &note.to_string(),
                11.0,
                ink(&button, chosen),
            );
            if chosen && focus {
                button.request_focus();
            }
            if button.on_hover_text(name(*note)).clicked() {
                pick = Some(Pick::Note(*note));
            }
        }
    }
    let place = row(LAST, 2);
    let free = free_button(ui, place(0), current.is_none());
    if current.is_none() && focus {
        free.request_focus();
    }
    if free.clicked() {
        pick = Some(Pick::Free);
    }
    let tap = push_button(ui, place(1), "Tap tempo here", None);
    let lamp_at = pos2(tap.rect.center().x - 34.0, tap.rect.center().y);
    lamp(ui.painter(), lamp_at, 3.8, light);
    text(
        ui,
        tap.rect.translate(vec2(8.0, 0.0)),
        "Tap tempo",
        12.5,
        style::TEXT,
    );
    if is_tapped(ui, &tap) {
        pick = Some(Pick::Tap);
    }
    pick
}

/// Whether a button to tap with was used. Reacting to the press, not the release,
/// keeps time with the finger.
pub fn is_tapped(ui: &Ui, button: &Response) -> bool {
    let pressed = button.contains_pointer() && ui.input(|i| i.pointer.primary_pressed());
    let from_keyboard = button.clicked() && !ui.input(|i| i.pointer.any_click());
    pressed || from_keyboard
}

/// The button for time that has nothing to do with the tempo.
pub fn free_button(ui: &Ui, rect: Rect, chosen: bool) -> Response {
    let button = push_button(ui, rect, "Free time", Some(chosen));
    let label = if rect.width() > 70.0 {
        "Free time"
    } else {
        "Free"
    };
    text(ui, rect, label, 12.5, ink(&button, chosen));
    button.on_hover_ui(|ui| style::hint(ui, "Set with the knob, whatever the tempo", ""))
}

/// A button with a drawn note and its name.
pub fn note_button(ui: &Ui, rect: Rect, note: Note, chosen: bool) -> Response {
    let button = push_button(ui, rect, &name(note), Some(chosen));
    let color = ink(&button, chosen);
    let size = (rect.height() * 0.23).clamp(9.5, 12.0);
    let label = if rect.width() > 60.0 {
        name(note)
    } else {
        note.to_string()
    };
    let edge = (rect.height() * 0.12).max(4.0);
    let below = rect.bottom() - edge - size * 0.5;
    // From the tip of the stem to the lower end of the head.
    let tall = below - size * 0.5 - edge - rect.top();
    let scale = (tall / 18.0).clamp(0.5, 1.7);
    let head = pos2(
        rect.center().x - 2.0 * scale,
        below - size * 0.5 - 4.2 * scale,
    );
    paint_note(ui.painter(), head, note, scale, color);
    let line = Rect::from_center_size(pos2(rect.center().x, below), vec2(rect.width(), size));
    text(ui, line, &label, size, color);
    button.on_hover_text(name(note))
}

/// A plain button with a word on it, lit while what it stands for is chosen.
pub fn word_button(ui: &Ui, rect: Rect, label: &str, word: &str, chosen: bool) -> Response {
    let button = push_button(ui, rect, label, Some(chosen));
    text(ui, rect, word, 12.0, ink(&button, chosen));
    button
}

/// The button to tap with in the top bar.
pub fn tap_button(ui: &mut Ui, label: &str, light: f32) -> Response {
    let font = style::strong(13.0);
    let galley = (ui.painter()).layout_no_wrap(label.to_owned(), font, style::TEXT);
    let size = vec2(galley.size().x + 40.0, 30.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let button = push_button(ui, rect, "Tap tempo", None);
    let painter = ui.painter();
    lamp(
        painter,
        pos2(rect.left() + 15.0, rect.center().y),
        3.8,
        light,
    );
    let at = pos2(rect.left() + 28.0, rect.center().y - galley.size().y / 2.0);
    painter.galley(at, galley, style::TEXT);
    button.on_hover_ui(|ui| {
        style::hint(
            ui,
            "Click on the beat to set the tempo",
            &keys::label(Command::Tap),
        );
    })
}

fn text(ui: &Ui, rect: Rect, text: &str, size: f32, color: Color32) {
    let font = style::strong(size);
    (ui.painter()).text(rect.center(), Align2::CENTER_CENTER, text, font, color);
}

fn ink(button: &Response, chosen: bool) -> Color32 {
    match (chosen, button.hovered()) {
        (true, _) => INK,
        (false, true) => Color32::WHITE,
        (false, false) => Color32::from_rgb(206, 201, 191),
    }
}

/// A push button of dark plastic, with a light behind it while it is `chosen`.
/// Without that, it is one that only acts. `label` is for screen readers.
pub fn push_button(ui: &Ui, rect: Rect, label: &str, chosen: Option<bool>) -> Response {
    let id = ui.scope_id().with(("push", label));
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| match chosen {
        Some(chosen) => WidgetInfo::selected(Role::Button, true, chosen, label),
        None => WidgetInfo::labeled(Role::Button, true, label),
    });
    let down = response.is_pointer_button_down_on();
    let lit = chosen == Some(true);
    let painter = ui.painter();
    if lit {
        for (reach, strength) in [(4.0, 0.10), (2.0, 0.18)] {
            let glow = style::ACCENT.gamma_multiply(strength);
            painter.rect_filled(rect.expand(reach), 7.0 + reach, glow);
        }
    }
    let colors = match (lit, response.hovered()) {
        (true, false) => [
            Color32::from_rgb(255, 199, 112),
            Color32::from_rgb(224, 138, 44),
        ],
        (true, true) => [
            Color32::from_rgb(255, 211, 136),
            Color32::from_rgb(235, 152, 58),
        ],
        (false, true) => [Color32::from_rgb(82, 84, 90), Color32::from_rgb(52, 53, 58)],
        (false, false) => [Color32::from_rgb(66, 68, 74), Color32::from_rgb(40, 41, 45)],
    };
    raised(painter, rect, 6, colors, down);
    if response.has_focus() {
        let ring = Stroke::new(2.0, style::ACCENT);
        painter.rect_stroke(rect.expand(2.0), 8, ring, StrokeKind::Outside);
    }
    response
}

/// Paints something that stands out from what it is on and is lit from above, or
/// has been pushed in.
pub fn raised(
    painter: &egui::Painter,
    rect: Rect,
    corner: u8,
    [top, bottom]: [Color32; 2],
    down: bool,
) {
    let socket = Color32::from_rgb(6, 6, 7);
    painter.rect_filled(rect, corner, socket);
    let mut face = rect.shrink(1.0);
    if down {
        face = face.with_min_y(face.top() + 1.0);
    } else {
        face = face.with_max_y(face.bottom() - 1.5);
    }
    let (top, bottom) = if down {
        (bottom.gamma_multiply(0.85), bottom)
    } else {
        (top, bottom)
    };
    painter.rect_filled(face, corner, bottom);
    // The corners stay in one colour each, as a gradient cannot be round.
    let round = f32::from(corner) * 0.5;
    let upper = face.with_max_y(face.top() + 2.0 * round + 2.0);
    let corners = CornerRadius {
        sw: 0,
        se: 0,
        ..CornerRadius::same(corner)
    };
    painter.rect_filled(upper, corners, top);
    let slope = face
        .with_min_y(face.top() + 2.0 * round)
        .with_max_y(face.bottom() - 2.0 * round);
    let mut mesh = Mesh::default();
    for (at, color) in [
        (slope.left_top(), top),
        (slope.right_top(), top),
        (slope.right_bottom(), bottom),
        (slope.left_bottom(), bottom),
    ] {
        mesh.colored_vertex(at, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
    if !down {
        let edge = Stroke::new(1.0, Color32::from_white_alpha(46));
        let inset = f32::from(corner) * 0.8;
        let span = (face.left() + inset)..=(face.right() - inset);
        painter.hline(span, face.top() + 0.5, edge);
    }
}

/// A small lamp, from dark to fully lit.
pub fn lamp(painter: &egui::Painter, at: Pos2, radius: f32, light: f32) {
    let glow = style::ACCENT.gamma_multiply(light * 0.22);
    painter.circle_filled(at, radius * 2.3, glow);
    painter.circle_filled(at, radius * 1.6, glow);
    painter.circle_filled(at, radius + 1.0, Color32::from_rgb(8, 7, 6));
    let dark = Color32::from_rgb(84, 54, 22);
    painter.circle_filled(at, radius, dark.lerp_to_gamma(style::ACCENT, light));
    let sparkle = Color32::from_white_alpha((60.0 + 150.0 * light) as u8);
    let offset = vec2(0.26, 0.32) * radius;
    painter.circle_filled(at - offset, radius * 0.29, sparkle);
}

/// Draws a note with the middle of its head at `at`, 18 points high at a scale of 1.
pub fn paint_note(painter: &egui::Painter, at: Pos2, note: Note, scale: f32, color: Color32) {
    const HEAD: egui::Vec2 = vec2(3.7, 2.7);
    const STEM: f32 = 14.0;
    let lean = egui::emath::Rot2::from_angle(-0.35);
    let head = (0..20).map(|i| {
        let angle = i as f32 / 20.0 * std::f32::consts::TAU;
        at + lean * (HEAD * egui::Vec2::angled(angle)) * scale
    });
    let hollow = note.division <= 2;
    let (fill, line) = if hollow {
        (Color32::TRANSPARENT, 1.4)
    } else {
        (color, 0.8)
    };
    let stroke = Stroke::new(line * scale, color);
    painter.add(Shape::convex_polygon(head.collect(), fill, stroke));
    match note.feel {
        Feel::Straight => {}
        Feel::Dotted => {
            painter.circle_filled(at + vec2(7.6, -0.6) * scale, 1.5 * scale, color);
        }
        Feel::Triplet => {
            let place = at + vec2(-4.0, -9.0) * scale;
            let font = style::strong(8.0 * scale);
            painter.text(place, Align2::CENTER_CENTER, "3", font, color);
        }
    }
    if note.division == 1 {
        return;
    }
    let foot = at + vec2(HEAD.x - 0.3, -0.8) * scale;
    let top = foot - vec2(0.0, STEM) * scale;
    let stroke = Stroke::new(1.2 * scale, color);
    painter.line_segment([foot, top], stroke);
    let flags = note.division.ilog2().saturating_sub(2);
    for flag in 0..flags {
        let from = top + vec2(0.0, flag as f32 * 3.4) * scale;
        let points = [
            vec2(0.0, 0.0),
            vec2(1.2, 2.4),
            vec2(4.0, 4.2),
            vec2(4.2, 6.6),
        ];
        painter.line(points.map(|offset| from + offset * scale).to_vec(), stroke);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_length_has_a_button() {
        let rest = Note::all().count() - USUAL.len();
        assert_eq!(rest, 2 * COLUMNS);
        assert!(
            USUAL
                .iter()
                .all(|usual| Note::all().any(|note| note == *usual))
        );
    }
}
