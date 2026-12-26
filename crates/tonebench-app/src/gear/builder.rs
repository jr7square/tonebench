//! Places parts and measures lettering.

use std::f32::consts::PI;

use glam::{Vec2, Vec3};

use crate::scene::{Art, Face, Finish, Font, KnobStyle, Part, PartKind, Print};

/// Capital height of knob labels.
pub const LABEL_CAP: f32 = 2.4;
/// Free space around a knob for its scale marks and fingertips.
pub const KNOB_CLEARANCE: f32 = 3.0;
/// From the edge of a knob to the middle of its label.
pub const LABEL_OFFSET: f32 = 4.8;
/// Space a toggle switch takes up.
pub const TOGGLE_RADIUS: f32 = 6.4;
const ON_CAP: f32 = 1.9;
/// Jack position relative to the centre. The same everywhere, so cables
/// between neighbours run level.
const JACK_Y: f32 = -20.0;

/// Generous estimate of printed width, because the font is the renderer's
/// choice.
pub fn text_width(text: &str, cap_height: f32) -> f32 {
    let caps: f32 = text
        .chars()
        .map(|c| match c {
            'I' | 'i' | 'l' | 'j' | ' ' | '.' | ',' | '\'' | '-' | '/' => 0.55,
            'M' | 'W' | 'm' | 'w' => 1.4,
            c if c.is_ascii() => 1.08,
            _ => 1.5,
        })
        .sum();
    caps * cap_height
}

/// Width a knob and its label need, including the gap to the next one.
pub fn cell_width(label: &str, radius: f32) -> f32 {
    (text_width(label, LABEL_CAP) + 2.5).max(2.0 * radius + 2.0 * KNOB_CLEARANCE)
}

/// Collects parts using coordinates measured from the top centre.
pub struct Builder {
    size: Vec2,
    parts: Vec<Part>,
}

impl Builder {
    pub fn new(size: Vec2) -> Self {
        let mut builder = Self::without_jacks(size);
        for output in [false, true] {
            builder.jack(size.y / 2.0 + JACK_Y, output);
        }
        builder
    }

    pub fn without_jacks(size: Vec2) -> Self {
        Self {
            size,
            parts: Vec::new(),
        }
    }

    pub fn jack(&mut self, y: f32, output: bool) {
        let edge = self.size.x / 2.0;
        let x = if output { edge } else { -edge };
        self.add(x, y, PartKind::Jack { output });
    }

    fn add(&mut self, x: f32, y: f32, kind: PartKind) {
        self.parts.push(Part {
            center: Vec2::new(x, y - self.size.y / 2.0),
            kind,
        });
    }

    pub fn plate(&mut self, x: f32, y: f32, size: Vec2, corner: f32, height: f32, finish: Finish) {
        self.add(
            x,
            y,
            PartKind::Plate {
                size,
                corner,
                height,
                finish,
            },
        );
    }

    /// Screws just inside the corners of a plate.
    pub fn screws(&mut self, x: f32, y: f32, plate: Vec2) {
        let reach = plate / 2.0 - Vec2::splat(4.0);
        for (i, (sx, sy)) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
            .into_iter()
            .enumerate()
        {
            self.add(
                x + sx * reach.x,
                y + sy * reach.y,
                PartKind::Screw {
                    radius: 1.6,
                    // Nobody lines up screw slots by hand.
                    angle: 0.4 + 1.9 * i as f32,
                },
            );
        }
    }

    pub fn label(&mut self, x: f32, y: f32, text: &str, cap_height: f32, ink: Vec3) {
        self.add(
            x,
            y,
            PartKind::Label {
                text: text.to_owned(),
                cap_height,
                ink,
                font: Font::Bold,
                print: Print::Ink,
            },
        );
    }

    /// The name of a pedal in its own typeface.
    pub fn title(
        &mut self,
        (x, y): (f32, f32),
        text: &str,
        cap_height: f32,
        (font, print, ink): (Font, Print, Vec3),
    ) {
        self.add(
            x,
            y,
            PartKind::Label {
                text: text.to_owned(),
                cap_height,
                ink,
                font,
                print,
            },
        );
    }

    /// A knob with its name below, for faces whose art has its own scale.
    pub fn bare_knob(
        &mut self,
        (x, y): (f32, f32),
        radius: f32,
        style: KnobStyle,
        name: Name,
        ink: Vec3,
    ) {
        let param = name.param;
        self.add(
            x,
            y,
            PartKind::Knob {
                param,
                radius,
                style,
            },
        );
        self.label(x, y + radius + LABEL_OFFSET, name.text, LABEL_CAP, ink);
    }

    /// A knob with printed scale marks around it and its name below.
    pub fn knob(&mut self, x: f32, y: f32, radius: f32, style: KnobStyle, name: Name, ink: Vec3) {
        self.scale_marks((x, y), radius, ink);
        self.bare_knob((x, y), radius, style, name, ink);
    }

    /// A knob or a switch with nothing printed next to it but scale marks.
    pub fn unnamed(&mut self, (x, y): (f32, f32), kind: PartKind, ink: Vec3) {
        if let PartKind::Knob { radius, .. } = kind {
            self.scale_marks((x, y), radius, ink);
        }
        self.add(x, y, kind);
    }

    fn scale_marks(&mut self, (x, y): (f32, f32), radius: f32, ink: Vec3) {
        for mark in 0..=10 {
            let angle = (mark as f32 / 10.0 - 0.5) * PI * 5.0 / 3.0;
            let offset = Vec2::new(angle.sin(), -angle.cos()) * (radius + 1.9);
            let diameter = if mark % 5 == 0 { 1.1 } else { 0.7 };
            self.plate(
                x + offset.x,
                y + offset.y,
                Vec2::splat(diameter),
                diameter / 2.0,
                0.0,
                Finish::PowderCoat(ink),
            );
        }
    }

    /// A two-position switch with its name below, on when it points up.
    pub fn toggle(&mut self, x: f32, y: f32, name: Name, ink: Vec3) {
        let param = name.param;
        let radius = TOGGLE_RADIUS;
        self.label(x, y - radius - 2.2, "ON", ON_CAP, ink);
        self.add(x, y, PartKind::Toggle { param, radius });
        self.label(
            x,
            y + radius + LABEL_OFFSET - 1.0,
            name.text,
            LABEL_CAP,
            ink,
        );
    }

    /// An engraved line through points measured like all other positions.
    pub fn trace(&mut self, points: Vec<Vec2>, width: f32, color: Vec3) {
        let kind = PartKind::Trace {
            points,
            width,
            color,
        };
        self.add(0.0, 0.0, kind);
    }

    pub fn footswitch(&mut self, x: f32, y: f32, radius: f32) {
        self.add(x, y, PartKind::Footswitch { radius });
    }

    pub fn tap_switch(&mut self, x: f32, y: f32, radius: f32) {
        self.add(x, y, PartKind::TapSwitch { radius });
    }

    pub fn led(&mut self, x: f32, y: f32, radius: f32, color: Vec3) {
        self.add(x, y, PartKind::Led { radius, color });
    }

    /// Like [`Self::finish`], with artwork on the face.
    pub fn finish_with(self, height: f32, corner: f32, finish: Finish, art: Art) -> Face {
        Face {
            art: Some(art),
            ..self.finish(height, corner, finish)
        }
    }

    pub fn finish(self, height: f32, corner: f32, finish: Finish) -> Face {
        Face {
            size: self.size,
            height,
            corner,
            finish,
            art: None,
            parts: self.parts,
        }
    }
}

/// Which parameter a knob controls and what is printed under it.
#[derive(Clone, Copy)]
pub struct Name<'a> {
    pub param: usize,
    pub text: &'a str,
}
