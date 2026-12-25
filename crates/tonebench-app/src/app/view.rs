//! Which part of the board is visible, and at what size.

use eframe::egui::{self, Pos2, Rect};
use glam::Vec2;

use crate::scene::Camera;

/// Largest and smallest scale chosen automatically, in points per millimetre.
/// At the smallest, a knob is still a comfortable target.
const SCALES: std::ops::RangeInclusive<f32> = 2.0..=4.4;
/// Ratio between scales that are tried.
const SCALE_STEP: f32 = 0.94;
/// Share of the height a single row may fill before gear looks oversized.
const COMFORTABLE_HEIGHT: f32 = 0.86;
/// How quickly the view follows its target, per second.
const FOLLOW: f32 = 14.0;
/// Remaining distance that is no longer visible.
const CLOSE_ENOUGH: f32 = 0.002;
/// Points scrolled per wheel notch.
const NOTCH: f32 = 90.0;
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
    /// Board size in millimetres.
    width: Follow,
    height: Follow,
    scale: Follow,
    /// Millimetres scrolled down from the top.
    scroll: Follow,
    /// Millimetres scrolled right, when lanes make the board too wide.
    pan: Follow,
    /// Set until the first layout, which does not animate.
    fresh: bool,
}

/// A number that eases towards a target.
#[derive(Clone, Copy, Debug)]
struct Follow {
    now: f32,
    target: f32,
}

impl Follow {
    fn jump(&mut self, value: f32) {
        self.now = value;
        self.target = value;
    }

    /// Returns whether it is still moving.
    fn step(&mut self, seconds: f32) -> bool {
        self.now += (self.target - self.now) * (1.0 - (-seconds * FOLLOW).exp());
        if (self.target - self.now).abs() < CLOSE_ENOUGH {
            self.now = self.target;
        }
        self.now != self.target
    }
}

impl Default for View {
    fn default() -> Self {
        let follow = |now| Follow { now, target: now };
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
            width: follow(0.0),
            height: follow(0.0),
            scale: follow(*SCALES.end()),
            scroll: follow(0.0),
            pan: follow(0.0),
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

    /// Chooses the largest scale at which the whole board is visible, or the
    /// smallest allowed one if it has to scroll. `measure` lays the board out
    /// for a width in millimetres. Returns the width to lay out for.
    pub fn fit(&mut self, measure: impl Fn(f32) -> Vec2) -> f32 {
        let comfortable = self.clear.height() * COMFORTABLE_HEIGHT;
        let mut scale = *SCALES.end();
        loop {
            let size = measure(self.clear.width() / scale);
            if size.y * scale <= comfortable && size.x * scale <= self.clear.width() + 0.5 {
                break;
            }
            if scale <= *SCALES.start() {
                break;
            }
            scale = (scale * SCALE_STEP).max(*SCALES.start());
        }
        self.scale.target = scale;
        self.layout_width()
    }

    /// Width of the clear area in millimetres, once the scale has settled.
    #[must_use]
    fn layout_width(&self) -> f32 {
        self.clear.width() / self.scale.target
    }

    /// Updates the board's size.
    pub fn set_board(&mut self, size: Vec2) {
        self.width.target = size.x;
        self.height.target = size.y;
        self.scroll.target = self.limit(self.scroll.target);
        self.pan.target = self.limit_pan(self.pan.target);
        if self.fresh {
            self.fresh = false;
            self.settle();
        }
    }

    /// Scrolls by wheel notches, positive towards the top left. If there is
    /// only one way to go, either direction does.
    pub fn wheel(&mut self, notches: Vec2, smooth: bool) {
        let mut distance = -notches * NOTCH / self.scale.target;
        let tall = self.limit(f32::MAX) > 0.0;
        let wide = self.limit_pan(f32::MAX) > 0.0;
        if distance.x == 0.0 && !tall || distance.y == 0.0 && !wide {
            distance = Vec2::new(distance.y, distance.x);
        }
        self.scroll.target = self.limit(self.scroll.target + distance.y);
        self.pan.target = self.limit_pan(self.pan.target + distance.x);
        if smooth {
            self.scroll.now = self.scroll.target;
            self.pan.now = self.pan.target;
        }
    }

    /// Scrolls while something is dragged near an edge. Returns whether it
    /// moved.
    pub fn drag_near_edge(&mut self, pointer: Pos2, seconds: f32) -> bool {
        let speed = |at: f32, start: f32, end: f32| {
            let before = (start + EDGE - at).clamp(0.0, EDGE);
            let after = (at - end + EDGE).clamp(0.0, EDGE);
            (after - before) / EDGE * EDGE_SPEED / self.scale.now
        };
        let clear = self.clear;
        let down = speed(pointer.y, clear.top(), clear.bottom()) * seconds;
        let right = speed(pointer.x, clear.left(), clear.right()) * seconds;
        let before = (self.scroll.now, self.pan.now);
        self.scroll.jump(self.limit(before.0 + down));
        self.pan.jump(self.limit_pan(before.1 + right));
        (self.scroll.now, self.pan.now) != before
    }

    /// Scrolls just far enough to show the part of the board between two
    /// corners.
    pub fn reveal(&mut self, min: Vec2, max: Vec2) {
        let size = self.clear.size() / self.scale.target;
        let target = self.scroll.target.max(max.y - size.y).min(min.y);
        self.scroll.target = self.limit(target);
        let target = self.pan.target.max(max.x - size.x).min(min.x);
        self.pan.target = self.limit_pan(target);
    }

    /// Finishes all movement at once.
    pub fn settle(&mut self) {
        for value in self.all() {
            value.jump(value.target);
        }
    }

    /// Advances by `seconds`. Returns whether the view is still moving.
    pub fn step(&mut self, seconds: f32) -> bool {
        let mut moving = false;
        for value in self.all() {
            moving |= value.step(seconds);
        }
        moving
    }

    fn all(&mut self) -> [&mut Follow; 5] {
        [
            &mut self.scale,
            &mut self.scroll,
            &mut self.pan,
            &mut self.width,
            &mut self.height,
        ]
    }

    /// Current scale in points per millimetre.
    #[must_use]
    pub fn scale(&self) -> f32 {
        self.scale.now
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
        let pixels_per_mm = self.scale.now * self.pixels_per_point;
        let middle = self.pixel_middle();
        let clear = self.clear.center() * self.pixels_per_point;
        let top = self.clear.top() * self.pixels_per_point;
        let slack = self.clear.height() / self.scale.now - self.height.now;
        // A board that fits is centred; a tall one starts at the top.
        let y = self.scroll.now - slack.max(0.0) / 2.0 - (top - middle.y) / pixels_per_mm;
        let visible = self.width.now.min(self.clear.width() / self.scale.now);
        let x = self.pan.now + visible / 2.0 - (clear.x - middle.x) / pixels_per_mm;
        Camera {
            center: Vec2::new(x, y),
            pixels_per_mm,
        }
    }

    /// Converts a window position in points to the board.
    #[must_use]
    pub fn to_board(&self, position: Pos2) -> Vec2 {
        let camera = self.camera();
        let pixel = Vec2::new(position.x, position.y) * self.pixels_per_point;
        camera.center + (pixel - self.pixel_middle()) / camera.pixels_per_mm
    }

    /// Converts a board position to the window, in points.
    #[must_use]
    pub fn to_window(&self, position: Vec2) -> Pos2 {
        let camera = self.camera();
        let pixel = self.pixel_middle() + (position - camera.center) * camera.pixels_per_mm;
        let point = pixel / self.pixels_per_point;
        egui::pos2(point.x, point.y)
    }

    fn pixel_middle(&self) -> Vec2 {
        Vec2::new(
            self.pixels.left_px as f32 + self.pixels.width_px as f32 / 2.0,
            self.pixels.top_px as f32 + self.pixels.height_px as f32 / 2.0,
        )
    }

    fn limit(&self, scroll: f32) -> f32 {
        let hidden = self.height.target - self.clear.height() / self.scale.target;
        scroll.clamp(0.0, hidden.max(0.0))
    }

    fn limit_pan(&self, pan: f32) -> f32 {
        let hidden = self.width.target - self.layout_width();
        // Rounding is not a reason to scroll.
        pan.clamp(0.0, if hidden > 0.5 { hidden } else { 0.0 })
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{pos2, vec2};

    use super::*;

    /// The size and scale of the display this is most often used on.
    fn view(board: impl Fn(f32) -> Vec2) -> View {
        let mut view = View::default();
        let area = Rect::from_min_size(Pos2::ZERO, vec2(1077.3, 644.4));
        let clear = Rect::from_min_max(pos2(268.0, 52.0), area.max);
        view.set_area(area, clear, 1.6);
        let width = view.fit(&board);
        view.set_board(board(width));
        view
    }

    #[test]
    fn positions_match_the_renderer_at_fractional_scale() {
        let mut view = view(|width| Vec2::new(width, 500.0));
        view.wheel(Vec2::new(0.0, -2.0), true);
        let camera = view.camera();
        let size = view.size();
        assert_eq!(size, [1724, 1031]);
        for point in [pos2(300.0, 60.0), pos2(271.3, 640.1), pos2(900.0, 333.3)] {
            let board = view.to_board(point);
            // What the renderer does with the camera and size it is given.
            let half = Vec2::new(size[0] as f32, size[1] as f32) / 2.0;
            let pixel = (board - camera.center) * camera.pixels_per_mm + half;
            assert!((pixel - Vec2::new(point.x, point.y) * 1.6).length() < 0.01);
            assert!(view.to_window(board).distance(point) < 0.01);
        }
    }

    #[test]
    fn a_small_board_is_centred_in_the_clear_area() {
        let view = view(|width| Vec2::new(width, 110.0));
        assert_eq!(view.scale(), 4.4);
        let middle = view.to_window(Vec2::new(view.width.now, 110.0) / 2.0);
        assert!(middle.distance(view.clear.center()) < 0.01);
    }

    #[test]
    fn scale_shrinks_until_the_board_fits() {
        // Two rows of 90 mm as soon as 300 mm of gear does not fit across.
        let view = view(|width| Vec2::new(width, if width < 300.0 { 180.0 } else { 90.0 }));
        assert!(view.scale() < 4.4 && view.scale() > 2.0);
        assert!(view.height.now * view.scale() <= view.clear.height());
        assert_eq!(view.limit(1000.0), 0.0);
    }

    #[test]
    fn a_tall_board_scrolls_within_its_ends() {
        let mut view = view(|width| Vec2::new(width, 600.0));
        assert_eq!(view.scale(), 2.0);
        assert!((view.to_window(Vec2::ZERO).y - 52.0).abs() < 0.01);
        view.wheel(Vec2::new(0.0, -1000.0), false);
        while view.step(1.0 / 60.0) {}
        let bottom = view.to_window(Vec2::new(0.0, 600.0));
        assert!((bottom.y - view.clear.bottom()).abs() < 0.01);
        view.reveal(Vec2::new(0.0, 100.0), Vec2::new(50.0, 200.0));
        view.settle();
        assert!((view.to_window(Vec2::new(0.0, 100.0)).y - 52.0).abs() < 0.01);
    }

    #[test]
    fn a_wide_board_scrolls_sideways_within_its_ends() {
        let mut view = view(|_| Vec2::new(700.0, 200.0));
        let left = |view: &View| view.to_window(Vec2::ZERO).x;
        let right = |view: &View| view.to_window(Vec2::new(700.0, 0.0)).x;
        assert!((left(&view) - view.clear.left()).abs() < 0.01);
        // An ordinary wheel does, as the board is not tall.
        view.wheel(Vec2::new(0.0, -1000.0), true);
        assert!((right(&view) - view.clear.right()).abs() < 0.01);
        view.reveal(Vec2::new(100.0, 0.0), Vec2::new(150.0, 90.0));
        view.settle();
        let shown = view.to_window(Vec2::new(100.0, 0.0));
        assert!((shown.x - view.clear.left()).abs() < 0.01);
        assert!(view.drag_near_edge(view.clear.left_center(), 10.0));
        assert!((left(&view) - view.clear.left()).abs() < 0.01);
    }

    #[test]
    fn movement_does_not_depend_on_the_frame_rate() {
        let after = |frames: u32| {
            let mut view = view(|width| Vec2::new(width, 900.0));
            view.wheel(Vec2::new(0.0, -3.0), false);
            for _ in 0..frames {
                view.step(0.1 / frames as f32);
            }
            view.scroll.now
        };
        assert!((after(6) - after(24)).abs() < 0.01);
    }
}
