//! The console: a wide slab of metal with the controls of one piece of gear, large,
//! for when the gear itself is too far away to be used.
//!
//! It borrows the lettering, the knobs and the lamp of the gear it stands for. Names
//! and values are not printed on it, because they have to be legible at any size;
//! [`Console::cells`] says where they belong.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

use glam::{Vec2, Vec3};
use tonebench_dsp::Descriptor;

use super::builder::{Builder, text_width};
use super::design::rgb;
use super::is_switch;
use crate::scene::{Face, Finish, Font, KnobStyle, PartKind, Print};

/// Wider than any window, so that its ends are never seen, like its lower edge.
const WIDTH: f32 = 4000.0;
const BELOW: f32 = 80.0;
/// Space for the name and the footswitch.
const NAME: f32 = 62.0;
/// Free space at both ends, which on the right holds a button.
const SIDE: f32 = 12.0;
/// Height of a row, and what is above and below all rows together.
const ROW: f32 = 38.0;
const AROUND: f32 = 8.0;
/// Width of the space for a control. In between are steps, because every
/// design that was ever needed is kept.
const CELLS: std::ops::RangeInclusive<f32> = 23.0..=35.0;
const STEP: f32 = 3.0;
const MOST_ROWS: usize = 3;
const RADIUS: f32 = 9.0;
const TOGGLE: f32 = 7.5;
/// From the top of a row to the middle of its knobs, names and values.
const KNOB_Y: f32 = 13.5;
const LABEL_Y: f32 = 27.0;
const VALUE_Y: f32 = 33.5;
const VALUE_HEIGHT: f32 = 7.0;
const TITLE_CAP: f32 = 6.4;
/// Space for choosing between free time and note lengths, on gear that has to do with
/// the tempo, and what the buttons take of it.
const TEMPO: f32 = 50.0;
const NOTES: Vec2 = Vec2::new(44.0, 34.0);
/// Radius of the footswitches, and how far two are from the middle of their space.
const SWITCH: f32 = 5.4;
const SWITCHES_X: f32 = 12.0;
const LAMPS_X: f32 = 25.0;

/// How the controls are arranged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Layout {
    columns: usize,
    rows: usize,
    /// Steps by which the cells are wider than the narrowest, and by which
    /// everything is moved down.
    wider: u8,
    lower: u8,
    /// Whether there are controls for the tempo.
    tempo: bool,
}

impl Layout {
    /// The arrangement of `count` controls that shows them as large as possible in
    /// a space of `size`, and the scale at which it fits. With `tempo`, there is
    /// also room for note lengths and a switch to tap with.
    #[must_use]
    pub fn best(count: usize, tempo: bool, size: Vec2) -> (Self, f32) {
        let narrowest = *CELLS.start();
        let fixed = NAME + if tempo { TEMPO } else { 0.0 } + 2.0 * SIDE;
        let mut best = (1, 1, 0.0);
        for rows in 1..=MOST_ROWS.min(count.max(1)) {
            let columns = count.div_ceil(rows);
            let height = rows as f32 * ROW + AROUND;
            let width = columns as f32 * narrowest + fixed;
            let scale = (size.x / width).min(size.y / height);
            if scale > best.2 {
                best = (columns, rows, scale);
            }
        }
        let (columns, rows, scale) = best;
        let steps = |space: f32| (space / STEP).max(0.0) as u8;
        let cell = (size.x / scale - fixed) / columns.max(1) as f32;
        let height = rows as f32 * ROW + AROUND;
        let layout = Self {
            columns,
            rows,
            wider: steps(cell.min(*CELLS.end()) - narrowest),
            lower: steps((size.y / scale - height) / 2.0),
            tempo,
        };
        (layout, scale)
    }

    fn cell(self) -> f32 {
        *CELLS.start() + f32::from(self.wider) * STEP
    }

    /// Height of the top of the first row.
    fn top(self) -> f32 {
        AROUND / 2.0 + f32::from(self.lower) * STEP
    }

    /// Left end of everything, from the middle of the slab.
    fn left(self) -> f32 {
        -(self.controls() + self.columns as f32 * self.cell()) / 2.0
    }

    /// Distance from there to the first control.
    fn controls(self) -> f32 {
        NAME + if self.tempo { TEMPO } else { 0.0 }
    }
}

/// Where the parts of one control are, from the middle of the slab's top edge.
#[derive(Clone, Copy, Debug)]
pub struct Cell {
    /// Middle of its name.
    pub label: Vec2,
    /// Middle and size of the window for its value.
    pub value: [Vec2; 2],
}

/// A console for one kind of gear.
#[derive(Debug)]
pub struct Console {
    /// Its design.
    pub face: &'static Face,
    /// By parameter.
    pub cells: Vec<Cell>,
    /// Middle and size of the space for the name, which is left free if the
    /// console is not `named`.
    pub name: [Vec2; 2],
    /// Where the controls for the tempo are, if it has any.
    pub tempo: Option<TempoPlaces>,
}

/// Where the controls for the tempo are, from the middle of the slab's top edge.
#[derive(Clone, Copy, Debug)]
pub struct TempoPlaces {
    /// Middle and size of the switch to tap with.
    pub tap: [Vec2; 2],
    /// Middle of the lamp that shows the beat, and its size.
    pub lamp: [Vec2; 2],
    /// Middle and size of the space for the label of the switch.
    pub label: [Vec2; 2],
    /// Middle and size of the space for free time and note lengths.
    pub notes: [Vec2; 2],
}

/// Returns the console for an effect that looks like `boxes`, of which a split has
/// two. The same request always gives the same reference.
#[must_use]
pub fn console(
    effect: &'static Descriptor,
    named: bool,
    boxes: &[&'static Face],
    layout: Layout,
) -> &'static Console {
    type Key = (&'static str, bool, usize, Layout);
    static CONSOLES: LazyLock<Mutex<HashMap<Key, &'static Console>>> =
        LazyLock::new(Mutex::default);
    let look = boxes
        .first()
        .map_or(0, |face| std::ptr::from_ref(*face) as usize);
    CONSOLES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry((effect.id, named, look, layout))
        .or_insert_with(|| Box::leak(Box::new(build(effect, named, boxes, layout))))
}

fn build(effect: &Descriptor, named: bool, boxes: &[&Face], layout: Layout) -> Console {
    let height = layout.rows as f32 * ROW + AROUND;
    let mut builder = Builder::without_jacks(Vec2::new(WIDTH, height + 2.0 * layout.top() + BELOW));
    let ink = rgb(0xD9D4C8);
    let bezel = Finish::BrushedMetal(rgb(0x55585E));
    let glass = Finish::PowderCoat(rgb(0x050607));

    let cells = (0..effect.params.len()).map(|param| {
        let (column, row) = (param % layout.columns, param / layout.columns);
        let x = layout.left() + layout.controls() + (column as f32 + 0.5) * layout.cell();
        let y = layout.top() + row as f32 * ROW;
        let size = Vec2::new((layout.cell() - 2.0).min(27.0), VALUE_HEIGHT);
        let value = Vec2::new(x, y + VALUE_Y);
        builder.plate(value.x, value.y, size + Vec2::splat(0.9), 1.9, 0.4, bezel);
        builder.plate(value.x, value.y, size, 1.5, -0.8, glass);
        let kind = if is_switch(&effect.params[param]) {
            PartKind::Toggle {
                param,
                radius: TOGGLE,
            }
        } else {
            PartKind::Knob {
                param,
                radius: RADIUS,
                style: knob_style(boxes, param),
            }
        };
        builder.unnamed((x, y + KNOB_Y), kind, ink);
        Cell {
            label: Vec2::new(x, y + LABEL_Y),
            value: [value, size],
        }
    });
    let cells = cells.collect();

    let middle = layout.top() + layout.rows as f32 * ROW / 2.0;
    let x = layout.left() + (NAME - 8.0) / 2.0;
    let room = NAME - 10.0;
    let name = Vec2::new(x, middle - if layout.tempo { 12.5 } else { 10.5 });
    if named {
        // Some typefaces are much wider than the estimate.
        let cap = TITLE_CAP.min(room / (text_width(effect.name, 1.0) * 1.2));
        builder.title(name.into(), effect.name, cap, lettering(boxes));
    }
    let switches = middle + 9.5;
    let tempo = layout.tempo.then(|| {
        builder.tap_switch(x + SWITCHES_X, switches, SWITCH);
        TempoPlaces {
            // With the nut around it.
            tap: [
                Vec2::new(x + SWITCHES_X, switches),
                Vec2::splat(2.9 * SWITCH),
            ],
            lamp: [Vec2::new(x + LAMPS_X, switches), Vec2::splat(3.6)],
            label: [
                Vec2::new(x + SWITCHES_X, switches - 12.4),
                Vec2::new(26.0, 5.0),
            ],
            notes: [
                Vec2::new(layout.left() + NAME - 1.0 + NOTES.x / 2.0, middle),
                NOTES,
            ],
        }
    });
    let (switch_x, lamp_x) = if layout.tempo {
        (x - SWITCHES_X, x - LAMPS_X)
    } else {
        (x, x - 13.0)
    };
    builder.led(lamp_x, switches, 1.8, lamp(boxes));
    builder.footswitch(switch_x, switches, SWITCH);
    // Grooves between the name and the controls.
    let half = layout.rows as f32 * ROW / 2.0 - 4.0;
    let edges = [NAME, layout.controls()].map(|right| layout.left() + right - 5.0);
    for edge in &edges[..if layout.tempo { 2 } else { 1 }] {
        let groove = [-half, half].map(|y| Vec2::new(*edge, middle + y));
        builder.trace(groove.to_vec(), 0.7, rgb(0x0A0B0D));
    }

    let face = builder.finish(PANEL_HEIGHT, 1.0, Finish::BrushedMetal(rgb(0x2B2E34)));
    Console {
        face: Box::leak(Box::new(face)),
        cells,
        name: [name, Vec2::new(room, 8.0)],
        tempo,
    }
}

/// Height of the slab above the board, about that of the gear.
const PANEL_HEIGHT: f32 = 32.0;

fn parts<'a>(boxes: &'a [&Face]) -> impl Iterator<Item = &'a PartKind> {
    let parts = boxes.iter().flat_map(|face| &face.parts);
    parts.map(|part| &part.kind)
}

fn knob_style(boxes: &[&Face], wanted: usize) -> KnobStyle {
    let mut styles = parts(boxes).filter_map(|part| match part {
        PartKind::Knob { param, style, .. } if *param == wanted => Some(*style),
        _ => None,
    });
    styles.next().unwrap_or(KnobStyle::Metal)
}

/// How the name is set on the gear: its largest lettering.
fn lettering(boxes: &[&Face]) -> (Font, Print, Vec3) {
    let names = parts(boxes).filter_map(|part| match part {
        PartKind::Label {
            cap_height,
            ink,
            font,
            print,
            ..
        } if !matches!(font, Font::Plain | Font::Bold) => {
            Some((*cap_height, (*font, *print, *ink)))
        }
        _ => None,
    });
    let largest = names.max_by(|a, b| a.0.total_cmp(&b.0));
    let cream = rgb(0xEFE6D2);
    let (font, print, ink) =
        largest.map_or((Font::Bold, Print::Ink, cream), |(_, lettering)| lettering);
    // Ink for a light enclosure cannot be read on a dark one.
    let brightness = ink.dot(Vec3::new(0.21, 0.72, 0.07));
    (font, print, if brightness < 0.25 { cream } else { ink })
}

fn lamp(boxes: &[&Face]) -> Vec3 {
    let mut lamps = parts(boxes).filter_map(|part| match part {
        PartKind::Led { color, .. } => Some(*color),
        _ => None,
    });
    lamps.next().unwrap_or(rgb(0xFF7A1F))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gear;

    /// Spaces for a console in windows from the smallest to a wide one.
    const SPACES: [Vec2; 4] = [
        Vec2::new(760.0, 158.0),
        Vec2::new(1000.0, 180.0),
        Vec2::new(1360.0, 224.0),
        Vec2::new(2560.0, 236.0),
    ];

    #[test]
    fn every_control_of_all_gear_is_in_sight_and_large() {
        for effect in crate::app::effects::all() {
            for space in SPACES {
                let tempo = !crate::app::notes::of_tempo(effect).is_empty();
                let (layout, scale) = Layout::best(effect.params.len(), tempo, space);
                let console = console(effect, true, &[gear::face(effect)], layout);
                let top = console.face.size.y / 2.0;
                let half = space / scale / 2.0;
                let mut found = vec![0; effect.params.len()];
                for part in &console.face.parts {
                    let (param, radius) = match part.kind {
                        PartKind::Knob { param, radius, .. }
                        | PartKind::Toggle { param, radius } => (Some(param), radius),
                        PartKind::Footswitch { radius } | PartKind::TapSwitch { radius } => {
                            (None, radius)
                        }
                        _ => continue,
                    };
                    let what = format!("{} at {space}", effect.id);
                    let y = part.center.y + top;
                    assert!(part.center.x.abs() + radius < half.x, "{what}");
                    assert!(y > radius && y + radius < 2.0 * half.y, "{what}");
                    if let Some(param) = param {
                        found[param] += 1;
                        assert!(2.0 * radius * scale >= 30.0, "{what}: {scale}");
                    }
                }
                assert!(found.iter().all(|count| *count == 1), "{}", effect.id);
                for cell in &console.cells {
                    let [middle, size] = cell.value;
                    assert!(middle.y + size.y / 2.0 < 2.0 * half.y, "{}", effect.id);
                }
            }
        }
    }

    #[test]
    fn neighbours_do_not_touch() {
        for count in 1..=12 {
            for space in SPACES {
                for tempo in [false, true] {
                    let (layout, _) = Layout::best(count, tempo, space);
                    assert!(layout.cell() >= 2.0 * RADIUS + 4.0);
                    assert!(layout.columns * layout.rows >= count, "{count}");
                }
            }
        }
    }
}
