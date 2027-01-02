//! The whole interface, driven like a player would.

mod drawer;
#[cfg(target_os = "linux")]
mod live;
mod midi;
mod models;
mod overview;
mod rig;
mod tempo;

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use eframe::egui::{
    Event, Key, Modifiers, Pos2, ViewportCommand,
    accesskit::{Node, Role, Toggled},
    pos2, vec2,
};
use tonebench_dsp::Kind;
use tonebench_engine::{BlockId, FileStatus};

use super::{
    files::{Dialog, Done},
    library::models::{Gear, Purpose},
    offscreen::Harness,
};
use crate::gear::{self, Amp, Cab, Look, Paint, Stomp};

const SCALE: f32 = 1.6;

pub(super) fn harness(effects: &[&str]) -> Harness {
    let mut harness = Harness::new([2560, 2400], SCALE);
    harness.settle().unwrap();
    for id in effects {
        let effect = super::effects::find(id).unwrap();
        let ctx = harness.ctx.clone();
        harness.shell.add_after_selection(&ctx, effect);
    }
    harness.settle().unwrap();
    harness
}

fn chain(harness: &Harness) -> Vec<&'static str> {
    let chain = harness.shell.session.chain().iter();
    chain.map(|block| block.effect.id).collect()
}

fn id(harness: &Harness, index: usize) -> BlockId {
    harness.shell.session.chain()[index].id
}

fn value(harness: &Harness, index: usize, param: usize) -> f32 {
    harness.shell.session.chain()[index].values[param]
}

/// Middle of a widget, found the way a screen reader does.
pub(super) fn find(harness: &Harness, label: &str) -> Pos2 {
    let named = |(_, node): &&_| {
        let node: &eframe::egui::accesskit::Node = node;
        node.label() == Some(label) || node.value() == Some(label)
    };
    let Some((_, node)) = harness.nodes.iter().find(named) else {
        let labels = harness.nodes.iter().filter_map(|(_, node)| node.label());
        panic!("no {label:?} among {:?}", labels.collect::<Vec<_>>());
    };
    let bounds = node.bounds().unwrap();
    let min = pos2(bounds.x0 as f32, bounds.y0 as f32);
    min.lerp(pos2(bounds.x1 as f32, bounds.y1 as f32), 0.5)
}

pub(super) fn press(harness: &mut Harness, at: Pos2) {
    harness.move_to(at);
    harness.frame();
    harness.button(at, true);
    harness.frame();
}

pub(super) fn drag(harness: &mut Harness, from: Pos2, to: Pos2) {
    for step in 1..=20 {
        harness.move_to(from.lerp(to, step as f32 / 20.0));
        harness.frame();
    }
}

pub(super) fn release(harness: &mut Harness, at: Pos2) {
    harness.button(at, false);
    harness.settle().unwrap();
}

pub(super) fn click(harness: &mut Harness, label: &str) {
    let at = find(harness, label);
    press(harness, at);
    release(harness, at);
}

/// A section in the list of the drawer. What is shown beside the list says the
/// same words in other roles.
pub(super) fn section(harness: &Harness, kind: Kind) -> &Node {
    let mut nodes = harness.nodes.iter().map(|(_, node)| node);
    let row = nodes.find(|node| {
        node.role() == Role::DisclosureTriangle && node.label() == Some(kind.plural())
    });
    row.unwrap_or_else(|| panic!("no section {kind:?}"))
}

pub(super) fn click_section(harness: &mut Harness, kind: Kind) {
    let bounds = section(harness, kind).bounds().unwrap();
    let at = pos2(
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    );
    press(harness, at);
    release(harness, at);
}

/// Middle of an effect's row in the drawer, whose section is opened first.
pub(super) fn gear(harness: &mut Harness, name: &str) -> Pos2 {
    let mut effects = super::effects::all();
    let effect = effects.find(|effect| effect.name == name);
    let models = harness.shell.library.models.as_deref().unwrap_or_default();
    let model = models.iter().find(|model| model.name == name);
    let kind = (effect.map(|effect| effect.kind))
        .or(model.map(|model| model.kind))
        .expect(name);
    if harness.shell.open_section != Some(kind) {
        click_section(harness, kind);
    }
    find(harness, name)
}

pub(super) fn click_gear(harness: &mut Harness, name: &str) {
    let at = gear(harness, name);
    press(harness, at);
    release(harness, at);
}

pub(super) fn key(harness: &mut Harness, key: Key) {
    harness.press(Modifiers::NONE, key);
    harness.settle().unwrap();
}

pub(super) fn command(harness: &mut Harness, key: Key) {
    harness.press(Modifiers::COMMAND, key);
    harness.settle().unwrap();
}

fn save_as(harness: &mut Harness, path: &Path) {
    let shell = &mut harness.shell;
    assert!(matches!(shell.take_dialog(), Some(Dialog::Save { .. })));
    shell.files.answer(Done::SaveTo(path.to_owned()));
    harness.settle().unwrap();
}

#[test]
fn the_level_knobs_work_without_live_audio_and_do_not_edit_the_preset() {
    let mut harness = harness(&["gain"]);
    let gains = |h: &Harness| {
        [
            h.shell.store.settings.input_gain,
            h.shell.store.settings.output_gain,
        ]
    };
    let first = gains(&harness);
    let can_undo = harness.shell.session.can_undo();
    for (name, index) in [("Input level", 0), ("Output level", 1)] {
        let at = find(&harness, name);
        press(&mut harness, at);
        drag(&mut harness, at, at - vec2(0.0, 40.0));
        release(&mut harness, at - vec2(0.0, 40.0));
        let turned = gains(&harness)[index];
        assert!(turned > first[index] + 3.0, "{name}: {turned}");
        key(&mut harness, Key::ArrowDown);
        // To a whole decibel, about one lower.
        let now = gains(&harness)[index];
        let step = turned - now;
        assert!((0.45..1.55).contains(&step), "{name}: {step}");
        assert!((now - now.round()).abs() < 1e-4, "{name}: {now}");
        // Far beyond the end.
        press(&mut harness, at);
        drag(&mut harness, at, at - vec2(0.0, 2000.0));
        release(&mut harness, at - vec2(0.0, 2000.0));
        assert_eq!(gains(&harness)[index], [24.0, 12.0][index]);
    }
    assert!(harness.shell.session.is_synced());
    assert_eq!(harness.shell.session.can_undo(), can_undo);
}

#[test]
fn levels_are_typed_in_decibels() {
    let mut harness = harness(&["gain"]);
    let name = "Input level in decibels";
    let exact = 1.234;
    harness.shell.store.settings.input_gain = exact;
    click(&mut harness, name);
    key(&mut harness, Key::Enter);
    assert_eq!(harness.shell.store.settings.input_gain, exact);
    for (text, gain) in [("7.5", 7.5), ("-6 dB", -6.0), ("0", 0.0)] {
        click(&mut harness, name);
        command(&mut harness, Key::A);
        harness.event(Event::Text(text.to_owned()));
        key(&mut harness, Key::Enter);
        let now = harness.shell.store.settings.input_gain;
        assert!((now - gain).abs() < 1e-4, "{text}: {now}");
    }
}

#[test]
fn gear_is_added_by_clicking_and_inserted_by_dragging() {
    let mut harness = harness(&["gain", "eq"]);
    click_gear(&mut harness, "Chorus");
    assert_eq!(chain(&harness), ["gain", "eq", "chorus"]);

    let row = gear(&mut harness, "Reverb");
    let first = harness.shell.stage.block_rect(id(&harness, 0)).unwrap();
    let left_of_first = pos2(first.left() + 4.0, first.center().y);
    press(&mut harness, row);
    drag(&mut harness, row, left_of_first);
    // Nothing is in the chain until it is let go.
    assert_eq!(chain(&harness).len(), 3);
    release(&mut harness, left_of_first);
    assert_eq!(chain(&harness), ["reverb", "gain", "eq", "chorus"]);
    command(&mut harness, Key::Z);
    assert_eq!(chain(&harness), ["gain", "eq", "chorus"]);
}

#[test]
fn gear_dropped_outside_or_cancelled_is_not_added() {
    let mut harness = harness(&["gain"]);
    let row = gear(&mut harness, "Reverb");
    let board = pos2(900.0, 400.0);
    press(&mut harness, row);
    drag(&mut harness, row, board);
    drag(&mut harness, board, row + vec2(0.0, 60.0));
    release(&mut harness, row + vec2(0.0, 60.0));
    assert_eq!(chain(&harness), ["gain"]);

    press(&mut harness, row);
    drag(&mut harness, row, board);
    key(&mut harness, Key::Escape);
    release(&mut harness, board);
    assert_eq!(chain(&harness), ["gain"]);
}

#[test]
fn a_knob_drag_is_one_undo_step_and_escape_is_none() {
    let mut harness = harness(&["gain"]);
    let knob = harness.shell.stage.knob_rect(id(&harness, 0), 0).unwrap();
    let (from, to) = (knob.center(), knob.center() - vec2(0.0, 50.0));
    let before = value(&harness, 0, 0);

    press(&mut harness, from);
    drag(&mut harness, from, to);
    assert!(value(&harness, 0, 0) > before);
    key(&mut harness, Key::Escape);
    release(&mut harness, to);
    assert_eq!(value(&harness, 0, 0), before);

    press(&mut harness, from);
    drag(&mut harness, from, to);
    release(&mut harness, to);
    let turned = value(&harness, 0, 0);
    assert!(turned > before);
    command(&mut harness, Key::Z);
    assert_eq!(value(&harness, 0, 0), before);
    // The next step back is adding the pedal: Escape left nothing behind.
    command(&mut harness, Key::Z);
    assert!(chain(&harness).is_empty());
}

#[test]
fn pedals_can_be_reordered_with_the_pointer() {
    let mut harness = harness(&["gain", "overdrive"]);
    let rect = |harness: &Harness, index| {
        let id = id(harness, index);
        harness.shell.stage.block_rect(id).unwrap()
    };
    let from = rect(&harness, 0).left_center() + vec2(5.0, 0.0);
    let last = rect(&harness, 1);
    let to = last.center() + vec2(0.0, 15.0);
    press(&mut harness, from);
    drag(&mut harness, from, to);
    release(&mut harness, to);
    assert_eq!(chain(&harness), ["overdrive", "gain"]);
    command(&mut harness, Key::Z);
    assert_eq!(chain(&harness), ["gain", "overdrive"]);
}

#[test]
fn everything_can_be_done_from_the_keyboard() {
    let mut harness = harness(&["gain", "eq"]);
    harness.shell.selected = None;
    key(&mut harness, Key::ArrowRight);
    key(&mut harness, Key::Tab);
    let before = value(&harness, 0, 0);
    key(&mut harness, Key::ArrowUp);
    let coarse = value(&harness, 0, 0) - before;
    harness.press(Modifiers::SHIFT, Key::ArrowUp);
    harness.settle().unwrap();
    let fine = value(&harness, 0, 0) - before - coarse;
    assert!(0.0 < fine && fine < coarse / 4.0, "{fine} {coarse}");

    harness.event(Event::Text("-".to_owned()));
    harness.frame();
    harness.event(Event::Text("7.5 dB".to_owned()));
    key(&mut harness, Key::Enter);
    assert_eq!(value(&harness, 0, 0), -7.5);

    key(&mut harness, Key::Space);
    assert!(harness.shell.session.chain()[0].bypassed);
    command(&mut harness, Key::ArrowRight);
    assert_eq!(chain(&harness), ["eq", "gain"]);
    key(&mut harness, Key::Delete);
    assert_eq!(chain(&harness), ["eq"]);
    for _ in 0..3 {
        command(&mut harness, Key::Z);
    }
    assert_eq!(chain(&harness), ["gain", "eq"]);
    assert!(!harness.shell.session.chain()[0].bypassed);
    assert_eq!(value(&harness, 0, 0), -7.5);
}

#[test]
fn swapping_keeps_the_place_in_the_chain() {
    let mut harness = harness(&["gain", "eq", "wah"]);
    harness.shell.selected = Some(id(&harness, 1));
    key(&mut harness, Key::S);
    click_gear(&mut harness, "Reverb");
    assert_eq!(chain(&harness), ["gain", "reverb", "wah"]);
}

#[test]
fn unsaved_work_survives_closing_and_other_files_survive_saving() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("lead.toml");
    fs::write(&path, "precious").unwrap();
    let mut harness = harness(&["gain"]);

    harness.close_requested = true;
    harness.frame();
    assert!(harness.commands.contains(&ViewportCommand::CancelClose));
    harness.settle().unwrap();
    // The safe answer has the keyboard.
    key(&mut harness, Key::Enter);
    save_as(&mut harness, &path);
    assert_eq!(fs::read_to_string(&path).unwrap(), "precious");
    click(&mut harness, "Cancel");
    assert!(harness.shell.session.is_modified());

    let path = folder.path().join("rhythm.toml");
    command(&mut harness, Key::S);
    save_as(&mut harness, &path);
    assert!(!harness.shell.session.is_modified());
    harness.close_requested = true;
    harness.frame();
    assert!(!harness.commands.contains(&ViewportCommand::CancelClose));

    let mut other = self::harness(&[]);
    let ctx = other.ctx.clone();
    other.shell.open(&ctx, path);
    other.settle().unwrap();
    assert_eq!(chain(&other), ["gain"]);
    assert_eq!(other.shell.document.name, "rhythm");
}

fn capture() -> PathBuf {
    let fixtures = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../tonebench-captures/tests/fixtures"
    );
    Path::new(fixtures).join("lstm.nam")
}

#[test]
fn a_capture_is_chosen_saved_and_opened_again() {
    let mut harness = harness(&["gain"]);
    click_section(&mut harness, Kind::Amp);
    click(&mut harness, "Add amp model");
    let Some(Dialog::Models { need, purpose, .. }) = harness.shell.take_dialog() else {
        panic!("did not ask for files");
    };
    assert_eq!(need.extension, "nam");
    // Without a library, there is no list for it to go to.
    let chosen = Done::Chosen(vec![capture()], None, purpose);
    harness.shell.files.answer(chosen);
    harness.settle().unwrap();
    let id = id(&harness, 1);
    let ready = |h: &Harness| h.shell.session.file_status(id) == Some(FileStatus::Ready);
    wait_until(&mut harness, "capture", ready);
    harness.settle().unwrap();

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("amp.toml");
    command(&mut harness, Key::S);
    save_as(&mut harness, &path);
    let mut other = self::harness(&[]);
    let ctx = other.ctx.clone();
    other.shell.open(&ctx, path);
    other.settle().unwrap();
    let file = other.shell.session.chain()[1].file.clone().unwrap();
    assert!(file.path.canonicalize().unwrap() == capture().canonicalize().unwrap());

    // The name on the gear leads to the others, without picking it up.
    let tape = find(&harness, "lstm");
    press(&mut harness, tape);
    assert!(!harness.shell.stage.is_dragging());
    release(&mut harness, tape);
    find(&harness, "Replaces lstm");
    click(&mut harness, "Add amp model");
    let dialog = harness.shell.take_dialog();
    assert!(
        matches!(dialog, Some(Dialog::Models { purpose: Purpose::Block(block), .. }) if block == id)
    );
}

#[test]
fn files_dropped_from_the_desktop_become_gear_in_one_step() {
    let mut harness = harness(&["gain"]);
    let ctx = harness.ctx.clone();
    let files = [capture(), "/nowhere/lost.wav".into(), "song.mp3".into()];
    let files = files.iter().map(PathBuf::as_path);
    harness.shell.take_files(&ctx, files);
    harness.frame();
    assert_eq!(chain(&harness), ["gain", "nam", "cab"]);
    let cab = id(&harness, 2);
    wait_until(&mut harness, "answer", |h| {
        h.shell.session.file_status(cab) == Some(FileStatus::Missing)
    });
    assert!(harness.shell.take_dialog().is_none());
    find(&harness, "Not found: lost");
    command(&mut harness, Key::Z);
    command(&mut harness, Key::Z);
    assert_eq!(chain(&harness), ["gain"]);
}

#[test]
fn an_impulse_response_makes_the_cabinet_look_like_the_real_one() {
    let mut harness = harness(&["cab"]);
    let cab = id(&harness, 0);
    let size = |h: &Harness| h.shell.stage.block_size(cab).unwrap();
    let plain = size(&harness);
    let effect = harness.shell.session.chain()[0].effect;
    let files = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/starter/files");
    let ctx = harness.ctx.clone();
    for (file, look) in [
        ("1x12 Open Back.wav", Cab::Open),
        ("2x12 Open Back.wav", Cab::Silver),
        ("4x12 Closed Back.wav", Cab::British),
        ("8x10 Bass.wav", Cab::Tower),
        ("4x12 Oversized.wav", Cab::Mesh),
        ("4x12 Brutal V30.wav", Cab::Mesh),
        ("4x12 Brutal Rockdriver.wav", Cab::British),
        ("Vintage Bass.wav", Cab::Tower),
    ] {
        // Without a look, as when a preset is opened.
        let gear = Gear {
            file: Some(files.join(file)),
            ..Gear::from(effect)
        };
        harness.shell.swap(&ctx, cab, &gear);
        harness.settle().unwrap();
        let expected = gear::captured_face(effect, Look::Cab(look)).size;
        assert_eq!(size(&harness), expected, "{file}");
        assert_ne!(expected, plain);
    }
    command(&mut harness, Key::Z);
    let before = gear::captured_face(effect, Look::Cab(Cab::British)).size;
    assert_eq!(size(&harness), before);
}

#[test]
fn a_capture_makes_the_amp_look_like_the_real_one() {
    let mut harness = harness(&["nam"]);
    let nam = id(&harness, 0);
    let size = |h: &Harness| h.shell.stage.block_size(nam).unwrap();
    let plain = size(&harness);
    let effect = harness.shell.session.chain()[0].effect;
    let files = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/starter/files");
    let ctx = harness.ctx.clone();
    let play = |path: &Path| Gear {
        file: Some(path.to_owned()),
        ..Gear::from(effect)
    };
    for (file, look) in [
        ("British Crunch.nam", Look::Head(Amp::Plexi)),
        ("American Clean.nam", Look::Head(Amp::Blackface)),
        ("Solid-State Clean.nam", Look::Rig(Amp::Jazz)),
    ] {
        harness.shell.swap(&ctx, nam, &play(&files.join(file)));
        harness.settle().unwrap();
        assert_eq!(size(&harness), gear::captured_face(effect, look).size);
    }
    // A capture without a telling name gets the usual amp.
    harness.shell.swap(&ctx, nam, &play(&capture()));
    harness.settle().unwrap();
    assert_eq!(size(&harness), plain);
    command(&mut harness, Key::Z);
    assert_eq!(
        size(&harness),
        gear::captured_face(effect, Look::Rig(Amp::Jazz)).size
    );
}

#[test]
fn nothing_is_drawn_while_nothing_happens() {
    let mut harness = harness(&["gain", "chorus", "reverb"]);
    // Lets the effect collection timer and tooltips run out.
    for _ in 0..200 {
        harness.frame();
    }
    assert_eq!(harness.repaint, Duration::MAX);
    // Neither does a resting pointer keep it busy.
    let knob = harness.shell.stage.knob_rect(id(&harness, 0), 0).unwrap();
    harness.move_to(knob.center());
    for _ in 0..200 {
        harness.frame();
    }
    assert_eq!(harness.repaint, Duration::MAX);
}

fn wait_until(harness: &mut Harness, what: &str, condition: impl Fn(&Harness) -> bool) {
    let start = Instant::now();
    while !condition(harness) {
        let state = &harness.shell.audio.state;
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "no {what}: {state:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
        harness.frame();
    }
}

#[test]
fn shortcuts_stay_in_their_columns() {
    for width in [760, 1000, 1101, 1400] {
        let mut harness = Harness::new([width, 1400], 1.0);
        harness.settle().unwrap();
        key(&mut harness, Key::F1);
        let bounds = |label: &str| {
            let mut nodes = harness.nodes.iter().map(|(_, node)| node);
            let node = nodes.find(|node| node.value() == Some(label));
            node.unwrap_or_else(|| panic!("no {label:?}"))
                .bounds()
                .unwrap()
        };
        let lefts = super::keys::HELP.map(|(heading, _)| bounds(heading).x0);
        for (heading, rows) in super::keys::HELP {
            let left = bounds(heading).x0;
            let next = lefts.iter().copied().filter(|other| *other > left);
            let end = next.fold(f64::from(width), f64::min);
            for (_, action) in rows {
                assert!(bounds(action).x1 < end, "{action} at {width}");
            }
        }
    }
}

#[test]
fn the_window_has_our_icon() {
    let icon = super::icon();
    assert_eq!((icon.width, icon.height), (256, 256));
}
