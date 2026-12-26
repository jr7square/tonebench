//! Tapping and choosing note lengths where a player finds them: under a pedal, in
//! the dashboard and next to a knob.

use std::path::PathBuf;

use eframe::egui::{MouseWheelSource, MouseWheelUnit, PointerButton, TouchPhase};

use super::*;
use crate::app::notes::Note;

const USUAL: [u32; 2] = [1360, 820];
/// The smallest window.
const SMALL: [u32; 2] = [760, 480];

/// A window with a chain that sees nothing selected, and the drawer closed.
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

fn follow(harness: &mut Harness, index: usize, param: usize, note: &str) {
    let id = id(harness, index);
    let note: Note = note.parse().unwrap();
    harness.shell.session.set_note(id, param, Some(note));
}

/// Draws the controls into PNG files, to be looked at.
#[test]
#[ignore = "needs a graphics device, and a folder in TONEBENCH_PICTURES"]
fn pictures() {
    use crate::app::offscreen::{Gpu, save};
    let out = PathBuf::from(std::env::var_os("TONEBENCH_PICTURES").unwrap());
    let picture = |name: &str, size: [u32; 2], effects: &[&str], act: &dyn Fn(&mut Harness)| {
        let mut harness = window(size, effects);
        let gpu = Gpu::new(size, 1.0).unwrap();
        act(&mut harness);
        harness.settle().unwrap();
        // On the beat.
        let beat = |harness: &Harness| {
            let uses = harness.shell.session.uses_tempo();
            !uses || harness.shell.tempo.light > 0.9
        };
        for _ in 0..200 {
            if beat(&harness) {
                break;
            }
            harness.frame();
        }
        save(&gpu, &mut harness, &out.join(format!("{name}.png"))).unwrap();
    };
    let select = |index: usize| {
        move |harness: &mut Harness| harness.shell.selected = Some(id(harness, index))
    };
    let nothing = |_: &mut Harness| {};
    let delays = ["delay", "digital", "ping_pong", "dual_delay", "reverse"];
    picture("delays", USUAL, &delays, &|h| {
        follow(h, 0, 0, "1/8.");
        follow(h, 1, 0, "1/4");
        follow(h, 3, 0, "1/8.");
        follow(h, 3, 1, "1/4");
    });
    let classics = ["capstan", "parabola", "ridgeline", "stillwater"];
    picture("classics", USUAL, &classics, &|h| {
        follow(h, 0, 0, "1/8.");
        follow(h, 2, 0, "1/8T");
    });
    picture(
        "tremolos",
        USUAL,
        &["tremolo", "vibrato", "firefly", "chorus"],
        &nothing,
    );
    for (name, size) in [("usual", USUAL), ("small", SMALL)] {
        picture(
            &format!("dual-{name}"),
            size,
            &["gain", "dual_delay", "hall"],
            &|h| {
                follow(h, 1, 0, "1/8.");
                select(1)(h);
            },
        );
        picture(
            &format!("tape-{name}"),
            size,
            &["gain", "delay", "hall"],
            &select(1),
        );
        picture(
            &format!("parabola-{name}"),
            size,
            &["gain", "parabola", "hall"],
            &|h| {
                follow(h, 1, 0, "1/16T");
                select(1)(h);
            },
        );
        picture(
            &format!("chorus-{name}"),
            size,
            &["gain", "chorus", "hall"],
            &select(1),
        );
        picture(
            &format!("still-{name}"),
            size,
            &["gain", "stillwater", "hall"],
            &select(1),
        );
        picture(
            &format!("chooser-{name}"),
            size,
            &["gain", "dual_delay", "hall"],
            &|h| {
                follow(h, 1, 0, "1/8.");
                h.settle().unwrap();
                click(
                    h,
                    "Note length of Dual Delay, Left 1/8 dotted, Right 500 ms",
                );
            },
        );
        picture(
            &format!("more-{name}"),
            size,
            &["gain", "delay", "hall"],
            &|h| {
                select(1)(h);
                h.settle().unwrap();
                click(h, "More notes");
            },
        );
        picture(&format!("large-{name}"), size, &["delay"], &|h| {
            let middle = h.shell.board_area.center();
            h.shell
                .stage
                .view
                .zoom_to(if size == SMALL { 60.0 } else { 100.0 }, middle, false);
            select(0)(h);
            h.settle().unwrap();
            let knob = h.shell.stage.knob_rect(id(h, 0), 0).unwrap().center();
            press(h, knob);
            release(h, knob);
        });
    }
    let many = [
        "compressor",
        "emerald",
        "delay",
        "overdrive",
        "chorus",
        "phaser",
        "ridgeline",
        "dual_delay",
        "hall",
        "shimmer",
        "tremolo",
        "digital",
    ];
    picture("many", USUAL, &many, &|h| follow(h, 7, 0, "1/8."));
    picture("many-small", SMALL, &many, &|h| follow(h, 7, 0, "1/8."));
}

fn note(harness: &Harness, index: usize, param: usize) -> Option<String> {
    let note = harness.shell.session.note(id(harness, index), param);
    note.map(|(note, _)| note.to_string())
}

fn wait(harness: &mut Harness, frames: usize) {
    for _ in 0..frames {
        harness.frame();
    }
}

/// Presses and releases `at` every half second, which is a tempo of 120, or slower.
fn tap(harness: &mut Harness, at: Pos2, times: usize, seconds: f32) {
    let frames = (seconds * 144.0) as usize;
    for _ in 0..times {
        harness.move_to(at);
        harness.event(button(at, true));
        harness.frame();
        harness.event(button(at, false));
        harness.frame();
        wait(harness, frames - 2);
    }
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn tapping_on_a_free_delay_makes_it_follow_in_one_step() {
    let mut harness = window(USUAL, &["gain", "delay", "chorus"]);
    let before = harness.shell.session.snapshot().clone();
    let at = find(&harness, "Tap the tempo of Tape Echo");
    tap(&mut harness, at, 1, 0.75);
    // One tap is not a tempo yet.
    assert!(*harness.shell.session.snapshot() == before);
    tap(&mut harness, at, 3, 0.75);
    wait(&mut harness, 200);
    assert_eq!(harness.shell.session.tempo(), 80.0);
    assert_eq!(note(&harness, 1, 0).as_deref(), Some("1/8."));
    assert_eq!(harness.shell.session.chain()[1].values[0], 562.5);
    // Nothing else changed, was selected or moved.
    assert_eq!(note(&harness, 2, 0), None);
    assert_eq!(harness.shell.selected, None);
    command(&mut harness, Key::Z);
    assert!(*harness.shell.session.snapshot() == before);
}

#[test]
fn tapping_keeps_the_notes_that_were_chosen() {
    let mut harness = window(USUAL, &["dual_delay"]);
    follow(&mut harness, 0, 1, "1/2");
    harness.settle().unwrap();
    let at = find(&harness, "Tap the tempo of Dual Delay");
    tap(&mut harness, at, 3, 0.6);
    assert_eq!(harness.shell.session.tempo(), 100.0);
    assert_eq!(note(&harness, 0, 0), None);
    assert_eq!(note(&harness, 0, 1).as_deref(), Some("1/2"));
}

#[test]
fn a_note_is_two_clicks_from_the_pedal() {
    for size in [USUAL, SMALL] {
        let mut harness = window(size, &["gain", "dual_delay"]);
        click(
            &mut harness,
            "Note length of Dual Delay, Left 375 ms, Right 500 ms",
        );
        click(&mut harness, "1/4 dotted");
        assert_eq!(note(&harness, 1, 0).as_deref(), Some("1/4."));
        // It stays open to try others, also for the other side.
        click(&mut harness, "Notes of Right");
        click(&mut harness, "1/8 triplet");
        assert_eq!(note(&harness, 1, 1).as_deref(), Some("1/8T"));
        click(&mut harness, "Free time");
        assert_eq!(note(&harness, 1, 1), None);
        assert_eq!(harness.shell.selected, None);
        key(&mut harness, Key::Escape);
        assert!(harness.shell.tempo.chooser.is_none());
        // A click elsewhere closes it too.
        click(
            &mut harness,
            "Note length of Dual Delay, Left 1/4 dotted, Right 167 ms",
        );
        assert!(harness.shell.tempo.chooser.is_some());
        click(&mut harness, "Zoom out");
        assert!(harness.shell.tempo.chooser.is_none());
    }
}

#[test]
fn the_dashboard_sets_notes_and_taps() {
    for size in [USUAL, SMALL] {
        for effect in crate::app::effects::all() {
            let params = crate::app::notes::of_tempo(effect);
            if params.is_empty() {
                continue;
            }
            let mut harness = window(size, &["gain", "gain", "gain", effect.id]);
            harness.shell.selected = Some(id(&harness, 3));
            zoom_out(&mut harness);
            for (label, text) in [("1/4", "1/4"), ("1/8 dotted", "1/8.")] {
                click(&mut harness, label);
                assert_eq!(
                    note(&harness, 3, params[0]).as_deref(),
                    Some(text),
                    "{}",
                    effect.id
                );
            }
            if let [_, second, ..] = params[..] {
                click(
                    &mut harness,
                    &format!("Notes of {}", effect.params[second].name),
                );
                click(&mut harness, "1/8");
                assert_eq!(
                    note(&harness, 3, second).as_deref(),
                    Some("1/8"),
                    "{}",
                    effect.id
                );
            }
            click(&mut harness, "More notes");
            click(&mut harness, "1/2");
            let last = *params.get(1).unwrap_or(&params[0]);
            assert_eq!(
                note(&harness, 3, last).as_deref(),
                Some("1/2"),
                "{}",
                effect.id
            );
            key(&mut harness, Key::Escape);
            click(&mut harness, "Free time");
            assert_eq!(note(&harness, 3, last), None, "{}", effect.id);
            let at = find(&harness, &format!("Tap the tempo with {}", effect.name));
            tap(&mut harness, at, 3, 0.6);
            assert_eq!(harness.shell.session.tempo(), 100.0, "{}", effect.id);
            assert!(harness.shell.session.uses_tempo(), "{}", effect.id);
        }
    }
}

fn zoom_out(harness: &mut Harness) {
    let middle = harness.shell.board_area.center();
    harness.shell.stage.view.zoom_to(30.0, middle, false);
    harness.settle().unwrap();
}

#[test]
fn the_tap_in_the_top_bar_offers_to_make_delays_follow() {
    let mut harness = window(USUAL, &["delay", "chorus", "reverse"]);
    let at = find(&harness, "Tap tempo");
    tap(&mut harness, at, 3, 0.6);
    assert_eq!(harness.shell.session.tempo(), 100.0);
    assert!(!harness.shell.session.uses_tempo());
    let at = find(&harness, "Follow the tempo");
    press(&mut harness, at);
    release(&mut harness, at);
    assert_eq!(note(&harness, 0, 0).as_deref(), Some("1/8."));
    assert_eq!(note(&harness, 2, 0).as_deref(), Some("1/4"));
    assert_eq!(note(&harness, 1, 0), None);
    assert_eq!(harness.shell.session.tempo(), 100.0);
    command(&mut harness, Key::Z);
    assert!(!harness.shell.session.uses_tempo());
    assert_eq!(harness.shell.session.tempo(), 100.0);
}

#[test]
fn a_pedal_is_still_dragged_by_everything_but_its_box() {
    let mut harness = window(USUAL, &["delay", "gain", "gain"]);
    let delay = id(&harness, 0);
    let gear = harness.shell.stage.block_rect(delay).unwrap();
    // The box moves nothing.
    let tag = find(&harness, "Tap the tempo of Tape Echo");
    press(&mut harness, tag);
    drag(&mut harness, tag, tag + vec2(500.0, 0.0));
    release(&mut harness, tag + vec2(500.0, 0.0));
    assert_eq!(id(&harness, 0), delay);
    assert_eq!(harness.shell.selected, None);
    // Just above it is the pedal, whose box comes along.
    let grip = gear.center_bottom() - vec2(gear.width() * 0.3, 6.0);
    press(&mut harness, grip);
    drag(&mut harness, grip, grip + vec2(560.0, 0.0));
    release(&mut harness, grip + vec2(560.0, 0.0));
    assert_ne!(id(&harness, 0), delay);
    let gear = harness.shell.stage.block_rect(delay).unwrap();
    let tag = harness.shell.tapes[0];
    assert!((tag.center().x - gear.center().x).abs() < 1.0);
    assert!(tag.top() < gear.bottom() && tag.bottom() > gear.bottom());
}

#[test]
fn a_box_stays_clear_of_controls_and_neighbours() {
    for size in [USUAL, SMALL] {
        let effects = [
            "gain",
            "ridgeline",
            "dual_delay",
            "firefly",
            "tremolo",
            "digital",
        ];
        let harness = window(size, &effects);
        let shell = &harness.shell;
        let tags = &shell.tapes;
        assert_eq!(tags.len(), 5);
        for (index, tag) in tags.iter().enumerate() {
            assert!(tags[..index].iter().all(|other| !other.intersects(*tag)));
            for block in shell.session.chain() {
                for param in 0..block.effect.params.len() {
                    let Some(knob) = shell.stage.knob_rect(block.id, param) else {
                        continue;
                    };
                    assert!(!knob.shrink(1.0).intersects(*tag), "{}", block.effect.id);
                }
            }
        }
    }
}

#[test]
fn copies_and_presets_keep_notes() {
    let effects = ["moonrise", "cremona", "firefly", "delay"];
    let mut harness = window(USUAL, &effects);
    for (index, id) in effects.iter().enumerate() {
        let effect = crate::app::effects::find(id).unwrap();
        for param in crate::app::notes::of_tempo(effect) {
            follow(&mut harness, index, param, "1/4");
        }
    }
    let session = &mut harness.shell.session;
    let chain = session.chain().to_vec();
    let copy = session.duplicate(chain[3].id).unwrap();
    assert_eq!(session.block(copy).unwrap().notes, chain[3].notes);
    let preset = session.preset("Notes");
    session.load(&preset).unwrap();
    for (now, before) in session.chain().iter().zip(&chain) {
        assert_eq!((&now.notes, &now.values), (&before.notes, &before.values));
    }
}

#[test]
fn one_wheel_notch_is_one_note() {
    // On the board, and in the dashboard.
    for far in [false, true] {
        let mut harness = window(USUAL, &["delay"]);
        follow(&mut harness, 0, 0, "1/16");
        if far {
            harness.shell.selected = Some(id(&harness, 0));
            zoom_out(&mut harness);
        } else {
            let middle = harness.shell.board_area.center();
            harness.shell.stage.view.zoom_to(100.0, middle, false);
            harness.settle().unwrap();
        }
        let delay = id(&harness, 0);
        let knob = if far {
            harness.shell.dashboard.knob_rect(0).unwrap()
        } else {
            harness.shell.stage.knob_rect(delay, 0).unwrap()
        };
        let expected = [
            "1/8T", "1/16.", "1/8", "1/4T", "1/8.", "1/4", "1/2T", "1/4.", "1/2",
        ];
        let mut wheel = |notches: f32| {
            harness.move_to(knob.center());
            harness.event(Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta: vec2(0.0, notches),
                phase: TouchPhase::Move,
                source: MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            });
            wait(&mut harness, 100);
            note(&harness, 0, 0).unwrap()
        };
        for text in expected {
            assert_eq!(wheel(1.0), text, "far: {far}");
        }
        for text in expected.iter().rev().skip(1) {
            assert_eq!(wheel(-1.0), *text, "far: {far}");
        }
    }
}

#[test]
fn only_what_follows_the_tempo_keeps_the_window_awake() {
    let mut harness = window(USUAL, &["delay", "tremolo"]);
    wait(&mut harness, 400);
    assert_eq!(harness.repaint, Duration::MAX);
    // A single tap is forgotten.
    let at = find(&harness, "Tap the tempo of Tape Echo");
    tap(&mut harness, at, 1, 0.5);
    assert!(harness.repaint < Duration::MAX);
    wait(&mut harness, 1500);
    assert_eq!(harness.repaint, Duration::MAX);
    // With reduced motion, nothing blinks.
    harness.shell.stage.set_reduced_motion(true);
    follow(&mut harness, 0, 0, "1/4");
    wait(&mut harness, 400);
    assert_eq!(harness.repaint, Duration::MAX);
}

/// Goes on with Tab to something and presses Enter.
fn tab_to(harness: &mut Harness, label: &str) {
    for _ in 0..80 {
        key(harness, Key::Tab);
        let at = find(harness, label);
        let focused = harness.ctx.memory(|memory| memory.focused());
        let response = focused.and_then(|id| harness.ctx.read_response(id));
        if response.is_some_and(|response| response.rect.center().distance(at) < 1.0) {
            key(harness, Key::Enter);
            return;
        }
    }
    panic!("the keyboard cannot reach {label:?}");
}

#[test]
fn notes_and_taps_work_with_the_keyboard() {
    let mut harness = window(USUAL, &["delay"]);
    tab_to(&mut harness, "Note length of Tape Echo, Time 420 ms");
    assert!(harness.shell.tempo.chooser.is_some());
    tab_to(&mut harness, "Tap tempo here");
    wait(&mut harness, 70);
    key(&mut harness, Key::Enter);
    assert_eq!(note(&harness, 0, 0).as_deref(), Some("1/8."));
    tab_to(&mut harness, "1/4");
    assert_eq!(note(&harness, 0, 0).as_deref(), Some("1/4"));
    key(&mut harness, Key::Escape);
    assert!(harness.shell.tempo.chooser.is_none());
}
