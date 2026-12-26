//! Which part of the board is visible, and at what size.
//!
//! The view either fits the whole chain or keeps the size the player chose. How
//! the chain wraps into rows never depends on the latter, so zooming only moves
//! the camera and the gear stays where it is.
//!
//! What should be seen follows from a few plain numbers. The camera eases towards
//! that, whatever changed, so a drawer that opens moves it just like a zoom does.

use std::ops::RangeInclusive;

use eframe::egui::{self, Pos2, Rect};
use glam::Vec2;

use crate::scene::Camera;

/// Points per millimetre at 100 %, which is also the largest size chosen
/// automatically.
const FULL: f32 = 4.4;
/// Scales chosen automatically. At the smallest, 20 %, a pedal is still easy to
/// tell from others.
const FITTED: RangeInclusive<f32> = FULL * 0.2..=FULL;
/// Zooms the player can choose, in percent.
pub const ZOOMS: RangeInclusive<f32> = 15.0..=200.0;
/// Ratio between scales that are tried first, and how often the best is refined.
const SCALE_STEP: f32 = 0.94;
const REFINEMENTS: usize = 5;
/// Share of the height that gear may fill at the largest and the smallest fitted
/// scale. A single row that fills it all looks oversized, while many small rows
/// need the room, but for the buttons below them.
const FILLED: [f32; 2] = [0.86, 0.95];
/// How quickly the view follows its target, per second.
pub const FOLLOW: f32 = 14.0;
/// Remaining distance that is no longer visible, in points, and the same for the
/// size, as a share of it.
const CLOSE_ENOUGH: f32 = 0.05;
const SAME_SIZE: f32 = 5e-5;
/// Points scrolled per wheel notch.
const NOTCH: f32 = 90.0;
/// Millimetres that may be hidden without a reason to scroll.
const ROUNDING: f32 = 0.5;
/// Distance from the edge where dragging scrolls, in points.
const EDGE: f32 = 56.0;
/// Fastest such scrolling, in points per second.
const EDGE_SPEED: f32 = 900.0;

/// Maps between the window and the board.
pub struct View {
    /// Drawn area in physical pixels, exactly as the renderer gets it.
    pixels: egui::epaint::ViewportInPixels,
    pixels_per_point: f32,
    /// Part of the drawn area not covered by chrome, in points.
    clear: Rect,
    /// Height that a panel takes from the bottom of it.
    dock: f32,
    /// Board size in millimetres.
    board: Vec2,
    /// Scale at which the board fits while nothing is docked.
    fitted: f32,
    /// Scale chosen by the player.
    chosen: Option<f32>,
    /// Millimetres scrolled from the top left.
    scroll: Vec2,
    lens: Lens,
    /// Set until the first layout, which does not animate.
    fresh: bool,
}

/// Where the camera is. Both numbers change in proportion, so while zooming, the
/// point under the pointer does not move at all.
#[derive(Clone, Copy, Debug)]
struct Lens {
    /// Board position in the middle of the drawn area.
    center: Vec2,
    /// Millimetres per point.
    reach: f32,
}

impl Default for View {
    fn default() -> Self {
        Self {
            pixels: egui::epaint::ViewportInPixels {
                left_px: 0,
                top_px: 0,
                from_bottom_px: 0,
                width_px: 0,
                height_px: 0,
            },
            pixels_per_point: 1.0,
            clear: Rect::ZERO,
            dock: 0.0,
            board: Vec2::ZERO,
            fitted: FULL,
            chosen: None,
            scroll: Vec2::ZERO,
            lens: Lens {
                center: Vec2::ZERO,
                reach: 1.0 / FULL,
            },
            fresh: true,
        }
    }
}

impl View {
    /// Sets where the board is drawn. `area` is the whole drawn rectangle and
    /// `clear` the part without chrome in front of it, both in points. Returns
    /// whether the space for the board changed, so that it must be fitted again.
    pub fn set_area(&mut self, area: Rect, clear: Rect, pixels_per_point: f32) -> bool {
        let far = [u32::MAX >> 1; 2];
        self.pixels = egui::epaint::ViewportInPixels::from_points(&area, pixels_per_point, far);
        self.pixels_per_point = pixels_per_point;
        std::mem::replace(&mut self.clear, clear) != clear
    }

    /// Leaves room for a panel of this height at the bottom. The board gets
    /// smaller to stay in view but keeps its rows, so gear does not jump about
    /// when the panel comes and goes.
    pub fn set_dock(&mut self, height: f32) {
        self.dock = height.min(self.clear.height());
        self.scroll = self.limit(self.scroll);
    }

    /// Finds the rows that show the gear as large as possible with all of it
    /// visible, or those for the smallest fitted scale if it has to scroll.
    /// `measure` lays the board out for a width in millimetres. Returns the width
    /// to lay out for, which does not depend on what the player zoomed to.
    pub fn fit(&mut self, measure: impl Fn(f32) -> Vec2) -> f32 {
        let (smallest, largest) = (*FITTED.start(), *FITTED.end());
        let fits = |scale: f32| {
            let size = measure(self.clear.width() / scale) * scale;
            size.y <= self.clear.height() * filled(scale) && size.x <= self.clear.width() + 0.5
        };
        let mut scale = largest;
        let mut too_large = None;
        while scale > smallest && !fits(scale) {
            too_large = Some(scale);
            scale = (scale * SCALE_STEP).max(smallest);
        }
        if let Some(mut high) = too_large.filter(|_| fits(scale)) {
            for _ in 0..REFINEMENTS {
                let middle = f32::midpoint(scale, high);
                if fits(middle) {
                    scale = middle;
                } else {
                    high = middle;
                }
            }
        }
        self.fitted = scale;
        self.clear.width() / scale
    }

    /// Updates the board's size.
    pub fn set_board(&mut self, size: Vec2) {
        self.board = size;
        self.scroll = self.limit(self.scroll);
        if self.fresh {
            self.fresh = false;
            self.settle();
        }
    }

    /// Scale that this is heading for.
    fn target_scale(&self) -> f32 {
        self.chosen.unwrap_or_else(|| {
            let room = self.visible().height();
            if self.dock > 0.0 && self.board.y * self.fitted > room {
                (room / self.board.y).max(*FITTED.start())
            } else {
                self.fitted
            }
        })
    }

    /// Scale that this would head for with nothing docked, in percent. What
    /// decides about docking something must not depend on whether it is.
    #[must_use]
    pub fn undocked_percent(&self) -> f32 {
        self.chosen.unwrap_or(self.fitted) / FULL * 100.0
    }

    /// Scale that this is heading for, in percent.
    #[must_use]
    pub fn percent(&self) -> f32 {
        self.target_scale() / FULL * 100.0
    }

    /// Whether the size follows the chain, instead of being the player's choice.
    #[must_use]
    pub fn is_fitted(&self) -> bool {
        self.chosen.is_none()
    }

    /// Goes back to showing the whole chain, whatever changes.
    pub fn show_all(&mut self) {
        self.chosen = None;
        self.scroll = self.limit(self.scroll);
    }

    /// Zooms to a size until [`Self::show_all`]. What is at the window position
    /// `at` stays there as far as possible. It happens at once if `smooth`, for
    /// movement that needs no smoothing.
    pub fn zoom_to(&mut self, percent: f32, at: Pos2, smooth: bool) {
        let percent = percent.clamp(*ZOOMS.start(), *ZOOMS.end());
        let at = vector(at);
        let (before, middle) = (self.target(), self.middle());
        let held = before.center + (at - middle) * before.reach;
        let scale = percent / 100.0 * FULL;
        self.chosen = Some(scale);
        self.scroll = self.limit(held - (at - vector(self.clear.min)) / scale);
        if smooth {
            self.settle();
        }
    }

    /// Scrolls by wheel notches, positive towards the top left. If there is
    /// only one way to go, either direction does.
    pub fn wheel(&mut self, notches: Vec2, smooth: bool) {
        let mut distance = -notches * NOTCH / self.target_scale();
        let hidden = self.hidden();
        if distance.x == 0.0 && hidden.y == 0.0 || distance.y == 0.0 && hidden.x == 0.0 {
            distance = Vec2::new(distance.y, distance.x);
        }
        self.scroll_to(self.scroll + distance, smooth);
    }

    /// Scrolls so that a place on the board is at a window position, or as near
    /// as possible.
    pub fn hold(&mut self, place: Vec2, at: Pos2) {
        let offset = (vector(at) - vector(self.clear.min)) / self.target_scale();
        self.scroll_to(place - offset, true);
    }

    /// Scrolls while something is dragged near an edge. Returns whether it
    /// moved.
    pub fn drag_near_edge(&mut self, pointer: Pos2, seconds: f32) -> bool {
        let speed = |at: f32, start: f32, end: f32| {
            let before = (start + EDGE - at).clamp(0.0, EDGE);
            let after = (at - end + EDGE).clamp(0.0, EDGE);
            (after - before) / EDGE * EDGE_SPEED * self.lens.reach
        };
        let clear = self.visible();
        let speed = Vec2::new(
            speed(pointer.x, clear.left(), clear.right()),
            speed(pointer.y, clear.top(), clear.bottom()),
        );
        let before = self.scroll;
        self.scroll_to(before + speed * seconds, true);
        self.scroll != before
    }

    /// Scrolls just far enough to show the part of the board between two
    /// corners.
    pub fn reveal(&mut self, min: Vec2, max: Vec2) {
        let size = vector(self.visible().size().to_pos2()) / self.target_scale();
        self.scroll_to(self.scroll.max(max - size).min(min), false);
    }

    fn scroll_to(&mut self, scroll: Vec2, at_once: bool) {
        let before = self.scroll;
        self.scroll = self.limit(scroll);
        if at_once {
            self.lens.center += self.scroll - before;
        }
    }

    /// Finishes all movement at once.
    pub fn settle(&mut self) {
        self.lens = self.target();
    }

    /// Advances by `seconds`. Returns whether the view is still moving.
    pub fn step(&mut self, seconds: f32) -> bool {
        let target = self.target();
        let share = 1.0 - (-seconds * FOLLOW).exp();
        let lens = &mut self.lens;
        lens.center += (target.center - lens.center) * share;
        lens.reach += (target.reach - lens.reach) * share;
        let is_there = lens.center.distance(target.center) <= CLOSE_ENOUGH * target.reach
            && (lens.reach / target.reach - 1.0).abs() <= SAME_SIZE;
        if is_there {
            self.settle();
        }
        !is_there
    }

    /// Where the camera is heading. A board that fits is centred; one that does
    /// not is scrolled.
    fn target(&self) -> Lens {
        let reach = 1.0 / self.target_scale();
        let visible = self.visible();
        let slack = vector(visible.size().to_pos2()) * reach - self.board;
        let corner = self.scroll - slack.max(Vec2::ZERO) / 2.0;
        Lens {
            center: corner + (self.middle() - vector(visible.min)) * reach,
            reach,
        }
    }

    /// Current scale in points per millimetre.
    #[must_use]
    pub fn scale(&self) -> f32 {
        1.0 / self.lens.reach
    }

    /// Size of the drawn area in physical pixels.
    #[must_use]
    pub fn size(&self) -> [u32; 2] {
        [
            self.pixels.width_px.unsigned_abs(),
            self.pixels.height_px.unsigned_abs(),
        ]
    }

    /// The renderer's view of the board.
    #[must_use]
    pub fn camera(&self) -> Camera {
        Camera {
            center: self.lens.center,
            pixels_per_mm: self.pixels_per_point / self.lens.reach,
        }
    }

    /// Converts a window position in points to the board.
    #[must_use]
    pub fn to_board(&self, position: Pos2) -> Vec2 {
        self.lens.center + (vector(position) - self.middle()) * self.lens.reach
    }

    /// Converts a board position to the window, in points.
    #[must_use]
    pub fn to_window(&self, position: Vec2) -> Pos2 {
        let point = self.middle() + (position - self.lens.center) / self.lens.reach;
        egui::pos2(point.x, point.y)
    }

    /// Middle of the drawn area in points, which is that of its pixels.
    fn middle(&self) -> Vec2 {
        Vec2::new(
            self.pixels.left_px as f32 + self.pixels.width_px as f32 / 2.0,
            self.pixels.top_px as f32 + self.pixels.height_px as f32 / 2.0,
        ) / self.pixels_per_point
    }

    /// Where the board can be seen.
    fn visible(&self) -> Rect {
        let bottom = self.clear.bottom() - self.dock;
        self.clear.with_max_y(bottom)
    }

    /// How far the board can be scrolled.
    fn hidden(&self) -> Vec2 {
        let size = vector(self.visible().size().to_pos2()) / self.target_scale();
        let hidden = self.board - size;
        let real = |hidden: f32| if hidden > ROUNDING { hidden } else { 0.0 };
        Vec2::new(real(hidden.x), real(hidden.y))
    }

    fn limit(&self, scroll: Vec2) -> Vec2 {
        scroll.clamp(Vec2::ZERO, self.hidden())
    }
}

/// Share of the height that gear may fill at a scale.
fn filled(scale: f32) -> f32 {
    let (smallest, largest) = (*FITTED.start(), *FITTED.end());
    egui::remap_clamp(scale, smallest..=largest, FILLED[1]..=FILLED[0])
}

fn vector(position: Pos2) -> Vec2 {
    Vec2::new(position.x, position.y)
}

#[cfg(test)]
mod tests;
