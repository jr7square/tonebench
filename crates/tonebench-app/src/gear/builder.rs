//! Places parts and measures lettering.

use std::f32::consts::PI;

use glam::{Vec2, Vec3};

use crate::scene::{Face, Finish, KnobStyle, Part, PartKind};

/// Capital height of knob labels.
pub const LABEL_CAP: f32 = 2.4;
/// Free space around a knob for its scale marks and fingertips.
pub const KNOB_CLEARANCE: f32 = 3.0;
/// From the edge of a knob to the middle of its label.
pub const LABEL_OFFSET: f32 = 4.8;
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
        let mut builder = Self {
            size,
            parts: Vec::new(),
        };
        for (side, output) in [(-0.5, false), (0.5, true)] {
            let y = size.y / 2.0 + JACK_Y;
            builder.add(side * size.x, y, PartKind::Jack { output });
        }
        builder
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
                bold: true,
            },
        );
    }

    /// A knob with printed scale marks around it and its name below.
    pub fn knob(&mut self, x: f32, y: f32, radius: f32, style: KnobStyle, name: Name, ink: Vec3) {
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

    pub fn footswitch(&mut self, x: f32, y: f32, radius: f32) {
        self.add(x, y, PartKind::Footswitch { radius });
    }

    pub fn led(&mut self, x: f32, y: f32, radius: f32, color: Vec3) {
        self.add(x, y, PartKind::Led { radius, color });
    }

    pub fn finish(self, height: f32, corner: f32, finish: Finish) -> Face {
        Face {
            size: self.size,
            height,
            corner,
            finish,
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
