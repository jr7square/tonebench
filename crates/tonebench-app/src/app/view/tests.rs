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

/// Gear with an area that wraps, like rows do.
fn rows(count: f32) -> impl Fn(f32) -> Vec2 {
    move |width| {
        let per_row = (width / 150.0).floor().max(1.0);
        Vec2::new(width.max(150.0), 56.0 + 160.0 * (count / per_row).ceil())
    }
}

fn finish(view: &mut View) {
    for _ in 0..2000 {
        if !view.step(1.0 / 144.0) {
            return;
        }
    }
    panic!("never comes to rest");
}

#[test]
fn positions_match_the_renderer_at_fractional_scale() {
    let mut view = view(|width| Vec2::new(width, 1200.0));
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
    assert!((view.scale() - 4.4).abs() < 1e-4);
    let middle = view.to_window(Vec2::new(view.board.x, 110.0) / 2.0);
    assert!(middle.distance(view.clear.center()) < 0.01);
}

#[test]
fn the_scale_is_the_largest_at_which_the_board_fits() {
    // Two rows of 90 mm as soon as 300 mm of gear does not fit across.
    let board = |width| Vec2::new(width, if width < 300.0 { 180.0 } else { 90.0 });
    let view = view(board);
    let height = view.clear.height();
    let fits = |scale: f32| {
        let size = board(view.clear.width() / scale) * scale;
        size.y <= height * filled(scale)
    };
    assert!(fits(view.scale()) && !fits(view.scale() * 1.005));
    assert_eq!(view.hidden(), Vec2::ZERO);
}

#[test]
fn a_tall_board_scrolls_within_its_ends() {
    let mut view = view(|width| Vec2::new(width, 1500.0));
    assert_eq!(view.percent().round(), 20.0);
    assert!((view.to_window(Vec2::ZERO).y - 52.0).abs() < 0.01);
    view.wheel(Vec2::new(0.0, -1000.0), false);
    finish(&mut view);
    let bottom = view.to_window(Vec2::new(0.0, 1500.0));
    assert!((bottom.y - view.clear.bottom()).abs() < 0.01);
    view.reveal(Vec2::new(0.0, 100.0), Vec2::new(50.0, 200.0));
    view.settle();
    assert!((view.to_window(Vec2::new(0.0, 100.0)).y - 52.0).abs() < 0.01);
}

#[test]
fn a_wide_board_scrolls_sideways_within_its_ends() {
    let mut view = view(|_| Vec2::new(1700.0, 200.0));
    let left = |view: &View| view.to_window(Vec2::ZERO).x;
    let right = |view: &View| view.to_window(Vec2::new(1700.0, 0.0)).x;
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
        let mut view = view(|width| Vec2::new(width, 1500.0));
        view.wheel(Vec2::new(0.0, -3.0), false);
        view.zoom_to(60.0, pos2(500.0, 300.0), false);
        for _ in 0..frames {
            view.step(0.1 / frames as f32);
        }
        (view.lens.center, view.scale())
    };
    let ((a, small), (b, large)) = (after(6), after(24));
    assert!(a.distance(b) < 0.01 && (small - large).abs() < 1e-3);
}

#[test]
fn what_is_under_the_pointer_stays_there_in_every_frame_of_a_zoom() {
    let mut view = view(rows(12.0));
    let at = pos2(700.0, 330.0);
    view.zoom_to(120.0, at, false);
    finish(&mut view);
    let place = view.to_board(at);
    // Two notches in quick succession, the second while the first is under way.
    view.zoom_to(140.0, at, false);
    view.step(0.03);
    view.zoom_to(165.0, at, false);
    let mut before = view.scale();
    while view.step(1.0 / 144.0) {
        assert!(view.to_window(place).distance(at) < 0.1);
        assert!(view.scale() >= before, "it overshoots");
        before = view.scale();
    }
    assert!((view.percent() - 165.0).abs() < 0.01);
    assert!(view.to_window(place).distance(at) < 0.1);
}

#[test]
fn a_chosen_zoom_survives_more_gear_and_fit_ends_it() {
    let mut view = view(rows(3.0));
    let fit = |view: &mut View, count| {
        let board = rows(count);
        let width = view.fit(&board);
        view.set_board(board(width));
        width
    };
    let width = fit(&mut view, 9.0);
    view.zoom_to(130.0, view.clear.center(), false);
    assert!(!view.is_fitted());
    // Zooming never changes the rows.
    assert_eq!(fit(&mut view, 9.0), width);
    fit(&mut view, 14.0);
    assert!((view.percent() - 130.0).abs() < 0.01);
    view.show_all();
    assert!(view.percent() < 100.0 && view.is_fitted());
    assert_eq!(view.hidden(), Vec2::ZERO);
}

#[test]
fn a_dock_shrinks_the_board_without_changing_what_would_fit() {
    let mut view = view(rows(9.0));
    let (percent, undocked) = (view.percent(), view.undocked_percent());
    assert_eq!(percent, undocked);
    view.set_dock(200.0);
    assert!(view.percent() < percent);
    assert_eq!(view.undocked_percent(), undocked);
    assert_eq!(view.hidden(), Vec2::ZERO);
    finish(&mut view);
    let bottom = view.to_window(view.board).y;
    assert!(bottom <= view.clear.bottom() - 200.0, "{bottom}");
    view.set_dock(0.0);
    assert_eq!(view.percent(), percent);
    // A chosen size is kept, but its lowest row can still be scrolled to.
    view.zoom_to(100.0, view.clear.center(), true);
    view.set_dock(200.0);
    assert!((view.percent() - 100.0).abs() < 0.01);
    view.wheel(Vec2::new(0.0, -1000.0), true);
    view.settle();
    let bottom = view.to_window(view.board).y;
    assert!((bottom - view.clear.bottom() + 200.0).abs() < 0.01);
}

#[test]
fn zoom_stays_within_its_limits() {
    let mut view = view(rows(9.0));
    for (wanted, expected) in [(1.0, *ZOOMS.start()), (9000.0, *ZOOMS.end())] {
        view.zoom_to(wanted, view.clear.center(), true);
        assert!((view.percent() - expected).abs() < 0.01);
    }
}
