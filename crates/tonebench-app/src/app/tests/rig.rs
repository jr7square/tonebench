//! Parallel lanes and the tempo, driven like a player would.

use tonebench_engine::{BlockId, Lane, SPLIT, Side};

use super::*;
use crate::scene::PartKind;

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

#[test]
fn two_amps_in_stereo_take_one_step() {
    let mut harness = harness(&["gain", "nam", "reverb"]);
    let _ = harness.shell.take_dialog();
    let amp = id(&harness, 1);
    harness.shell.selected = Some(amp);
    key(&mut harness, Key::L);
    click(&mut harness, "NAM Capture");
    let _ = harness.shell.take_dialog();
    assert_eq!(rig(&harness), "gain [nam|nam] reverb");
    let split = id(&harness, 1);
    assert!(harness.shell.session.is_spread(split));
    wait_until(&mut harness, "engine", |h| h.shell.session.is_synced());

    // A third goes in the middle unless told otherwise.
    harness.shell.selected = Some(split);
    key(&mut harness, Key::L);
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

#[test]
fn a_split_is_switched_like_an_a_b_box() {
    let mut harness = harness(&["gain"]);
    key(&mut harness, Key::Y);
    let split = id(&harness, 1);
    harness.shell.selected = Some(split);
    find(&harness, "Play lane A alone");
    key(&mut harness, Key::Space);
    assert!(harness.shell.session.block(split).unwrap().bypassed);
    wait_until(&mut harness, "engine", |h| h.shell.session.is_synced());
    click(&mut harness, "Play both lanes");
    assert!(!harness.shell.session.block(split).unwrap().bypassed);
}

#[test]
fn what_would_be_too_deep_is_refused_with_a_reason() {
    let mut harness = harness(&["gain"]);
    let gain = super::super::effects::find("gain").unwrap();
    let first = id(&harness, 0);
    // Three deep, with something in both lanes of the innermost.
    for _ in 0..3 {
        harness
            .shell
            .session
            .insert_beside(first, gain, false)
            .unwrap();
    }
    harness.shell.session.commit();
    harness.shell.selected = Some(first);
    harness.settle().unwrap();
    let before = harness.shell.session.snapshot().clone();
    let reason = "Splits can be nested at most 3 deep";
    for refused in [Key::L, Key::Y] {
        harness.shell.notice = None;
        key(&mut harness, refused);
        let notice = harness.shell.notice.as_ref().map(|notice| &*notice.text);
        assert_eq!(notice, Some(reason), "{refused:?}");
    }
    let mut nodes = harness.nodes.iter();
    let drawer = nodes.any(|(_, node)| node.label() == Some("Pan one left, one right"));
    assert!(!drawer, "nothing is offered that would be refused");
    harness.shell.notice = None;
    click(&mut harness, "Split here");
    assert!(harness.shell.notice.is_none(), "the button is disabled");
    assert_eq!(*harness.shell.session.snapshot(), before);
}

/// The middle of the space between the boxes of a split, on the level of one
/// of its lanes.
fn in_lane(harness: &Harness, split: BlockId, side: Side) -> Pos2 {
    let stage = &harness.shell.stage;
    let [first, merge] = [stage.block_rect(split), stage.merge_rect(split)].map(Option::unwrap);
    let down = match side {
        Side::A => -0.29,
        Side::B => 0.29,
    };
    pos2(
        (first.right() + merge.left()) / 2.0,
        first.center().y + down * first.height(),
    )
}

/// Drags a pedal or split by a spot without controls. The rest makes way once
/// it is lifted, so `aim` looks for the target only then.
fn carry(harness: &mut Harness, block: BlockId, aim: impl Fn(&Harness) -> Pos2) {
    let ctx = harness.ctx.clone();
    harness.shell.select(&ctx, block);
    harness.settle().unwrap();
    let rect = harness.shell.stage.block_rect(block).unwrap();
    let from = pos2(rect.center().x, rect.bottom() - 6.0);
    // The middle of the gear is what decides.
    let grip = from - rect.center();
    let mut at = from;
    press(harness, at);
    for _ in 0..4 {
        let to = aim(harness) + grip;
        drag(harness, at, to);
        at = to;
        wait(harness, 0.4);
    }
    release(harness, at);
}

/// In front of everything on the level of this block.
fn start_of_row(harness: &Harness, block: BlockId) -> Pos2 {
    let rect = harness.shell.stage.block_rect(block).unwrap();
    pos2(70.0, rect.center().y)
}

fn synced(harness: &mut Harness) {
    wait_until(harness, "engine", |h| h.shell.session.is_synced());
}

#[test]
fn pedals_are_dragged_into_across_and_out_of_lanes() {
    let mut harness = harness(&["gain", "overdrive"]);
    harness.shell.drawer = None;
    let [gain, wah] = [0, 1].map(|index| id(&harness, index));
    harness.shell.selected = Some(gain);
    key(&mut harness, Key::Y);
    let split = id(&harness, 1);

    let mut states = vec![rig(&harness)];
    carry(&mut harness, wah, |h| in_lane(h, split, Side::A));
    states.push(rig(&harness));
    synced(&mut harness);
    carry(&mut harness, wah, |h| in_lane(h, split, Side::B));
    states.push(rig(&harness));
    synced(&mut harness);
    // The whole split, by the box where it begins.
    carry(&mut harness, split, |h| start_of_row(h, gain));
    states.push(rig(&harness));
    synced(&mut harness);
    // Held still, as the split makes way by going to the next row.
    let front = start_of_row(&harness, split);
    carry(&mut harness, wah, |_| front);
    states.push(rig(&harness));
    synced(&mut harness);
    let expected = [
        "gain [|] overdrive",
        "gain [overdrive|]",
        "gain [|overdrive]",
        "[|overdrive] gain",
        "overdrive [|] gain",
    ];
    assert_eq!(states, expected);
    for state in states.iter().rev().skip(1) {
        command(&mut harness, Key::Z);
        assert_eq!(rig(&harness), *state);
        synced(&mut harness);
    }
}

#[test]
fn everything_on_the_merge_box_works() {
    let mut harness = harness(&["split", "gain"]);
    let split = id(&harness, 0);
    let before = harness.shell.session.snapshot().clone();
    let values = |h: &Harness| h.shell.session.block(split).unwrap().values.clone();
    let knob = |h: &Harness, param| h.shell.stage.knob_rect(split, param).unwrap().center();

    let level = knob(&harness, 0);
    press(&mut harness, level);
    drag(&mut harness, level, level - vec2(0.0, 40.0));
    release(&mut harness, level - vec2(0.0, 40.0));
    harness.settle().unwrap();
    assert!(values(&harness)[0] > -5.0, "{:?}", values(&harness));
    synced(&mut harness);
    command(&mut harness, Key::Z);
    assert_eq!(*harness.shell.session.snapshot(), before);

    let invert = knob(&harness, 4);
    press(&mut harness, invert);
    release(&mut harness, invert);
    harness.settle().unwrap();
    assert_eq!(values(&harness)[4], 1.0);
    find(&harness, "On");
    assert_eq!(harness.shell.stage.hovered_knob(), Some((split, 4)));
    synced(&mut harness);
    // The keyboard has it now.
    key(&mut harness, Key::Enter);
    assert_eq!(values(&harness)[4], 0.0);
    command(&mut harness, Key::Z);
    command(&mut harness, Key::Z);
    assert_eq!(*harness.shell.session.snapshot(), before);

    let face = crate::gear::merge_face();
    let mut parts = face.parts.iter();
    let switch = parts
        .find(|part| matches!(part.kind, PartKind::Footswitch { .. }))
        .unwrap();
    let merge = harness.shell.stage.merge_rect(split).unwrap();
    let scale = harness.shell.stage.view.scale();
    let switch = merge.center() + vec2(switch.center.x, switch.center.y) * scale;
    harness.move_to(switch);
    harness.settle().unwrap();
    find(&harness, "Play lane A alone");
    press(&mut harness, switch);
    release(&mut harness, switch);
    harness.settle().unwrap();
    assert!(harness.shell.session.block(split).unwrap().bypassed);
    synced(&mut harness);
    command(&mut harness, Key::Z);
    assert_eq!(*harness.shell.session.snapshot(), before);
}

#[test]
fn a_drop_that_would_be_too_deep_glides_back() {
    let mut harness = harness(&["gain"]);
    harness.shell.drawer = None;
    let mut lane = Lane::Main;
    let mut innermost = None;
    for _ in 0..3 {
        let new = harness.shell.session.new_id();
        let place = tonebench_engine::Place { lane, index: 9 };
        let session = &mut harness.shell.session;
        session.insert(new, &SPLIT, place).unwrap();
        lane = Lane::Branch(new, Side::A);
        innermost = Some(new);
    }
    let other = harness.shell.session.new_id();
    let session = &mut harness.shell.session;
    session.insert(other, &SPLIT, 0).unwrap();
    session.commit();
    harness.settle().unwrap();
    let before = harness.shell.session.snapshot().clone();
    // On the board, as dragging near an edge scrolls.
    let resting = |h: &Harness| {
        let stage = &h.shell.stage;
        let boxes = [stage.block_rect(other), stage.merge_rect(other)];
        boxes.map(|rect| stage.view.to_board(rect.unwrap().center()).round())
    };
    let start = resting(&harness);
    let innermost = innermost.unwrap();
    carry(&mut harness, other, |h| in_lane(h, innermost, Side::A));
    assert_eq!(*harness.shell.session.snapshot(), before);
    let notice = harness.shell.notice.as_ref().map(|notice| &*notice.text);
    assert_eq!(notice, Some("Splits can be nested at most 3 deep"));
    assert_eq!(resting(&harness), start);
    synced(&mut harness);
}

#[test]
fn a_split_is_dragged_in_from_the_drawer() {
    let mut harness = harness(&["gain", "overdrive"]);
    let row = find(&harness, "Split");
    let target = harness.shell.stage.block_rect(id(&harness, 1)).unwrap();
    // It is too wide to fit behind the first pedal, so its place is a row below.
    let to = target.center_bottom() + vec2(0.0, target.height() * 0.8);
    press(&mut harness, row);
    drag(&mut harness, row, to);
    release(&mut harness, to);
    harness.settle().unwrap();
    assert_eq!(rig(&harness), "gain [|] overdrive");
    let split = id(&harness, 1);
    assert!(harness.shell.stage.merge_rect(split).is_some());
}

#[test]
fn a_wheel_over_a_toggle_operates_it() {
    let mut harness = harness(&["split"]);
    let split = id(&harness, 0);
    let invert = harness.shell.stage.knob_rect(split, 4).unwrap().center();
    harness.move_to(invert);
    harness.frame();
    for (up, expected) in [(1.0, 1.0), (-1.0, 0.0)] {
        harness.event(Event::MouseWheel {
            unit: eframe::egui::MouseWheelUnit::Line,
            delta: vec2(0.0, up),
            phase: eframe::egui::TouchPhase::Move,
            source: eframe::egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        });
        harness.settle().unwrap();
        assert_eq!(harness.shell.session.chain()[0].values[4], expected);
    }
    let still = harness.shell.stage.knob_rect(split, 4).unwrap().center();
    assert_eq!(still, invert, "the board did not scroll");
}
