//! Places gear in rows, left to right, and the lanes of splits above each other.
//!
//! A row never breaks inside a split. If a split is too wide for the board, each
//! of its lanes wraps like a small board of its own between the two boxes, so
//! what is parallel still looks parallel and nothing gets smaller.

use glam::Vec2;

use super::line::{Kind, Token, unit_from};

/// Space around the rows.
pub(super) const MARGIN: Vec2 = Vec2::new(40.0, 28.0);
/// Space between pedals, wide enough for plugs and a drooping cable.
pub(super) const GAP: f32 = 44.0;
/// Space between rows, wide enough for a cable.
pub(super) const ROW_GAP: f32 = 36.0;
/// Space between the boxes of a split and its lanes, where cables fan out.
pub(super) const FORK: f32 = 70.0;
/// Space between lanes.
const LANE_GAP: f32 = 30.0;
/// Room kept in an empty lane, so that a pedal fits without anything moving.
pub(super) const EMPTY: Vec2 = Vec2::new(84.0, 118.0);

/// Where a box belongs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Slot {
    pub center: Vec2,
    /// Distance from the centre down to the end of its row.
    pub below: f32,
    /// Height of the lanes relative to the centre, at the boxes of a split.
    pub lanes: [f32; 2],
}

/// Fills `slots` with one place per token and returns the size of the board.
pub(super) fn arrange(line: &[Token], width: f32, slots: &mut Vec<Slot>) -> Vec2 {
    slots.clear();
    slots.resize(line.len(), Slot::default());
    let rows = flow(line, 0, width - 2.0 * MARGIN.x, slots);
    shift(slots, MARGIN);
    let height = if line.is_empty() { 0.0 } else { rows.size.y };
    Vec2::new(
        width.max(rows.size.x + 2.0 * MARGIN.x),
        height + 2.0 * MARGIN.y,
    )
}

/// The rows of one path.
struct Rows {
    /// Index of the token after them.
    end: usize,
    size: Vec2,
    /// Height of the first and the last row's middle line, from the top.
    first: f32,
    last: f32,
}

/// A pedal or split, relative to its left end.
struct Unit {
    end: usize,
    width: f32,
    above: f32,
    below: f32,
}

/// Arranges a path from its first token on, relative to its top left corner.
fn flow(line: &[Token], start: usize, width: f32, slots: &mut [Slot]) -> Rows {
    let mut end = start;
    let (mut row, mut top, mut right) = (start, 0.0, 0.0_f32);
    let (mut x, mut above, mut below) = (0.0, 0.0_f32, 0.0_f32);
    let mut first = None;
    while end < line.len() && matches!(line[end].kind, Kind::Pedal | Kind::Open) {
        let unit = if line[end].kind == Kind::Open {
            fork(line, end, width, slots)
        } else {
            let size = line[end].size;
            slots[end].center = Vec2::new(size.x / 2.0, 0.0);
            Unit {
                end: end + 1,
                width: size.x,
                above: size.y / 2.0,
                below: size.y / 2.0,
            }
        };
        if end > row && x + unit.width > width + 0.01 {
            close_row(line, row..end, top + above, below, slots);
            first.get_or_insert(above);
            top += above + below + ROW_GAP;
            (row, x, above, below) = (end, 0.0, 0.0, 0.0);
        }
        shift(&mut slots[end..unit.end], Vec2::new(x, 0.0));
        right = right.max(x + unit.width);
        x += unit.width + GAP;
        above = above.max(unit.above);
        below = below.max(unit.below);
        end = unit.end;
    }
    if end == start {
        return Rows {
            end,
            size: EMPTY,
            first: EMPTY.y / 2.0,
            last: EMPTY.y / 2.0,
        };
    }
    close_row(line, row..end, top + above, below, slots);
    let height = top + above + below;
    Rows {
        end,
        size: Vec2::new(right, height),
        first: first.unwrap_or(above),
        last: top + above,
    }
}

/// Moves a finished row to its height.
fn close_row(line: &[Token], row: std::ops::Range<usize>, y: f32, below: f32, slots: &mut [Slot]) {
    shift(&mut slots[row.clone()], Vec2::new(0.0, y));
    let mut depth = 0;
    for index in row {
        if line[index].kind == Kind::Close {
            depth -= 1;
        }
        if depth == 0 {
            slots[index].below = below;
        }
        if line[index].kind == Kind::Open {
            depth += 1;
        }
    }
}

/// Arranges a split with both boxes at height zero.
fn fork(line: &[Token], open: usize, width: f32, slots: &mut [Slot]) -> Unit {
    let close = unit_from(line, open).end - 1;
    let (first, last) = (line[open].size, line[close].size);
    let room = (width - first.x - last.x - 2.0 * FORK).max(0.0);
    let a = flow(line, open + 1, room, slots);
    let b = flow(line, a.end + 1, room, slots);
    let inner = a.size.x.max(b.size.x);
    // The boxes stand halfway between the rows next to them, so the Y is
    // symmetric. More rows go further up and down.
    let half = (a.size.y - a.last + LANE_GAP + b.first) / 2.0;
    let left = first.x + FORK;
    let lane_at = |rows: &Rows, top| Vec2::new(left + (inner - rows.size.x) / 2.0, top);
    shift(&mut slots[open + 1..a.end], lane_at(&a, -half - a.last));
    shift(&mut slots[a.end + 1..close], lane_at(&b, half - b.first));

    let end = left + inner + FORK;
    slots[open].center = Vec2::new(first.x / 2.0, 0.0);
    slots[open].lanes = [-half, half];
    slots[close].lanes = [-half, half];
    slots[close].center = Vec2::new(end + last.x / 2.0, 0.0);
    let box_half = first.y.max(last.y) / 2.0;
    Unit {
        end: close + 1,
        width: end + last.x,
        above: box_half.max(half + a.last),
        below: box_half.max(half + b.size.y - b.first),
    }
}

fn shift(slots: &mut [Slot], by: Vec2) {
    for slot in slots {
        slot.center += by;
    }
}
