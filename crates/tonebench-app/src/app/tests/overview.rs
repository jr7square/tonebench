//! Seeing the whole chain, zooming, and the dashboard with large knobs.

use std::path::PathBuf;

use eframe::egui::{MouseWheelSource, MouseWheelUnit, Rect, TouchPhase};

use crate::app::{BlockId, Dashboard, notes::Note, overlay, tests::*};

const USUAL: [u32; 2] = [1360, 820];
/// The smallest window.
const SMALL: [u32; 2] = [760, 480];

const RIG: [&str; 10] = [
    "compressor",
    "emerald",
    "meridian",
    "overdrive",
    "chorus",
    "phaser",
    "delay",
    "dual_delay",
    "hall",
    "shimmer",
];

/// A window of this many points with a chain, and the drawer closed.
fn window(size: [u32; 2], effects: &[&str]) -> Harness {
    let mut harness = Harness::new(size, 1.0);
    harness.settle().unwrap();
    key(&mut harness, Key::G);
    let ctx = harness.ctx.clone();
    for id in effects {
        let effect = crate::app::effects::find(id).unwrap();
        harness.shell.add_after_selection(&ctx, effect);
    }
    harness.shell.selected = None;
    harness.settle().unwrap();
    harness
}

/// Clicks the enclosure of a block, where there is nothing else.
fn click_block(harness: &mut Harness, index: usize) {
    let rect = harness.shell.stage.block_rect(id(harness, index)).unwrap();
    let at = rect.left_center() + vec2(4.0, 0.0);
    press(harness, at);
    release(harness, at);
}

fn rects(harness: &Harness) -> Vec<Rect> {
    let chain = harness.shell.session.chain().iter();
    chain
        .map(|block| harness.shell.stage.block_rect(block.id).unwrap())
        .collect()
}

fn percent(harness: &Harness) -> f32 {
    harness.shell.stage.view.percent()
}

fn zoom(harness: &mut Harness, percent: f32) {
    let middle = harness.shell.board_area.center();
    harness.shell.stage.view.zoom_to(percent, middle, false);
    harness.settle().unwrap();
}

/// The middle of a control in the dashboard.
fn control(harness: &Harness, param: usize) -> Pos2 {
    harness.shell.dashboard.knob_rect(param).unwrap().center()
}

/// The block that the dashboard is open for.
fn open_for(harness: &Harness) -> Option<BlockId> {
    harness.shell.dashboard.block()
}

fn turn_wheel(harness: &mut Harness, at: Pos2, notches: f32, modifiers: Modifiers) {
    harness.move_to(at);
    harness.event(Event::ModifiersChanged(modifiers));
    harness.event(Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, notches),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
        modifiers,
    });
    harness.settle().unwrap();
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
}

#[test]
fn the_whole_chain_stays_in_view() {
    for (size, always_fits) in [
        (SMALL, 3),
        (USUAL, 14),
        ([1920, 1080], 20),
        ([700, 1400], 10),
    ] {
        let mut harness = window(size, &[]);
        let ctx = harness.ctx.clone();
        let mut last = f32::INFINITY;
        for count in 1..=20 {
            let effect = crate::app::effects::find(RIG[(count - 1) % RIG.len()]).unwrap();
            harness.shell.add_after_selection(&ctx, effect);
            harness.shell.selected = None;
            harness.settle().unwrap();
            let zoom = percent(&harness);
            assert!(zoom <= last + 0.5, "{size:?}, {count}: {last} to {zoom} %");
            last = zoom;
            let board = harness.shell.board_area;
            let is_in_view = rects(&harness)
                .iter()
                .all(|rect| board.contains_rect(*rect));
            if !is_in_view {
                assert!(count > always_fits, "{size:?}: {count} should fit");
                assert_eq!(zoom.round(), 20.0, "{size:?}, {count}");
                // The rest can be scrolled to.
                for index in [count - 1, 0] {
                    let id = id(&harness, index);
                    harness.shell.stage.reveal(id, true);
                    harness.settle().unwrap();
                    let rect = harness.shell.stage.block_rect(id).unwrap();
                    assert!(board.contains_rect(rect), "{size:?}, {count}: {index}");
                }
            }
        }
    }
}

#[test]
fn the_drawer_takes_its_room_from_the_chain() {
    let mut harness = window(USUAL, &RIG);
    let wide = percent(&harness);
    key(&mut harness, Key::G);
    // The list alone may fit beside the chain.
    assert!(percent(&harness) <= wide);
    click_section(&mut harness, Kind::Reverb);
    assert!(percent(&harness) < wide);
    let board = harness.shell.board_area;
    assert!(board.left() > 300.0);
    for rect in rects(&harness) {
        assert!(board.contains_rect(rect), "{rect} in {board}");
    }
}

#[test]
fn the_dashboard_and_the_drawer_share_any_window() {
    // The usual ones of the app and of the plugin show every section. Others scroll.
    for (size, all_in_sight) in [
        (USUAL, true),
        ([1180, 740], true),
        ([1077, 644], false),
        (SMALL, false),
    ] {
        let mut harness = window(size, &RIG);
        click_block(&mut harness, 1);
        let second = Some(id(&harness, 1));
        assert_eq!(open_for(&harness), second, "{size:?}");
        key(&mut harness, Key::G);
        assert!(harness.shell.drawer.is_some(), "{size:?}");
        assert_eq!(open_for(&harness), second, "{size:?}");
        if !all_in_sight {
            turn_wheel(&mut harness, pos2(30.0, 200.0), -40.0, Modifiers::NONE);
        }
        click_section(&mut harness, Kind::Utility);
        assert_eq!(harness.shell.open_section, Some(Kind::Utility), "{size:?}");
        assert_eq!(open_for(&harness), second, "{size:?}");
    }
}

#[test]
fn a_zoom_that_was_chosen_stays_until_fit() {
    let mut harness = window(USUAL, &RIG[..4]);
    let fitted = percent(&harness);
    click(&mut harness, "Zoom in");
    let chosen = percent(&harness);
    assert!(chosen > fitted);

    let ctx = harness.ctx.clone();
    for name in &RIG[4..] {
        let effect = crate::app::effects::find(name).unwrap();
        harness.shell.add_after_selection(&ctx, effect);
        harness.settle().unwrap();
    }
    assert_eq!(percent(&harness), chosen);
    key(&mut harness, Key::G);
    assert_eq!(percent(&harness), chosen, "opening the drawer");
    key(&mut harness, Key::G);

    harness.shell.selected = None;
    click(&mut harness, "Fit the whole chain");
    assert!(percent(&harness) < fitted, "there is more to show now");
    let board = harness.shell.board_area;
    assert!(
        rects(&harness)
            .iter()
            .all(|rect| board.contains_rect(*rect))
    );
}

#[test]
fn keys_and_the_wheel_zoom_the_board_and_nothing_else() {
    let mut harness = window(USUAL, &RIG[..5]);
    let fitted = percent(&harness);
    command(&mut harness, Key::Minus);
    let smaller = percent(&harness);
    assert!(smaller < fitted);
    command(&mut harness, Key::Equals);
    assert!(percent(&harness) > smaller);
    command(&mut harness, Key::Num0);
    assert_eq!(percent(&harness), fitted);
    assert_eq!(harness.ctx.zoom_factor(), 1.0);

    // The gear under the pointer stays there, and its knobs are left alone.
    let before = harness.shell.session.preset("");
    let knob = harness.shell.stage.knob_rect(id(&harness, 1), 0).unwrap();
    let at = knob.center();
    turn_wheel(&mut harness, at, 2.0, Modifiers::COMMAND);
    assert!(percent(&harness) > fitted);
    let knob = harness.shell.stage.knob_rect(id(&harness, 1), 0).unwrap();
    assert!(
        knob.center().distance(at) < 0.5,
        "{} from {at}",
        knob.center()
    );
    assert_eq!(harness.shell.session.preset(""), before);
}

#[test]
fn bare_board_can_be_dragged_along() {
    let mut harness = window(USUAL, &RIG);
    zoom(&mut harness, 100.0);
    let selected = id(&harness, 0);
    harness.shell.selected = Some(selected);
    harness.shell.stage.reveal(selected, true);
    harness.settle().unwrap();
    let first = rects(&harness)[0];
    let from = first.center_bottom() + vec2(0.0, 14.0);
    assert!(harness.shell.stage.hover().is_none());
    press(&mut harness, from);
    drag(&mut harness, from, from - vec2(0.0, 90.0));
    release(&mut harness, from - vec2(0.0, 90.0));
    let moved = rects(&harness)[0].top() - first.top();
    assert!((moved + 90.0).abs() < 1.0, "{moved}");
    assert_eq!(harness.shell.selected, Some(selected));
}

#[test]
fn the_dashboard_opens_for_gear_that_is_too_small() {
    let mut harness = window(USUAL, &RIG);
    assert_eq!(open_for(&harness), None);
    click_block(&mut harness, 6);
    assert_eq!(open_for(&harness), Some(id(&harness, 6)));
    // The board made room for it, and still shows everything.
    let panel = harness.shell.dashboard.rect();
    assert_eq!(panel.bottom(), 820.0);
    assert_eq!(panel.height(), Dashboard::height(820.0));
    for rect in rects(&harness) {
        let tools = panel.top() - overlay::STRIP;
        assert!(rect.bottom() < tools, "{rect} is behind it");
    }
    // Other gear takes its place without moving the board.
    let before = rects(&harness);
    click_block(&mut harness, 1);
    assert_eq!(open_for(&harness), Some(id(&harness, 1)));
    assert_eq!(rects(&harness), before);
    key(&mut harness, Key::Escape);
    assert_eq!(open_for(&harness), None);
    assert_eq!(harness.shell.dashboard.visible_height(), 0.0);

    // Up close, gear has its own knobs.
    zoom(&mut harness, 100.0);
    let first = id(&harness, 0);
    harness.shell.selected = Some(first);
    harness.settle().unwrap();
    assert_eq!(open_for(&harness), None);
}

#[test]
fn nothing_moves_under_a_button_that_is_held() {
    let mut harness = window(USUAL, &RIG);
    let before = rects(&harness);
    let at = before[6].left_center() + vec2(4.0, 0.0);
    press(&mut harness, at);
    for _ in 0..30 {
        harness.frame();
    }
    assert_eq!(harness.shell.selected, Some(id(&harness, 6)));
    assert_eq!(open_for(&harness), None);
    assert_eq!(rects(&harness)[0], before[0]);
    release(&mut harness, at);
    assert_eq!(open_for(&harness), Some(id(&harness, 6)));
}

#[test]
fn zooming_with_the_keyboard_keeps_the_selected_gear_in_sight() {
    for index in [0, 3, RIG.len() - 1] {
        let mut harness = window(USUAL, &RIG);
        harness.shell.selected = Some(id(&harness, index));
        harness.settle().unwrap();
        for _ in 0..6 {
            command(&mut harness, Key::Equals);
        }
        let (board, rect) = (harness.shell.board_area, rects(&harness)[index]);
        assert!(board.contains(rect.center()), "{index}: {rect} in {board}");
    }
}

#[test]
fn the_dashboard_does_not_come_and_go_at_the_edge() {
    let mut harness = window(USUAL, &RIG[..3]);
    let first = id(&harness, 0);
    harness.shell.selected = Some(first);
    for (percent, is_open) in [
        (60.0, false),
        (53.0, false),
        (51.0, false),
        (49.0, true),
        (51.0, true),
        (55.0, true),
        (57.0, false),
        (53.0, false),
    ] {
        zoom(&mut harness, percent);
        assert_eq!(open_for(&harness).is_some(), is_open, "at {percent} %");
    }
}

#[test]
fn opening_the_dashboard_is_never_a_reason_to_close_it() {
    // Every fitted size near the edge, which changes when the board gets smaller.
    for height in (460..=1000).step_by(20) {
        let mut harness = window([1360, height], &RIG[..4]);
        let undocked = harness.shell.stage.view.undocked_percent();
        let first = id(&harness, 0);
        harness.shell.selected = Some(first);
        let mut seen = vec![open_for(&harness).is_some()];
        for _ in 0..90 {
            harness.frame();
            let is_open = open_for(&harness).is_some();
            if seen.last() != Some(&is_open) {
                seen.push(is_open);
            }
        }
        assert!(seen.len() <= 2, "{height}: {seen:?}");
        assert_eq!(harness.shell.stage.view.undocked_percent(), undocked);
        // And it comes to rest.
        harness.settle().unwrap();
    }
}

#[test]
fn the_dashboard_turns_the_knob_on_the_pedal() {
    let mut harness = window(USUAL, &RIG);
    click_block(&mut harness, 6);
    let before = harness.shell.session.chain().to_vec();
    // The third knob, so that a mix-up shows.
    let from = control(&harness, 2);
    let to = from - vec2(0.0, 40.0);

    press(&mut harness, from);
    drag(&mut harness, from, to);
    assert!(value(&harness, 6, 2) > before[6].values[2], "live");
    key(&mut harness, Key::Escape);
    release(&mut harness, to);
    assert_eq!(harness.shell.session.chain(), before, "Escape cancels");
    assert!(open_for(&harness).is_some(), "and does no more than that");

    press(&mut harness, from);
    drag(&mut harness, from, to);
    release(&mut harness, to);
    let turned = value(&harness, 6, 2);
    assert!(turned > before[6].values[2]);
    let mut expected = before.clone();
    expected[6].values[2] = turned;
    assert_eq!(harness.shell.session.chain(), expected, "only that one");
    command(&mut harness, Key::Z);
    assert_eq!(harness.shell.session.chain(), before, "in one step");
    command(&mut harness, Key::Y);
    assert_eq!(harness.shell.session.chain(), expected);

    // Twice in a row puts it back to its default.
    for _ in 0..2 {
        harness.button(from, true);
        harness.frame();
        harness.button(from, false);
        harness.frame();
    }
    harness.settle().unwrap();
    assert_eq!(value(&harness, 6, 2), before[6].values[2]);

    turn_wheel(&mut harness, from, 1.0, Modifiers::NONE);
    let coarse = value(&harness, 6, 2) - before[6].values[2];
    assert!(coarse > 0.0);
    turn_wheel(&mut harness, from, 1.0, Modifiers::SHIFT);
    let fine = value(&harness, 6, 2) - before[6].values[2] - coarse;
    assert!(fine > 0.0 && fine < coarse / 2.0, "{fine} and {coarse}");
}

#[test]
fn the_dashboard_switches_gear_on_and_off() {
    let mut harness = window(USUAL, &RIG);
    click_block(&mut harness, 1);
    let panel = harness.shell.dashboard.rect();
    // Its footswitch is found by where the pointer finds one.
    let mut places = (0..40).flat_map(|x| (0..20).map(move |y| vec2(x as f32, y as f32) * 10.0));
    let footswitch = places.find(|offset| {
        harness.move_to(panel.min + *offset);
        harness.frame();
        let part = harness.shell.dashboard.hovered_part();
        matches!(part, Some(crate::scene::PartKind::Footswitch { .. }))
    });
    let at = panel.min + footswitch.unwrap();
    press(&mut harness, at);
    release(&mut harness, at);
    assert!(harness.shell.session.chain()[1].bypassed);
    command(&mut harness, Key::Z);
    assert!(!harness.shell.session.chain()[1].bypassed);
}

#[test]
fn values_can_be_typed_into_the_dashboard() {
    let mut harness = window(USUAL, &RIG);
    click_block(&mut harness, 6);
    let before = value(&harness, 6, 1);
    let at = harness.shell.dashboard.value_rect(1).unwrap().center();
    press(&mut harness, at);
    release(&mut harness, at);
    harness.event(Event::Text("6.1".into()));
    harness.settle().unwrap();
    key(&mut harness, Key::Enter);
    // This feedback goes up to 110 %.
    let typed = value(&harness, 6, 1);
    assert!((typed - 67.1).abs() < 1e-3, "{typed}");
    // The keyboard goes on with the same knob.
    key(&mut harness, Key::ArrowUp);
    assert!(value(&harness, 6, 1) > typed);
    command(&mut harness, Key::Z);
    command(&mut harness, Key::Z);
    assert_eq!(value(&harness, 6, 1), before);
}

#[test]
fn looking_at_a_number_does_not_change_the_value() {
    let mut harness = window(USUAL, &RIG);
    click_block(&mut harness, 6);
    let delay = id(&harness, 6);
    for (param, exact) in [(0, 420.4321), (1, 43.21)] {
        harness.shell.session.set_value(delay, param, exact);
        harness.shell.session.commit();
        let at = harness.shell.dashboard.value_rect(param).unwrap();
        for leave in [Key::Enter, Key::Tab, Key::Escape] {
            press(&mut harness, at.center());
            release(&mut harness, at.center());
            assert!(harness.shell.editing.is_some(), "{leave:?}");
            key(&mut harness, leave);
            harness.settle().unwrap();
            assert!(harness.shell.editing.is_none(), "{leave:?}");
            assert_eq!(value(&harness, 6, param), exact, "{leave:?}");
        }
    }
}

#[test]
fn wheel_notches_turn_from_one_tidy_number_to_the_next() {
    let mut harness = window(USUAL, &["parabola"; 14]);
    click_block(&mut harness, 6);
    let parabola = id(&harness, 6);
    // Not between two numbers of the dial, a millisecond, and mode 5 of 7.
    for (param, exact, [up, fine]) in [
        (2, 4.321, [4.8, 4.9]),
        (1, 400.0, [410.0, 411.0]),
        (0, 5.0, [6.0, 7.0]),
    ] {
        harness.shell.session.set_value(parabola, param, exact);
        harness.shell.session.commit();
        harness.settle().unwrap();
        let at = control(&harness, param);
        turn_wheel(&mut harness, at, 1.0, Modifiers::NONE);
        harness.settle().unwrap();
        assert!((value(&harness, 6, param) - up).abs() < 1e-2, "{param}");
        turn_wheel(&mut harness, at, 1.0, Modifiers::SHIFT);
        harness.settle().unwrap();
        let now = value(&harness, 6, param);
        assert!((now - fine).abs() < 1e-2, "{param}: {now}");
    }
    // A touchpad gives a notch in parts, and none of them is lost.
    let at = control(&harness, 0);
    harness.move_to(at);
    for _ in 0..4 {
        harness.event(Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, -12.5),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        });
        harness.frame();
    }
    harness.settle().unwrap();
    assert_eq!(value(&harness, 6, 0), 6.0);
    command(&mut harness, Key::Z);
    assert_eq!(value(&harness, 6, 0), 7.0);
}

#[test]
fn a_time_in_the_dashboard_can_follow_the_tempo() {
    let mut harness = window(USUAL, &RIG);
    click_block(&mut harness, 6);
    click(&mut harness, "1/4 dotted");
    let delay = id(&harness, 6);
    let note = harness.shell.session.note(delay, 0).unwrap().0;
    assert_eq!(note.to_string(), "1/4.");
    assert_eq!(open_for(&harness), Some(delay));
}

#[test]
fn small_knobs_on_the_board_are_out_of_reach() {
    let mut harness = window(USUAL, &RIG);
    let before = harness.shell.session.preset("");
    let knob = harness.shell.stage.knob_rect(id(&harness, 6), 0).unwrap();
    let at = knob.center();
    turn_wheel(&mut harness, at, 1.0, Modifiers::NONE);
    press(&mut harness, at);
    release(&mut harness, at);
    assert_eq!(harness.shell.session.preset(""), before);
    // The click selects the pedal, whose knobs are then there in large.
    assert_eq!(open_for(&harness), Some(id(&harness, 6)));
}

#[test]
fn the_dashboard_has_room_for_all_gear_in_the_smallest_window() {
    for effect in crate::app::effects::all() {
        let mut harness = window(SMALL, &["gain", "gain", "gain", effect.id]);
        zoom(&mut harness, 30.0);
        let last = id(&harness, 3);
        harness.shell.selected = Some(last);
        harness.settle().unwrap();
        let dashboard = &harness.shell.dashboard;
        assert_eq!(dashboard.block(), Some(last), "{}", effect.id);
        let mut taken = vec![dashboard.name_rect().unwrap()];
        for param in 0..effect.params.len() {
            let window = dashboard.value_rect(param).unwrap();
            let knob = dashboard.knob_rect(param).unwrap();
            assert!(knob.width() >= 24.0, "{}: {}", effect.id, knob.width());
            for rect in [window, knob.shrink(1.0)] {
                assert!(
                    dashboard.rect().contains_rect(rect),
                    "{}: {rect}",
                    effect.id
                );
                let other = taken.iter().find(|other| other.intersects(rect));
                assert_eq!(other, None, "{}: {rect}", effect.id);
                taken.push(rect);
            }
        }
    }
}

#[test]
fn the_dashboard_goes_when_its_gear_does() {
    let mut harness = window(USUAL, &RIG);
    click_block(&mut harness, 3);
    key(&mut harness, Key::Delete);
    assert_eq!(chain(&harness).len(), RIG.len() - 1);
    let selected = harness.shell.selected;
    assert_eq!(open_for(&harness), selected);
    command(&mut harness, Key::Z);
    // The next step back takes away what was added last.
    let last = RIG.len() - 1;
    click_block(&mut harness, last);
    assert_eq!(open_for(&harness), Some(id(&harness, last)));
    command(&mut harness, Key::Z);
    assert_eq!(chain(&harness).len(), last);
    assert_eq!(open_for(&harness), None);
}

/// Draws the overview into PNG files, to be looked at.
#[test]
#[ignore = "needs a graphics device, and a folder in TONEBENCH_PICTURES"]
fn pictures() {
    use crate::app::offscreen::{Gpu, save};
    let out = PathBuf::from(std::env::var_os("TONEBENCH_PICTURES").unwrap());
    let picture = |name: &str, size: [u32; 2], effects: &[&str], select: Option<usize>| {
        let scale = 1.0;
        let mut harness = window(size, effects);
        let gpu = Gpu::new(size, scale).unwrap();
        if let Some(index) = select {
            let id = id(&harness, index);
            harness.shell.selected = Some(id);
            harness.settle().unwrap();
        }
        harness.move_to(pos2(2.0, 2.0));
        harness.settle().unwrap();
        save(&gpu, &mut harness, &out.join(format!("{name}.png"))).unwrap();
    };
    let twenty: Vec<_> = RIG.iter().chain(&RIG).copied().collect();
    picture("5-pedals", USUAL, &RIG[..5], None);
    picture("10-pedals", USUAL, &RIG, None);
    picture("10-delay", USUAL, &RIG, Some(6));
    picture("10-emerald", USUAL, &RIG, Some(1));
    picture("20-pedals", USUAL, &twenty, None);
    let mixed = [
        "compressor",
        "emerald",
        "nam",
        "cab",
        "chorus",
        "reverb",
        "eq",
        "gate",
        "escapement",
        "hall",
    ];
    let split = ["compressor", "eq", "gate", "split", "emerald", "nam", "cab"];
    picture("split", USUAL, &split, Some(3));
    picture("amp", USUAL, &mixed, Some(2));
    picture("eq", USUAL, &mixed, Some(6));
    picture("narrow-eq", SMALL, &mixed, Some(6));
    picture("narrow-amp", SMALL, &mixed, Some(2));

    // While it slides up, with a delay that follows the tempo.
    let mut harness = window(USUAL, &RIG);
    let gpu = Gpu::new(USUAL, 1.0).unwrap();
    let delay = id(&harness, 6);
    harness
        .shell
        .session
        .set_note(delay, 0, Some(Note::DOTTED_EIGHTH));
    harness.shell.selected = Some(delay);
    for _ in 0..7 {
        harness.frame();
    }
    save(&gpu, &mut harness, &out.join("sliding.png")).unwrap();
    harness.settle().unwrap();
    let time = control(&harness, 0);
    press(&mut harness, time);
    release(&mut harness, time);
    save(&gpu, &mut harness, &out.join("synced.png")).unwrap();
}
