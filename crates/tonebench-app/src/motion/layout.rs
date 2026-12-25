//! Places pedals in rows, left to right.

use glam::Vec2;

/// Space around the rows.
pub(super) const MARGIN: Vec2 = Vec2::new(40.0, 28.0);
/// Space between pedals, wide enough for plugs and a drooping cable.
pub(super) const GAP: f32 = 36.0;
/// Space between rows, wide enough for a cable.
pub(super) const ROW_GAP: f32 = 36.0;

/// Where a pedal belongs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Slot {
    pub center: Vec2,
    /// Half the height of its row.
    pub row_half: f32,
}

/// Fills `slots` with one place per size and returns the size of the board.
pub(super) fn arrange(
    sizes: impl Iterator<Item = Vec2>,
    width: f32,
    slots: &mut Vec<Slot>,
) -> Vec2 {
    fn close(row: &mut [Slot], top: f32, height: f32) {
        for slot in row {
            slot.row_half = height / 2.0;
            slot.center.y = top + slot.row_half;
        }
    }
    slots.clear();
    let (mut x, mut top) = (MARGIN.x, MARGIN.y);
    let (mut row, mut height) = (0, 0.0_f32);
    let mut right = width;
    for size in sizes {
        if slots.len() > row && x + size.x > width - MARGIN.x {
            close(&mut slots[row..], top, height);
            row = slots.len();
            top += height + ROW_GAP;
            (x, height) = (MARGIN.x, 0.0);
        }
        slots.push(Slot {
            center: Vec2::new(x + size.x / 2.0, 0.0),
            row_half: 0.0,
        });
        x += size.x;
        right = right.max(x + MARGIN.x);
        x += GAP;
        height = height.max(size.y);
    }
    close(&mut slots[row..], top, height);
    Vec2::new(right, top + height + MARGIN.y)
}
