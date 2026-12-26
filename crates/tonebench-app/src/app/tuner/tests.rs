//! The tuner as a player uses it.

use std::time::Duration;

use eframe::egui::{
    self, Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, TouchPhase, ViewportCommand,
    accesskit::{Node, Toggled},
    pos2, vec2,
};
use glam::Vec2;

use crate::app::{
    audio::State,
    chrome::BAR_HEIGHT,
    document::{Leave, Popup},
    effects,
    offscreen::{Harness, Tone},
    tests::{click, command, drag, find, harness, key, press, release},
};

/// An open tuner without live audio.
fn tuner() -> Harness {
    let mut harness = harness(&["gain"]);
    key(&mut harness, Key::T);
    harness
}

fn play(harness: &mut Harness, frequency: f64, seconds: f64) {
    harness.tone = Some(Tone::new(frequency));
    for _ in 0..(seconds * 144.0) as usize {
        harness.frame();
    }
}

fn node<'a>(harness: &'a Harness, label: &str) -> &'a Node {
    let mut nodes = harness.nodes.iter().map(|(_, node)| node);
    let node = nodes.find(|node| node.label() == Some(label));
    node.unwrap_or_else(|| panic!("no {label:?}"))
}

fn shows(harness: &Harness, label: &str) -> bool {
    let mut nodes = harness.nodes.iter().map(|(_, node)| node);
    nodes.any(|node| node.label() == Some(label))
}

#[test]
fn sound_comes_back_however_the_tuner_is_closed() {
    let muted = |harness: &Harness| harness.shell.session.is_muted();
    let mut harness = harness(&["gain"]);
    assert!(!muted(&harness));
    let ways: [fn(&mut Harness); 4] = [
        |harness| key(harness, Key::T),
        |harness| key(harness, Key::Escape),
        |harness| click(harness, "Close tuner"),
        |harness| click(harness, "Tuner"),
    ];
    for close in ways {
        click(&mut harness, "Tuner");
        assert!(muted(&harness));
        close(&mut harness);
        assert!(harness.shell.tuner.is_none());
        assert!(!muted(&harness));
    }

    // It follows the switch, too.
    key(&mut harness, Key::T);
    click(&mut harness, "Mute while tuning");
    assert!(!muted(&harness));
    let switch = node(&harness, "Mute while tuning");
    assert_eq!(switch.toggled(), Some(Toggled::False));
    key(&mut harness, Key::M);
    assert!(muted(&harness));

    // Closing the window is refused, because there is unsaved work.
    harness.close_requested = true;
    harness.frame();
    assert!(harness.commands.contains(&ViewportCommand::CancelClose));
    harness.settle().unwrap();
    assert!(matches!(harness.shell.popup, Some(Popup::Unsaved(_))));
    click(&mut harness, "Cancel");
    key(&mut harness, Key::Escape);
    assert!(!muted(&harness));
}

#[test]
fn a_new_engine_is_as_silent_as_the_old_one() {
    let mut harness = tuner();
    let session = &mut harness.shell.session;
    let (controller, _processor) = effects::engine(44_100.0, 64);
    session.connect(controller);
    assert!(!session.is_muted());
    // Before anything is played.
    session.sync_engine().unwrap();
    assert!(session.is_muted());

    // And one that starts after the tuner was closed is not.
    key(&mut harness, Key::T);
    let (controller, _processor) = effects::engine(48_000.0, 64);
    harness.shell.session.connect(controller);
    harness.settle().unwrap();
    assert!(!harness.shell.session.is_muted());
}

#[test]
fn a_busy_engine_is_told_to_be_heard_later() {
    let mut harness = tuner();
    let (controller, mut processor) = effects::engine(48_000.0, 64);
    let session = &mut harness.shell.session;
    session.connect(controller);
    session.set_muted(true);
    while !session.sync_engine().unwrap().busy {
        let id = session.chain()[0].id;
        let value = session.chain()[0].values[0];
        session.set_value(id, 0, if value > 0.0 { -1.0 } else { 1.0 });
    }
    session.set_muted(false);
    let _ = session.sync_engine();
    processor.settle();
    session.sync_engine().unwrap();
    assert!(!session.is_muted());
}

#[test]
fn strings_are_tuned_one_after_the_other() {
    let mut harness = tuner();
    play(&mut harness, 80.5, 0.5);
    find(&harness, "E 2, tune up");
    let meter = node(&harness, "Distance from the note");
    let flat = meter.numeric_value().unwrap();
    assert!((flat + 40.6).abs() < 0.2, "{flat}");
    play(&mut harness, 82.41, 1.2);
    find(&harness, "E 2, in tune");
    find(&harness, "String 6, E 2, in tune");
    play(&mut harness, 110.0, 1.2);
    find(&harness, "A 2, in tune");
    find(&harness, "String 5, A 2, in tune");
    find(&harness, "String 6, E 2, in tune");
    find(&harness, "String 4, D 3");

    // Another tuning needs other strings.
    harness.press(Modifiers::NONE, Key::ArrowRight);
    harness.frame();
    find(&harness, "String 5, A flat 2");
    assert!(!shows(&harness, "String 5, A 2, in tune"));
}

#[test]
fn says_what_is_wrong_when_there_is_no_note() {
    let mut harness = tuner();
    find(&harness, "No live audio");
    harness.shell.audio.state = State::Failed("The audio server stopped".to_owned());
    harness.settle().unwrap();
    find(&harness, "Audio is off. The audio server stopped");
    click(&mut harness, "Choose input");
    assert!(matches!(harness.shell.popup, Some(Popup::Audio(_))));
    key(&mut harness, Key::Escape);
    assert!(harness.shell.tuner.is_some(), "still open behind it");

    play(&mut harness, 0.0, 1.0);
    find(&harness, "Play a string");
    play(&mut harness, 0.0, 2.0);
    find(&harness, "No signal");
    play(&mut harness, 194.0, 0.3);
    find(&harness, "G 3, tune up");
    play(&mut harness, 0.0, 1.0);
    find(&harness, "Play a string");
}

#[test]
fn knobs_strings_and_keys_do_the_same() {
    let mut harness = tuner();
    let settings = |harness: &Harness| harness.shell.store.settings.tuner.clone();
    key(&mut harness, Key::ArrowUp);
    assert_eq!(settings(&harness).reference, 441.0);
    harness.press(Modifiers::SHIFT, Key::ArrowDown);
    assert_eq!(settings(&harness).reference, 440.9);

    let knob = find(&harness, "Reference pitch");
    press(&mut harness, knob);
    drag(&mut harness, knob, knob - vec2(0.0, 300.0));
    release(&mut harness, knob);
    assert_eq!(settings(&harness).reference, 450.0);
    assert_eq!(node(&harness, "Reference pitch").value(), Some("450.0 Hz"));
    key(&mut harness, Key::R);
    assert_eq!(settings(&harness).reference, 440.0);

    let knob = find(&harness, "Tuning");
    press(&mut harness, knob);
    drag(&mut harness, knob, knob - vec2(0.0, 40.0));
    release(&mut harness, knob);
    assert_eq!(settings(&harness).tuning, "drop-d");
    click(&mut harness, "Tuning, Drop D");
    click(&mut harness, "DADGAD D A D G A D");
    assert_eq!(settings(&harness).tuning, "dadgad");

    let pinned = |harness: &Harness| harness.shell.tuner.as_ref().unwrap().pinned;
    click(&mut harness, "String 6, D 2");
    assert_eq!(pinned(&harness), Some(0));
    key(&mut harness, Key::Num1);
    assert_eq!(pinned(&harness), Some(5));
    key(&mut harness, Key::Num1);
    assert_eq!(pinned(&harness), None);
    key(&mut harness, Key::Num9);
    assert_eq!(pinned(&harness), None);

    // Every control can be reached with Tab.
    let mut reached = Vec::new();
    for _ in 0..40 {
        key(&mut harness, Key::Tab);
        let focused = harness.ctx.memory(|memory| memory.focused());
        reached.extend(focused);
    }
    let widgets = [
        super::knob_widget(0),
        super::knob_widget(1),
        super::mute_widget(),
    ];
    assert!(widgets.iter().all(|widget| reached.contains(widget)));
}

#[test]
fn the_board_is_out_of_reach_behind_the_tuner() {
    let mut harness = harness(&["gain", "eq"]);
    let knob = {
        let id = harness.shell.session.chain()[0].id;
        harness.shell.stage.knob_rect(id, 0).unwrap().center()
    };
    key(&mut harness, Key::T);
    let before = harness.shell.session.preset("");
    press(&mut harness, knob);
    drag(&mut harness, knob, knob - vec2(0.0, 60.0));
    release(&mut harness, knob);
    for pressed in [Key::Delete, Key::Space, Key::S, Key::G] {
        key(&mut harness, pressed);
    }
    harness.event(Event::Text("7".to_owned()));
    command(&mut harness, Key::Z);
    assert_eq!(harness.shell.session.preset(""), before);
    assert!(!shows(&harness, "Gain, 1 of 2"));
    key(&mut harness, Key::T);
    find(&harness, "Gain, 1 of 2");
}

fn wheel(harness: &mut Harness, delta: egui::Vec2) {
    harness.event(Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta,
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    harness.settle().unwrap();
}

#[test]
fn nothing_reaches_a_board_the_pointer_rests_on() {
    // Knobs, a split's footswitch, and more than fits in the window.
    let mut harness = harness(&["gain", "split", "eq", "delay", "chorus", "reverb", "fuzz"]);
    let chain = harness.shell.session.chain();
    let (gain, split) = (chain[0].id, chain[1].id);
    harness
        .shell
        .stage
        .view
        .zoom_to(100.0, pos2(0.0, 0.0), true);
    harness.shell.stage.reveal(gain, true);
    harness.settle().unwrap();
    let knob = harness.shell.stage.knob_rect(gain, 0).unwrap().center();
    let empty = pos2(360.0, BAR_HEIGHT + 4.0);
    for rest in [empty, knob] {
        harness.move_to(rest);
        harness.settle().unwrap();
        harness.shell.selected = Some(split);
        key(&mut harness, Key::T);
        let before = harness.shell.session.preset("");
        let place = harness.shell.stage.view.to_window(Vec2::ZERO);
        for delta in [
            vec2(0.0, -3.0),
            vec2(-3.0, 0.0),
            vec2(0.0, 3.0),
            vec2(3.0, 0.0),
        ] {
            wheel(&mut harness, delta);
            assert_eq!(harness.shell.stage.view.to_window(Vec2::ZERO), place);
            assert_eq!(harness.shell.session.preset(""), before);
        }
        for pressed in [
            Key::Space,
            Key::Delete,
            Key::Backspace,
            Key::Enter,
            Key::Home,
            Key::End,
            Key::D,
            Key::F,
            Key::G,
            Key::L,
            Key::N,
            Key::S,
            Key::W,
            Key::Y,
        ] {
            key(&mut harness, pressed);
            command(&mut harness, Key::ArrowRight);
            command(&mut harness, Key::ArrowUp);
        }
        assert_eq!(harness.shell.session.preset(""), before);
        assert_eq!(harness.shell.selected, Some(split));
        assert_eq!(harness.shell.stage.view.to_window(Vec2::ZERO), place);
        key(&mut harness, Key::T);

        let state = |harness: &Harness| {
            let place = harness.shell.stage.view.to_window(Vec2::ZERO);
            (place, harness.shell.session.preset(""))
        };
        let shown = state(&harness);
        wheel(&mut harness, vec2(0.0, -3.0));
        assert_ne!(state(&harness), shown, "it works without the tuner");
    }
}

#[test]
fn it_rests_when_nothing_can_be_heard() {
    let mut harness = tuner();
    for _ in 0..200 {
        harness.frame();
    }
    assert_eq!(harness.repaint, Duration::MAX, "without audio");
    play(&mut harness, 0.0, 1.0);
    assert!(harness.repaint >= Duration::from_millis(20), "in silence");
    play(&mut harness, 110.3, 0.3);
    assert_eq!(harness.repaint, Duration::ZERO, "with a note");
}

/// Through the engine, as with live audio.
#[test]
fn the_engine_is_heard_by_the_tuner_and_not_by_the_player() {
    let mut harness = tuner();
    let (controller, mut processor) = effects::engine(48_000.0, 64);
    harness.shell.silent = None;
    harness.shell.session.connect(controller);
    harness.settle().unwrap();
    let mut tone = Tone::new(110.0);
    let mut run = |harness: &mut Harness| {
        let mut peak = 0.0_f32;
        let mut heard = Vec::new();
        for _ in 0..100 {
            let mut left = tone.play(0.008);
            let mut right = left.clone();
            processor.process(&mut left, &mut right);
            harness.shell.session.read_input(&mut heard);
            peak = left.iter().fold(0.0, |peak, sample| sample.abs().max(peak));
        }
        (peak, heard)
    };
    run(&mut harness);
    let (peak, heard) = run(&mut harness);
    assert_eq!(peak, 0.0);
    let mut detector = tonebench_dsp::PitchDetector::new(48_000.0);
    detector.push(&heard);
    assert!((detector.pitch().unwrap().frequency - 110.0).abs() < 0.01);

    key(&mut harness, Key::Escape);
    run(&mut harness);
    assert!(run(&mut harness).0 > 1e-3);
}

#[test]
fn the_tempo_can_be_typed_while_tuning() {
    let mut harness = tuner();
    click(&mut harness, "Tempo");
    harness.event(Event::Text("6".to_owned()));
    key(&mut harness, Key::Num6);
    assert_eq!(harness.shell.tuner.as_ref().unwrap().pinned, None);
}

#[test]
fn presets_and_tapping_work_while_tuning() {
    let mut harness = tuner();
    for _ in 0..3 {
        harness.press(Modifiers::NONE, Key::B);
        for _ in 0..72 {
            harness.frame();
        }
    }
    assert!(harness.shell.tempo.is_tapping());
    key(&mut harness, Key::P);
    // Without a library, it asks what to do with the changed preset first.
    let popup = &harness.shell.popup;
    assert!(matches!(popup, Some(Popup::Unsaved(Leave::Open))));
    assert!(harness.shell.tuner.is_some());
    assert!(harness.shell.session.is_muted());
}

#[test]
fn asking_for_gear_leads_back_to_the_board() {
    let mut harness = tuner();
    click(&mut harness, "Add gear");
    assert!(harness.shell.tuner.is_none());
    find(&harness, "Search gear");
}

#[test]
fn everything_in_the_top_bar_has_room() {
    for width in (760..1400).step_by(20) {
        for live in [false, true] {
            let mut harness = Harness::new([width, 700], 1.0);
            harness.settle().unwrap();
            if live {
                harness.shell.audio.state = State::Live;
            }
            harness.frame();
            let mut places: Vec<_> = (harness.nodes.iter())
                .filter_map(|(_, node)| Some((node.label()?, node.bounds()?)))
                .filter(|(_, place)| place.y1 <= f64::from(BAR_HEIGHT))
                .collect();
            places.sort_by(|a, b| a.1.x0.total_cmp(&b.1.x0));
            for pair in places.windows(2) {
                let [(left, a), (right, b)] = pair else {
                    unreachable!()
                };
                assert!(a.x1 <= b.x0, "{left} covers {right} at {width}, {live}");
            }
            let place = |label| places.iter().find(|place| place.0 == label).unwrap().1;
            assert!(
                place("Untitled").width() > 90.0,
                "{:?} at {width}, {live}",
                place("Untitled")
            );
            assert!(place("Keyboard shortcuts").x1 <= f64::from(width));
            click(&mut harness, "Tuner");
            assert!(harness.shell.tuner.is_some());
        }
    }
}
