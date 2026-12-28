use tonebench_engine::{Processor, engine};

use super::*;
use crate::app::lanes::tests::{Dummy, assert_well_formed};

fn session() -> (Session, Processor) {
    let (controller, processor) = effects::engine(48_000.0, 64);
    (Session::new(controller), processor)
}

fn add(session: &mut Session, effect: &str) -> BlockId {
    let id = session.new_id();
    let effect = effects::find(effect).unwrap();
    session.insert(id, effect, usize::MAX).unwrap();
    id
}

fn ids(chain: &[Block]) -> Vec<BlockId> {
    chain.iter().map(|block| block.id).collect()
}

/// What the engine plays, in the same form as in a preset.
fn engine_blocks(session: &Session) -> Vec<PresetBlock> {
    session.controller.preset_blocks()
}

#[test]
fn busy_engine_catches_up_without_losing_anything() {
    let (mut session, mut processor) = session();
    let first = add(&mut session, "gain");
    let second = add(&mut session, "eq");
    let mut was_busy = false;
    for i in 0..4000 {
        session.set_value(first, 0, -(i as f32) / 100.0);
        was_busy |= session.sync_engine().unwrap().busy;
    }
    assert!(was_busy, "the queue never filled up");
    session.move_to(second, 0).unwrap();
    session.set_bypassed(second, true);
    let third = add(&mut session, "gain");
    session.set_value(third, 0, 3.0);
    assert!(session.sync_engine().unwrap().busy);
    assert_eq!(ids(session.chain()), [second, first, third]);
    assert_ne!(engine_blocks(&session), engine_view(&session.preset("")));

    processor.settle();
    assert!(!session.sync_engine().unwrap().busy);
    assert_eq!(engine_blocks(&session), engine_view(&session.preset("")));
    assert_eq!(session.chain()[1].values[0], -39.99);
    assert_eq!(session.sync_engine().unwrap(), Progress::default());
}

fn random(seed: u32) -> impl FnMut(usize) -> usize {
    let mut state = seed;
    move |below| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 8) as usize % below
    }
}

/// Changes something, the way a player might.
fn edit(session: &mut Session, random: &mut impl FnMut(usize) -> usize, splits: bool) {
    let kinds = if splits {
        &["gain", "eq", "delay", "split"][..]
    } else {
        &["gain", "eq", "delay"]
    };
    let effect = effects::find(kinds[random(kinds.len())]).unwrap();
    let chain = session.chain();
    let pick = |number: usize| chain.get(number).map(|block| block.id);
    let picked = pick(random(MAX_BLOCKS));
    // Any lane, whether or not it makes sense.
    let lane = match pick(random(MAX_BLOCKS)) {
        Some(id) if splits => Lane::Branch(id, [Side::A, Side::B][random(2)]),
        _ => Lane::Main,
    };
    let index = random(6);
    match (random(14), picked) {
        (0..=2, _) => {
            let id = session.new_id();
            // Full chains and lanes of pedals are refused.
            let _ = session.insert(id, effect, Place { lane, index });
        }
        (3, Some(id)) => session.remove(id),
        (4 | 5, Some(id)) => {
            let _ = session.move_to(id, Place { lane, index });
        }
        (6, Some(id)) => session.replace(id, effect),
        (7, Some(id)) => session.set_travel(id, 0, random(100) as f32 / 99.0),
        (8, Some(id)) => session.set_bypassed(id, random(2) == 0),
        (9, _) => session.undo(),
        (10, _) => session.redo(),
        (11, Some(id)) => {
            let _ = session.duplicate(id);
        }
        (12, Some(id)) => {
            session.swap_lanes(id);
            session.set_note(id, 0, Some(Note::DOTTED_EIGHTH));
            session.set_tempo(60.0 + random(100) as f32);
        }
        (13, Some(id)) if splits => {
            let _ = session.insert_beside(id, effect, random(2) == 0);
        }
        _ => {}
    }
}

#[test]
fn engine_follows_arbitrary_edits() {
    // Without splits first, which makes a failure easier to understand.
    for splits in [false, true] {
        let (mut session, mut processor) = session();
        let mut random = random(7);
        for round in 0..3000 {
            edit(&mut session, &mut random, splits);
            session.commit();
            if random(3) == 0 {
                session.sync_engine().unwrap();
            }
            if round % 5 == 0 {
                processor.settle();
                assert!(!session.sync_engine().unwrap().busy);
                assert_eq!(engine_blocks(&session), engine_view(&session.preset("")));
            }
        }
    }
}

#[test]
fn nested_lanes_stay_intact_through_arbitrary_edits() {
    let (mut session, _processor) = session();
    let mut random = random(3);
    let (mut deepest, mut fullest) = (0, 0);
    for _ in 0..20_000 {
        edit(&mut session, &mut random, true);
        session.commit();
        let chain = session.chain();
        assert_well_formed(chain);
        assert!(chain.len() <= MAX_BLOCKS);
        for block in chain {
            assert_eq!(block.values.len(), block.effect.params.len());
            assert_eq!(block.notes.len(), block.effect.params.len());
        }
        let depths = chain.iter().map(|block| lanes::depth(chain, block.lane));
        deepest = deepest.max(depths.max().unwrap_or(0));
        assert!(deepest <= MAX_DEPTH);
        fullest = fullest.max(chain.len());
    }
    assert!(
        deepest == MAX_DEPTH && fullest == MAX_BLOCKS,
        "{deepest} {fullest}"
    );
}

/// Does what the engine promises, on a list.
fn put(engine: &mut Vec<Dummy>, mut moved: Vec<Dummy>, to: Place) {
    let index = lanes::position(engine, to).expect("a lane that does not exist");
    moved[0].lane = to.lane;
    engine.splice(index..index, moved);
    let depth = lanes::depth(engine, to.lane) + lanes::height(engine, index);
    assert!(depth <= MAX_DEPTH, "too deep on the way");
}

#[test]
fn any_chain_can_be_turned_into_any_other_step_by_step() {
    let (mut session, _processor) = session();
    let mut random = random(11);
    let mut engine: Vec<Dummy> = Vec::new();
    for _ in 0..3000 {
        for _ in 0..random(6) {
            edit(&mut session, &mut random, true);
        }
        let chain = session.chain();
        for at in (0..engine.len()).rev() {
            let Dummy { id, lane, .. } = engine[at];
            if chain.iter().any(|block| block.id == id) {
                continue;
            }
            engine.remove(at);
            for block in &mut engine {
                if matches!(block.lane, Lane::Branch(split, _) if split == id) {
                    block.lane = lane;
                }
            }
        }
        for index in 0..chain.len() {
            let mut steps = 0;
            while let Some(fix) = {
                let known: Vec<_> = engine.iter().map(|block| block.id).collect();
                let link = |id| Some(id).filter(|id| known.contains(id));
                lanes::fix(chain, &engine, index, link)
            } {
                match fix {
                    Fix::Insert(place) => {
                        let block = Dummy {
                            id: chain[index].id,
                            lane: Lane::Main,
                            split: chain[index].is_split(),
                        };
                        put(&mut engine, vec![block], place);
                    }
                    Fix::Move(id, place) => {
                        let at = lanes::find(&engine, id).unwrap();
                        let span = lanes::span(&engine, at);
                        let moved = engine.drain(span).collect();
                        put(&mut engine, moved, place);
                    }
                }
                steps += 1;
                assert!(steps <= MAX_BLOCKS, "going in circles");
            }
            assert_well_formed(&engine);
        }
        let wanted: Vec<_> = (chain.iter())
            .map(|block| Dummy {
                id: block.id,
                lane: block.lane,
                split: block.is_split(),
            })
            .collect();
        assert_eq!(engine, wanted);
    }
}

#[test]
fn dragging_one_block_is_one_engine_change() {
    for (from, to) in [(0, 3), (3, 0), (1, 2)] {
        let (mut session, mut processor) = session();
        for _ in 0..4 {
            add(&mut session, "gain");
        }
        session.sync_engine().unwrap();
        let id = session.chain()[from].id;
        session.move_to(id, to).unwrap();
        // Leave room in the queue for exactly one command.
        let engine_id = session.links[&id];
        processor.settle();
        let mut capacity = 0;
        while session.controller.set_bypassed(engine_id, false).is_ok() {
            capacity += 1;
        }
        processor.settle();
        for _ in 1..capacity {
            session.controller.set_bypassed(engine_id, false).unwrap();
        }
        assert!(!session.sync_engine().unwrap().busy, "{from} to {to}");
        assert_eq!(engine_blocks(&session), engine_view(&session.preset("")));
    }
}

#[test]
fn a_gesture_is_one_undo_step_and_undo_restores_removed_blocks() {
    let (mut session, _processor) = session();
    let id = add(&mut session, "eq");
    session.commit();
    for i in 0..50 {
        session.set_travel(id, 1, i as f32 / 50.0);
    }
    session.commit();
    session.commit();
    let turned = session.chain().to_vec();
    session.remove(id);
    session.commit();

    session.undo();
    assert_eq!(session.chain(), turned);
    session.undo();
    assert_eq!(session.chain()[0].values[1], 120.0);
    session.undo();
    assert!(session.chain().is_empty() && !session.can_undo());
    session.redo();
    session.redo();
    assert_eq!(session.chain(), turned);
    session.set_bypassed(id, true);
    session.commit();
    assert!(!session.can_redo());
}

#[test]
fn undo_during_a_gesture_reverts_that_gesture() {
    let (mut session, _processor) = session();
    let id = add(&mut session, "gain");
    session.commit();
    session.set_travel(id, 0, 0.1);
    assert!(session.can_undo());
    session.undo();
    assert_eq!(session.chain()[0].values, [0.0]);
}

#[test]
fn returning_a_knob_to_where_it_was_changes_nothing() {
    let (mut session, _processor) = session();
    let id = add(&mut session, "eq");
    session.set_value(id, 1, 333.3);
    session.commit();
    session.mark_saved(session.snapshot().clone());
    let spec = session.chain()[0].effect.params[1];
    session.set_travel(id, 1, 0.9);
    assert!(session.is_modified());
    session.set_travel(id, 1, spec.to_travel(333.3));
    assert!(!session.is_modified());
    let steps = session.undo.len();
    session.commit();
    assert_eq!(session.undo.len(), steps);
    session.set_travel(id, 1, spec.to_travel(spec.default));
    assert_eq!(session.chain()[0].values[1], spec.default);
}

#[test]
fn another_engine_takes_over_the_chain_and_history() {
    let (mut session, _processor) = session();
    let id = add(&mut session, "eq");
    session.commit();
    session.set_value(id, 1, 200.0);
    session.commit();
    session.sync_engine().unwrap();

    let (controller, _processor) = engine(96_000.0, 64);
    session.connect(controller);
    assert!(!session.sync_engine().unwrap().busy);
    assert_eq!(engine_blocks(&session), engine_view(&session.preset("")));
    session.undo();
    assert!(!session.sync_engine().unwrap().busy);
    assert_eq!(engine_blocks(&session), engine_view(&session.preset("")));
    assert_eq!(session.block(id).unwrap().values[1], 120.0);
}

fn capture(name: &str) -> PathBuf {
    let fixtures = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../tonebench-captures/tests/fixtures"
    );
    Path::new(fixtures).join(name)
}

fn finish_loading(session: &mut Session, processor: &mut Processor) {
    session.sync_engine().unwrap();
    while session.collect() {
        processor.settle();
        std::thread::yield_now();
    }
    processor.settle();
    assert!(!session.sync_engine().unwrap().busy);
}

#[test]
fn files_follow_undo_swaps_and_reloads() {
    let (mut session, mut processor) = session();
    let id = add(&mut session, "nam");
    assert_eq!(session.file_status(id), None);
    session.commit();
    session.set_file(id, &capture("lstm.nam"));
    session.commit();
    assert_eq!(session.file_status(id), Some(FileStatus::Loading));
    finish_loading(&mut session, &mut processor);
    assert_eq!(session.file_status(id), Some(FileStatus::Ready));
    let complete = session.preset("x");
    assert!(complete.blocks[0].file.as_ref().unwrap().sha256.is_some());

    session.undo();
    finish_loading(&mut session, &mut processor);
    assert_eq!(engine_blocks(&session), engine_view(&session.preset("")));
    assert_eq!(session.preset("x").blocks[0].file, None);

    session.redo();
    session.replace(id, effects::find("cab").unwrap());
    session.commit();
    finish_loading(&mut session, &mut processor);
    session.undo();
    finish_loading(&mut session, &mut processor);
    assert_eq!(session.preset("x"), complete);
    assert_eq!(engine_blocks(&session), complete.blocks);

    session.set_file(id, Path::new("/nowhere/lost.nam"));
    finish_loading(&mut session, &mut processor);
    assert_eq!(session.file_status(id), Some(FileStatus::Missing));
}

#[test]
fn a_file_that_changed_is_noticed_even_after_removal_and_undo() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("amp.nam");
    std::fs::copy(capture("lstm.nam"), &path).unwrap();
    let (mut session, mut processor) = session();
    let id = add(&mut session, "nam");
    session.set_file(id, &path);
    session.commit();
    finish_loading(&mut session, &mut processor);

    session.remove(id);
    session.commit();
    finish_loading(&mut session, &mut processor);
    std::fs::copy(capture("wavenet.nam"), &path).unwrap();
    session.undo();
    finish_loading(&mut session, &mut processor);
    assert_eq!(session.file_status(id), Some(FileStatus::Changed));
    // Choosing it again accepts it.
    session.set_file(id, &path);
    finish_loading(&mut session, &mut processor);
    assert_eq!(session.file_status(id), Some(FileStatus::Ready));
}

#[test]
fn files_in_and_after_the_lanes_of_a_split_are_told_apart() {
    let (mut session, mut processor) = session();
    let amp = add(&mut session, "nam");
    session.set_file(amp, &capture("lstm.nam"));
    let other = session
        .insert_beside(amp, effects::find("nam").unwrap(), false)
        .unwrap();
    session.set_file(other, &capture("wavenet.nam"));
    let last = add(&mut session, "nam");
    session.set_file(last, &capture("convnet.nam"));
    finish_loading(&mut session, &mut processor);
    let blocks = [amp, other, last];
    let hashes = blocks.map(|id| session.file_hash(id).unwrap().to_owned());
    assert!(hashes[0] != hashes[1] && hashes[1] != hashes[2] && hashes[0] != hashes[2]);

    let saved = session.preset("x");
    session.load(&saved).unwrap();
    finish_loading(&mut session, &mut processor);
    for block in session.chain().iter().filter(|block| block.file.is_some()) {
        assert_eq!(session.file_status(block.id), Some(FileStatus::Ready));
    }
}

#[test]
fn a_bad_preset_leaves_the_chain_alone() {
    let (mut session, _processor) = session();
    add(&mut session, "gain");
    let before = session.chain().to_vec();
    for (effect, param) in [("nope", "gain"), ("gain", "nope")] {
        let block = PresetBlock {
            effect: effect.to_owned(),
            bypassed: false,
            file: None,
            params: [(param.to_owned(), 0.0)].into(),
            ..PresetBlock::default()
        };
        assert!(session.load(&Preset::new("bad", vec![block])).is_err());
        assert_eq!(session.chain(), before);
    }
}

#[test]
fn an_old_preset_opens_without_pedals_that_are_gone() {
    let (mut session, _processor) = session();
    let block = |effect: &str| PresetBlock {
        effect: effect.to_owned(),
        params: [("sustain".to_owned(), 5.0)].into(),
        ..PresetBlock::default()
    };
    let known = |effect: &str| PresetBlock {
        params: [].into(),
        ..block(effect)
    };
    let split = PresetBlock {
        a: vec![block("mammoth"), known("delay")],
        b: vec![block("polder")],
        ..known("split")
    };
    let blocks = vec![known("gain"), block("mammoth"), split];
    let gone = session.load(&Preset::new("old", blocks)).unwrap();
    assert_eq!(gone, ["Mammoth", "Polder"]);
    let left: Vec<_> = session.chain().iter().map(|b| b.effect.id).collect();
    assert_eq!(left, ["gain", "split", "delay"]);
    assert!(!session.is_modified());
}

/// `gain [split: eq | delay wah] reverb`
fn split_chain(session: &mut Session) -> [BlockId; 6] {
    let gain = add(session, "gain");
    let split = add(session, "split");
    let mut put = |effect, lane, index| {
        let id = session.new_id();
        let effect = effects::find(effect).unwrap();
        session.insert(id, effect, Place { lane, index }).unwrap();
        id
    };
    let eq = put("eq", Lane::Branch(split, Side::A), 0);
    let wah = put("wah", Lane::Branch(split, Side::B), 0);
    let delay = put("delay", Lane::Branch(split, Side::B), 0);
    let reverb = put("reverb", Lane::Main, 2);
    session.commit();
    [gain, split, eq, delay, wah, reverb]
}

fn names(session: &Session) -> String {
    fn write(blocks: &[PresetBlock]) -> String {
        let names = blocks.iter().map(|block| match block.effect.as_str() {
            "split" => format!("[{}|{}]", write(&block.a), write(&block.b)),
            name => name.to_owned(),
        });
        names.collect::<Vec<_>>().join(" ")
    }
    write(&session.preset("").blocks)
}

#[test]
fn gear_in_lanes_is_edited_like_any_other() {
    let (mut session, _processor) = session();
    let [gain, split, eq, delay, wah, _] = split_chain(&mut session);
    assert_eq!(names(&session), "gain [eq|delay wah] reverb");
    let original = session.snapshot().clone();
    type Step<'a> = (&'a str, &'a dyn Fn(&mut Session));
    let steps: [Step; 9] = [
        ("[gain eq|delay wah] reverb", &|s| {
            let to = lanes::step_across(s.chain(), gain, Side::A).unwrap();
            s.move_to(gain, to).unwrap();
        }),
        ("gain [eq|wah] delay reverb", &|s| {
            s.move_to(delay, 2).unwrap()
        }),
        ("gain eq delay wah reverb", &|s| s.remove(split)),
        ("gain reverb [eq|delay wah]", &|s| {
            s.move_to(split, 9).unwrap()
        }),
        // Into itself.
        ("gain [eq|delay wah] reverb", &|s| {
            let lane = Lane::Branch(split, Side::A);
            s.move_to(split, Place { lane, index: 0 }).unwrap();
        }),
        ("gain [delay wah|eq] reverb", &|s| s.swap_lanes(split)),
        ("gain [eq|delay wah] [eq|delay wah] reverb", &|s| {
            s.duplicate(split).unwrap();
        }),
        ("gain [eq|[delay|chorus] wah] reverb", &|s| {
            let chorus = effects::find("chorus").unwrap();
            s.insert_beside(delay, chorus, false).unwrap();
        }),
        ("gain [gain|delay wah] reverb", &|s| {
            s.replace(eq, effects::find("gain").unwrap());
        }),
    ];
    for (expected, step) in steps {
        step(&mut session);
        session.commit();
        assert_eq!(names(&session), expected);
        if *session.snapshot() != original {
            session.undo();
        }
        assert!(*session.snapshot() == original, "{expected} is one step");
    }
    // Only a new split is needed when there is no empty lane yet.
    session.remove(eq);
    session
        .move_to(
            wah,
            Place {
                lane: Lane::Branch(split, Side::A),
                index: 0,
            },
        )
        .unwrap();
    session.remove(delay);
    let chorus = effects::find("chorus").unwrap();
    session.insert_beside(wah, chorus, true).unwrap();
    assert_eq!(names(&session), "gain [wah|chorus] reverb");
    assert!(session.is_spread(split));
}

#[test]
fn swapping_lanes_takes_levels_and_panning_along() {
    let (mut session, _processor) = session();
    let [_, split, ..] = split_chain(&mut session);
    session.set_value(split, split_param("level_b").unwrap(), -12.0);
    session.set_spread(split, true);
    session.swap_lanes(split);
    let value = |id| session.block(split).unwrap().values[split_param(id).unwrap()];
    assert_eq!(
        [value("level_a"), value("pan_a"), value("pan_b")],
        [-12.0, 100.0, -100.0]
    );
}

#[test]
fn a_full_chain_refuses_more_without_changing() {
    let (mut session, _processor) = session();
    let [_, split, eq, ..] = split_chain(&mut session);
    while session.chain().len() < MAX_BLOCKS - 1 {
        add(&mut session, "gain");
    }
    let before = session.snapshot().clone();
    assert_eq!(session.duplicate(split), Err(Error::ChainFull));
    let gain = effects::find("gain").unwrap();
    assert_eq!(session.insert_beside(eq, gain, true), Err(Error::ChainFull));
    assert_eq!(*session.snapshot(), before);
}

fn note(session: &Session, id: BlockId) -> Option<String> {
    session.note(id, 0).map(|(note, _)| note.to_string())
}

#[test]
fn a_tempo_change_and_everything_that_follows_is_one_step() {
    let (mut session, _processor) = session();
    let delay = add(&mut session, "delay");
    let tremolo = add(&mut session, "tremolo");
    let fixed = add(&mut session, "delay");
    session.set_note(delay, 0, Some(Note::DOTTED_EIGHTH));
    session.set_note(tremolo, 0, Some("1/4".parse().unwrap()));
    session.commit();
    let value = |session: &Session, id| session.block(id).unwrap().values[0];
    assert_eq!(value(&session, delay), 375.0);
    assert_eq!(value(&session, tremolo), 2.0);
    for tempo in [100.0, 80.0, 60.0] {
        session.set_tempo(tempo);
    }
    session.commit();
    assert_eq!(value(&session, delay), 750.0);
    assert_eq!(value(&session, tremolo), 1.0);
    assert_eq!(value(&session, fixed), 420.0);
    session.undo();
    assert_eq!((session.tempo(), value(&session, delay)), (120.0, 375.0));
    session.redo();
    assert_eq!((session.tempo(), value(&session, delay)), (60.0, 750.0));
    // Slower than the delay can go; the note is kept for later.
    session.set_note(delay, 0, Some("1/1".parse().unwrap()));
    assert_eq!(value(&session, delay), 2000.0);
    session.set_tempo(150.0);
    assert_eq!(value(&session, delay), 1600.0);
    for (odd, expected) in [(1.0, 30.0), (1e9, 300.0), (f32::NAN, 120.0), (90.04, 90.0)] {
        session.set_tempo(odd);
        assert_eq!(session.tempo(), expected);
    }
}

#[test]
fn turning_steps_through_notes_and_a_typed_value_ends_it() {
    let (mut session, _processor) = session();
    let delay = add(&mut session, "delay");
    let spec = &session.chain()[0].effect.params[0];
    session.set_note(delay, 0, Some(Note::DOTTED_EIGHTH));
    session.commit();
    // A little further than half way to the next.
    session.set_travel(delay, 0, spec.to_travel(440.0));
    assert_eq!(note(&session, delay).unwrap(), "1/4");
    assert_eq!(session.block(delay).unwrap().values[0], 500.0);
    session.turn(delay, 0, -0.005);
    assert_eq!(note(&session, delay).unwrap(), "1/8.");
    session.turn(delay, 0, 0.05);
    session.reset(delay, 0);
    assert_eq!(note(&session, delay).unwrap(), "1/8.");
    session.set_value(delay, 0, 380.0);
    assert_eq!(note(&session, delay), None);
    session.undo();
    assert_eq!(note(&session, delay).unwrap(), "1/8.");
    // Feedback has nothing to do with the tempo.
    session.set_note(delay, 1, Some(Note::DOTTED_EIGHTH));
    assert_eq!(session.note(delay, 1), None);
}

#[test]
fn presets_keep_lanes_tempo_and_notes() {
    let (mut session, _processor) = session();
    let [_, split, _, delay, ..] = split_chain(&mut session);
    let chorus = effects::find("chorus").unwrap();
    session.insert_beside(delay, chorus, true).unwrap();
    session.set_tempo(92.5);
    session.set_note(delay, 0, Some(Note::DOTTED_EIGHTH));
    session.set_bypassed(split, true);
    let saved = session.preset("worship");
    let text = saved.to_toml().unwrap();
    let read = Preset::from_toml(&text).unwrap();
    assert_eq!(read, saved);

    let (mut other, _processor) = self::session();
    other.load(&read).unwrap();
    assert_eq!(other.preset("worship"), saved);
    assert_eq!(names(&other), "gain [eq|[delay|chorus] wah] reverb");
    assert_well_formed(other.chain());
    assert!(!other.is_modified());
    other.set_tempo(93.0);
    assert!(other.is_modified());
    other.undo();
    assert!(!other.is_modified());
    let [a, b] = [Side::A, Side::B].map(|side| Lane::Branch(other.chain()[1].id, side));
    let first = |lane| {
        other
            .chain()
            .iter()
            .find(|block| block.lane == lane)
            .unwrap()
            .id
    };
    let (eq, inner) = (first(a), first(b));
    other.move_to(eq, Place { lane: b, index: 0 }).unwrap();
    assert!(other.is_modified());
    other.undo();
    // Removing and adding the same again is no change either.
    other.swap_lanes(inner);
    assert!(other.is_modified());
    other.swap_lanes(inner);
    assert!(!other.is_modified());
}

#[test]
fn presets_from_before_splits_and_tempo_still_load() {
    let text = r#"
        version = 1
        name = "Old"
        [[blocks]]
        effect = "delay"
        [blocks.params]
        time = 300.0
        [[blocks]]
        effect = "gain"
        bypassed = true
    "#;
    let (mut session, _processor) = session();
    session.load(&Preset::from_toml(text).unwrap()).unwrap();
    assert_eq!(names(&session), "delay gain");
    assert_eq!(session.tempo(), DEFAULT_TEMPO);
    assert_eq!(session.chain()[0].values[0], 300.0);
    assert!(!session.uses_tempo() && !session.is_modified());
}

#[test]
fn impossible_lanes_and_notes_are_refused() {
    let (mut session, _processor) = session();
    let gain = || PresetBlock {
        effect: "gain".to_owned(),
        ..PresetBlock::default()
    };
    let with_notes = |effect: &str, param: &str, note: &str| PresetBlock {
        effect: effect.to_owned(),
        notes: [(param.to_owned(), note.to_owned())].into(),
        ..PresetBlock::default()
    };
    let deep = |levels: usize| {
        (0..levels).fold(gain(), |inner, _| PresetBlock {
            effect: "split".to_owned(),
            b: vec![inner],
            ..PresetBlock::default()
        })
    };
    let bad = [
        PresetBlock {
            a: vec![gain()],
            ..gain()
        },
        with_notes("delay", "time", "1/7"),
        with_notes("delay", "feedback", "1/8"),
        with_notes("delay", "nope", "1/8"),
        deep(MAX_DEPTH + 1),
    ];
    for block in bad {
        assert!(session.load(&Preset::new("bad", vec![block])).is_err());
        assert!(session.chain().is_empty());
    }
    session
        .load(&Preset::new("deep", vec![deep(MAX_DEPTH)]))
        .unwrap();
    let full = vec![gain(); MAX_BLOCKS];
    session.load(&Preset::new("full", full)).unwrap();
    let over = vec![gain(); MAX_BLOCKS + 1];
    let over = session.load(&Preset::new("over", over));
    assert_eq!(over, Err(Error::ChainFull));
    assert_eq!(session.chain().len(), MAX_BLOCKS);
}

/// Puts `levels` splits into each other, with a pedal in the innermost.
fn nest(session: &mut Session, levels: usize) -> (Vec<BlockId>, BlockId) {
    let mut lane = Lane::Main;
    let mut splits = Vec::new();
    for _ in 0..levels {
        let id = session.new_id();
        let index = usize::MAX;
        session.insert(id, &SPLIT, Place { lane, index }).unwrap();
        lane = Lane::Branch(id, Side::A);
        splits.push(id);
    }
    let gain = effects::find("gain").unwrap();
    let id = session.new_id();
    session.insert(id, gain, Place { lane, index: 0 }).unwrap();
    (splits, id)
}

#[test]
fn splits_nested_too_deep_are_refused_before_anything_changes() {
    let (mut session, _processor) = session();
    let (splits, pedal) = nest(&mut session, MAX_DEPTH);
    let (pair, _) = nest(&mut session, 2);
    let gain = effects::find("gain").unwrap();
    let before = session.snapshot().clone();
    let innermost = Lane::Branch(splits[MAX_DEPTH - 1], Side::A);
    let place = |split, index| Place {
        lane: Lane::Branch(split, Side::A),
        index,
    };
    let new = session.new_id();
    let top = |lane| Place { lane, index: 0 };
    let refused = [
        session.insert(new, &SPLIT, top(innermost)),
        session.insert_beside(splits[0], gain, true).map(drop),
        session.insert_beside(pedal, &SPLIT, false).map(drop),
        // A split counts with everything in it.
        session.move_to(pair[0], place(splits[1], 0)),
        session.move_to(pair[0], place(splits[2], 0)),
    ];
    assert_eq!(refused, [const { Err(Error::TooDeep) }; 5]);
    assert_eq!(*session.snapshot(), before);
    // All of these just fit.
    session.move_to(pair[1], place(splits[1], 9)).unwrap();
    session.move_to(pair[0], place(splits[0], 0)).unwrap();
    session.insert(new, gain, top(innermost)).unwrap();
    session.move_to(pedal, 0).unwrap();
    session.insert_beside(pedal, &SPLIT, false).unwrap();
    assert_well_formed(session.chain());
}

#[test]
fn the_engine_never_has_to_nest_deeper_on_the_way() {
    let (mut session, _processor) = session();
    let (target, _) = nest(&mut session, 2);
    let (moved, _) = nest(&mut session, 3);
    session.sync_engine().unwrap();
    // The first split only fits once the ones in it are gone.
    session.move_to(moved[1], usize::MAX).unwrap();
    let lane = Lane::Branch(target[1], Side::B);
    session.move_to(moved[0], Place { lane, index: 0 }).unwrap();
    session.sync_engine().unwrap();
    assert_eq!(engine_blocks(&session), engine_view(&session.preset("")));
}

#[test]
fn swapping_keeps_what_both_effects_have() {
    let (mut session, _processor) = session();
    let id = add(&mut session, "delay");
    let find = |effect: &str, param: &str| {
        let params = effects::find(effect).unwrap().params;
        params.iter().position(|spec| spec.id == param).unwrap()
    };
    session.set_value(id, find("delay", "feedback"), 61.0);
    session.set_note(id, find("delay", "time"), Some(Note::DOTTED_EIGHTH));
    session.set_bypassed(id, true);
    session.set_stereo(id, true);
    session.commit();
    session.replace(id, effects::find("digital").unwrap());
    session.sync_engine().unwrap();
    let block = session.block(id).unwrap();
    assert_eq!(block.effect.id, "digital");
    assert_eq!(block.values[find("digital", "feedback")], 61.0);
    assert_eq!(
        block.notes[find("digital", "time")],
        Some(Note::DOTTED_EIGHTH)
    );
    assert!(block.bypassed && block.stereo);
    assert_eq!(engine_blocks(&session), engine_view(&session.preset("")));
}

#[test]
fn gear_made_stereo_is_stereo_in_the_engine_and_in_the_preset() {
    let (mut session, _processor) = session();
    let id = add(&mut session, "gain");
    session.commit();
    session.sync_engine().unwrap();
    session.set_stereo(id, true);
    session.commit();
    session.sync_engine().unwrap();
    assert!(session.preset("").blocks[0].stereo);
    assert_eq!(engine_blocks(&session), engine_view(&session.preset("")));
    assert!(session.is_synced());
    session.undo();
    assert!(!session.preset("").blocks[0].stereo);
}

#[test]
fn undo_is_offered_when_there_is_something_to_undo() {
    let (mut session, _processor) = session();
    let offers = |session: &Session| (session.can_undo(), session.can_redo());
    assert_eq!(offers(&session), (false, false));
    let id = add(&mut session, "gain");
    assert_eq!(offers(&session), (true, false));
    session.commit();
    session.set_value(id, 0, 5.0);
    session.commit();
    session.undo();
    assert_eq!(offers(&session), (true, true));
    // Another edit takes the place of what was undone.
    session.set_value(id, 0, 7.0);
    assert_eq!(offers(&session), (true, false));
    session.undo();
    session.undo();
    assert!(!session.can_undo() && session.chain().is_empty());
}

#[test]
fn the_oldest_steps_are_forgotten_first() {
    let (mut session, _processor) = session();
    let id = add(&mut session, "gain");
    session.commit();
    for step in 0..HISTORY + 10 {
        session.set_value(id, 0, step as f32 / 100.0);
        session.commit();
    }
    assert_eq!(session.undo.len(), HISTORY);
    session.undo();
    assert_eq!(session.chain()[0].values[0], (HISTORY + 8) as f32 / 100.0);
}

#[test]
fn levels_reach_the_engine_and_a_control_goes_back_to_its_default() {
    let (mut session, _processor) = session();
    let id = add(&mut session, "gain");
    session.set_gains(-6.0, 3.0);
    session.set_value(id, 0, 5.0);
    session.sync_engine().unwrap();
    let gains = [
        session.controller.input_gain(),
        session.controller.output_gain(),
    ];
    assert_eq!(gains, [-6.0, 3.0]);
    session.reset(id, 0);
    let block = session.block(id).unwrap();
    assert_eq!(block.values[0], block.effect.params[0].default);
}
