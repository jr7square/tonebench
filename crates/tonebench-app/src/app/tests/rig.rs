//! Parallel lanes and the tempo, driven like a player would.

use tonebench_engine::{Error, Lane, SPLIT, Side};

use super::*;

/// Lets time pass, as when the player waits.
fn wait(harness: &mut Harness, seconds: f64) {
    for _ in 0..(seconds * 144.0).round() as usize {
        harness.frame();
    }
}

fn delay_time(harness: &Harness) -> f32 {
    value(harness, 0, 0)
}

#[test]
fn a_dotted_eighth_takes_two_clicks() {
    let mut harness = harness(&["delay"]);
    let knob = harness.shell.stage.knob_rect(id(&harness, 0), 0).unwrap();
    press(&mut harness, knob.center());
    release(&mut harness, knob.center());
    click(&mut harness, "Follow the tempo");
    assert_eq!(delay_time(&harness), 375.0);
    find(&harness, "1/8 dotted, 375 ms");

    // Another note is one more click, and turning goes from note to note.
    click(&mut harness, "1/4");
    click(&mut harness, "Straight");
    assert_eq!(delay_time(&harness), 500.0);
    key(&mut harness, Key::ArrowDown);
    assert_eq!(delay_time(&harness), 375.0);
    press(&mut harness, knob.center());
    drag(&mut harness, knob.center(), knob.center() - vec2(0.0, 60.0));
    release(&mut harness, knob.center() - vec2(0.0, 60.0));
    let (note, _) = harness.shell.session.note(id(&harness, 0), 0).unwrap();
    assert!(delay_time(&harness) > 500.0, "{note}");
    // The knob points at the note, not at where the hand stopped.
    let before = harness.shell.session.snapshot().clone();
    harness.settle().unwrap();
    assert!(*harness.shell.session.snapshot() == before);

    for _ in 0..5 {
        command(&mut harness, Key::Z);
    }
    assert_eq!(delay_time(&harness), 420.0);
}

#[test]
fn a_note_that_does_not_fit_says_what_is_played() {
    let mut harness = harness(&["delay"]);
    harness.shell.session.set_tempo(60.0);
    key(&mut harness, Key::ArrowRight);
    key(&mut harness, Key::Tab);
    for text in ["1", "/1"] {
        harness.event(Event::Text(text.to_owned()));
        harness.frame();
    }
    key(&mut harness, Key::Enter);
    assert_eq!(delay_time(&harness), 2000.0);
    find(&harness, "1/1, 2.00 s, played as 1/2");
    find(&harness, "Out of range, plays 1/2: 2.00 s");
}

#[test]
fn tapping_retunes_at_most_twice_and_is_one_undo_step() {
    let mut harness = harness(&["delay"]);
    key(&mut harness, Key::ArrowRight);
    key(&mut harness, Key::Tab);
    key(&mut harness, Key::N);
    let mut heard = vec![delay_time(&harness)];
    // About 80 beats per minute, by hand.
    for gap in [0.0, 0.72, 0.77, 0.74, 0.78, 0.73, 0.76, 0.75] {
        // The press itself takes a frame.
        wait(&mut harness, gap - 1.0 / 144.0);
        harness.press(Modifiers::NONE, Key::B);
        heard.push(delay_time(&harness));
    }
    for _ in 0..200 {
        harness.frame();
        heard.push(delay_time(&harness));
    }
    heard.dedup();
    assert!(heard.len() <= 3, "{heard:?}");
    assert_eq!(harness.shell.session.tempo(), 80.0);
    assert_eq!(delay_time(&harness), 562.5);
    command(&mut harness, Key::Z);
    assert_eq!(harness.shell.session.tempo(), 120.0);
    assert_eq!(delay_time(&harness), 375.0);
}

#[test]
fn moving_on_while_tapping_keeps_both_changes() {
    let mut harness = harness(&["gain"]);
    for _ in 0..3 {
        harness.press(Modifiers::NONE, Key::B);
        wait(&mut harness, 0.6);
    }
    let tempo = harness.shell.session.tempo();
    assert!((98.0..=100.0).contains(&tempo), "{tempo}");
    // Undoing at once is not overruled by the taps.
    harness.press(Modifiers::NONE, Key::B);
    command(&mut harness, Key::Z);
    wait(&mut harness, 1.0);
    assert_eq!(harness.shell.session.tempo(), 120.0);
}

#[test]
fn the_tempo_can_be_dragged_and_typed() {
    let mut harness = harness(&["gain"]);
    let field = find(&harness, "Tempo");
    press(&mut harness, field);
    drag(&mut harness, field, field + vec2(50.0, 0.0));
    release(&mut harness, field + vec2(50.0, 0.0));
    let tempo = harness.shell.session.tempo();
    assert!(tempo > 125.0 && tempo.fract() == 0.0, "{tempo}");
    command(&mut harness, Key::Z);
    assert_eq!(harness.shell.session.tempo(), 120.0);

    click(&mut harness, "Tempo");
    command(&mut harness, Key::A);
    harness.event(Event::Text("67.5 bpm".to_owned()));
    key(&mut harness, Key::Enter);
    assert_eq!(harness.shell.session.tempo(), 67.5);
    // Not every key press along the way.
    command(&mut harness, Key::Z);
    assert_eq!(harness.shell.session.tempo(), 120.0);
}

#[test]
fn the_beat_light_sleeps_between_beats() {
    let mut harness = harness(&["delay"]);
    harness.shell.session.set_tempo(40.0);
    let delay = id(&harness, 0);
    harness.shell.toggle_follow(delay, 0);
    wait(&mut harness, 3.0);
    let mut drawn = 0;
    let mut now = 0.0;
    while now < 6.0 {
        harness.frame();
        drawn += 1;
        assert!(harness.repaint < Duration::from_secs(2), "it must go on");
        // The harness always goes on by one short frame.
        let frames = (harness.repaint.as_secs_f64() * 144.0).ceil().max(1.0);
        wait(&mut harness, (frames - 1.0) / 144.0);
        now += frames / 144.0;
    }
    assert!(drawn < 4 * 20, "{drawn} frames for four beats");
}

/// The chain with its lanes, such as `gain [eq|delay] reverb`.
fn rig(harness: &Harness) -> String {
    fn write(harness: &Harness, lane: Lane) -> String {
        let blocks = harness.shell.session.chain().iter();
        let names = blocks.filter(|block| block.lane == lane).map(|block| {
            if block.effect.id != SPLIT.id {
                return block.effect.id.to_owned();
            }
            let [a, b] =
                [Side::A, Side::B].map(|side| write(harness, Lane::Branch(block.id, side)));
            format!("[{a}|{b}]")
        });
        names.collect::<Vec<_>>().join(" ")
    }
    write(harness, Lane::Main)
}

/// Whether the engine that is built in can play splits.
fn engine_has_splits() -> bool {
    let (mut controller, _processor) = super::super::effects::engine(48_000.0, 64);
    match controller.insert(SPLIT.id, 0) {
        Ok(_) => true,
        Err(Error::UnknownEffect(_)) => {
            eprintln!("skipped: this engine has no splits");
            false
        }
        Err(error) => panic!("{error}"),
    }
}

#[test]
fn two_amps_in_stereo_take_one_step() {
    if !engine_has_splits() {
        return;
    }
    let mut harness = harness(&["gain", "nam", "reverb"]);
    let _ = harness.shell.take_dialog();
    let amp = id(&harness, 1);
    harness.shell.selected = Some(amp);
    key(&mut harness, Key::P);
    click(&mut harness, "NAM Capture");
    let _ = harness.shell.take_dialog();
    assert_eq!(rig(&harness), "gain [nam|nam] reverb");
    let split = id(&harness, 1);
    assert!(harness.shell.session.is_spread(split));
    wait_until(&mut harness, "engine", |h| h.shell.session.is_synced());

    // A third goes in the middle unless told otherwise.
    harness.shell.selected = Some(split);
    key(&mut harness, Key::P);
    click(&mut harness, "NAM Capture");
    let _ = harness.shell.take_dialog();
    assert_eq!(rig(&harness), "gain [[nam|nam]|nam] reverb");
    assert!(!harness.shell.session.is_spread(id(&harness, 1)));
    assert!(harness.shell.session.is_spread(split));
    command(&mut harness, Key::Z);
    command(&mut harness, Key::Z);
    assert_eq!(rig(&harness), "gain nam reverb");
    wait_until(&mut harness, "engine", |h| h.shell.session.is_synced());
}

#[test]
fn lanes_can_be_filled_and_walked_from_the_keyboard() {
    if !engine_has_splits() {
        return;
    }
    let mut harness = harness(&["gain", "eq", "wah"]);
    key(&mut harness, Key::G);
    harness.shell.selected = Some(id(&harness, 0));
    key(&mut harness, Key::Y);
    assert_eq!(rig(&harness), "gain [|] eq wah");
    key(&mut harness, Key::ArrowRight);
    command(&mut harness, Key::ArrowUp);
    assert_eq!(rig(&harness), "gain [eq|] wah");
    command(&mut harness, Key::ArrowDown);
    assert_eq!(rig(&harness), "gain [|eq] wah");
    key(&mut harness, Key::ArrowRight);
    command(&mut harness, Key::ArrowUp);
    assert_eq!(rig(&harness), "gain [wah|eq]");

    let selected = |harness: &Harness| {
        let selected = harness.shell.selected.unwrap();
        harness.shell.session.block(selected).unwrap().effect.id
    };
    harness.press(Modifiers::ALT, Key::ArrowDown);
    assert_eq!(selected(&harness), "eq");
    harness.press(Modifiers::ALT, Key::ArrowUp);
    assert_eq!(selected(&harness), "wah");
    key(&mut harness, Key::ArrowLeft);
    assert_eq!(selected(&harness), "split");
    key(&mut harness, Key::S);
    assert_eq!(rig(&harness), "gain [eq|wah]");
    key(&mut harness, Key::W);
    assert!(harness.shell.session.is_spread(id(&harness, 1)));
    key(&mut harness, Key::Delete);
    assert_eq!(rig(&harness), "gain eq wah");
    wait_until(&mut harness, "engine", |h| h.shell.session.is_synced());
    command(&mut harness, Key::Z);
    assert_eq!(rig(&harness), "gain [eq|wah]");
}

#[test]
fn a_new_split_is_filled_by_clicking() {
    if !engine_has_splits() {
        return;
    }
    let mut harness = harness(&["gain"]);
    click(&mut harness, "Split");
    let split = harness.shell.selected;
    click(&mut harness, "Reverb");
    harness.shell.selected = split;
    click(&mut harness, "Chorus");
    harness.shell.selected = split;
    click(&mut harness, "Fuzz");
    assert_eq!(rig(&harness), "gain [reverb|chorus] fuzz");
}
