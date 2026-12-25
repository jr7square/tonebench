//! The whole interface, driven like a player would.

mod rig;

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command as Process, Stdio},
    time::{Duration, Instant},
};

use eframe::egui::{Event, Key, Modifiers, Pos2, ViewportCommand, pos2, vec2};
use tonebench_audio::{Config, Connection};
use tonebench_engine::{BlockId, FileStatus};

use super::{
    audio::State,
    files::{Dialog, Done},
    meters::Advice,
    offscreen::Harness,
    settings::PortChoice,
};

const SCALE: f32 = 1.6;

pub(super) fn harness(effects: &[&str]) -> Harness {
    let mut harness = Harness::new([1920, 1800], SCALE);
    harness.settle().unwrap();
    for id in effects {
        let effect = super::effects::find(id).unwrap();
        let ctx = harness.ctx.clone();
        harness.shell.add_after_selection(&ctx, effect, None);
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
fn gear_is_added_by_clicking_and_inserted_by_dragging() {
    let mut harness = harness(&["gain", "eq"]);
    click(&mut harness, "Chorus");
    assert_eq!(chain(&harness), ["gain", "eq", "chorus"]);

    let row = find(&harness, "Reverb");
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
    let row = find(&harness, "Reverb");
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
    let mut harness = harness(&["gain", "chorus", "wah"]);
    // Makes room for all of them in one row.
    key(&mut harness, Key::G);
    let rect = |harness: &Harness, index| {
        let id = id(harness, index);
        harness.shell.stage.block_rect(id).unwrap()
    };
    let from = rect(&harness, 0).left_center() + vec2(5.0, 0.0);
    let last = rect(&harness, 2);
    let to = last.center() + vec2(0.0, 15.0);
    assert_eq!(rect(&harness, 0).top(), last.top());
    press(&mut harness, from);
    drag(&mut harness, from, to);
    release(&mut harness, to);
    assert_eq!(chain(&harness), ["chorus", "wah", "gain"]);
    command(&mut harness, Key::Z);
    assert_eq!(chain(&harness), ["gain", "chorus", "wah"]);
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
    harness.event(Event::Text("7.5".to_owned()));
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
    click(&mut harness, "Reverb");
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
    click(&mut harness, "NAM Capture");
    let Some(Dialog::Pick { id, need, .. }) = harness.shell.take_dialog() else {
        panic!("did not ask for a file");
    };
    assert_eq!(need.extension, "nam");
    harness.shell.files.answer(Done::Picked(id, capture()));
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

    // The name on the gear leads back to the dialog, without picking it up.
    let tape = find(&harness, "lstm");
    press(&mut harness, tape);
    assert!(!harness.shell.stage.is_dragging());
    release(&mut harness, tape);
    assert!(matches!(
        harness.shell.take_dialog(),
        Some(Dialog::Pick { .. })
    ));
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

/// A `PipeWire` without devices, so that the player's own is left alone.
struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

const SERVER_PID: &str = "TONEBENCH_TEST_SERVER_PID";
const SERVER_CONFIG: &str = r"
context.properties = {
    core.daemon = true
    core.name = tonebench-test
    default.clock.rate = 48000
    default.clock.allowed-rates = [ 48000 44100 ]
}
context.spa-libs = { support.* = support/libspa-support }
context.modules = [
    { name = libpipewire-module-protocol-native }
    { name = libpipewire-module-metadata }
    { name = libpipewire-module-spa-node-factory }
    { name = libpipewire-module-client-node }
    { name = libpipewire-module-access }
    { name = libpipewire-module-link-factory }
]
context.objects = [ {
    factory = spa-node-factory
    args = {
        factory.name = support.node.driver
        node.name = Dummy-Driver
        node.group = pipewire.dummy
        priority.driver = 20000
    }
} ]
";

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

#[cfg(target_os = "linux")]
#[test]
fn live_audio_survives_the_server_changing_and_stopping() {
    if let Ok(pid) = std::env::var(SERVER_PID) {
        return play_live(&pid);
    }
    // Socket paths are limited to about 100 bytes.
    let folder = tempfile::Builder::new()
        .prefix("tb")
        .tempdir_in("/tmp")
        .unwrap();
    let config = folder.path().join("server.conf");
    fs::write(&config, SERVER_CONFIG).unwrap();
    let private = |program: &Path| {
        let mut process = Process::new(program);
        process
            .env("PIPEWIRE_RUNTIME_DIR", folder.path())
            .env("PIPEWIRE_REMOTE", "tonebench-test")
            .env("PIPEWIRE_LATENCY", "128/48000");
        process
    };
    let server = private(Path::new("pipewire"))
        .arg("-c")
        .arg(&config)
        .stderr(Stdio::null())
        .spawn();
    let Ok(server) = server.map(Server) else {
        eprintln!("skipped: PipeWire is not installed");
        return;
    };
    let start = Instant::now();
    while !folder.path().join("tonebench-test").exists() {
        assert!(start.elapsed() < Duration::from_secs(5), "no server");
        std::thread::sleep(Duration::from_millis(5));
    }
    let name = "app::tests::live_audio_survives_the_server_changing_and_stopping";
    let status = private(&std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(SERVER_PID, server.0.id().to_string())
        .status();
    assert!(status.unwrap().success());
}

/// Runs in a process that can only see the private server.
fn play_live(server: &str) {
    // Plays the part of the audio interface.
    let device = Connection::open(&Config {
        client_name: "device".to_owned(),
        input: None,
        output: None,
    });
    let device = device.map_err(|error| error.to_string()).unwrap();
    let device = device.start(Box::new(|left, _| left.fill(0.3)));
    let mut harness = harness(&["gain", "chorus"]);
    key(&mut harness, Key::A);
    wait_until(&mut harness, "ports", |h| h.shell.audio.ports.is_some());
    assert_eq!(harness.shell.audio.state, State::Off, "before any choice");
    key(&mut harness, Key::Escape);

    harness.shell.store.settings.ports = Some(PortChoice {
        input: "device:out_left".to_owned(),
        output: ["device:input", "device:input"].map(str::to_owned),
    });
    let ctx = harness.ctx.clone();
    harness.shell.start_audio(&ctx);
    // Changes made while connecting must not be lost.
    click(&mut harness, "Reverb");
    let live = |h: &Harness| h.shell.audio.state == State::Live;
    wait_until(&mut harness, "live audio", live);
    wait_until(&mut harness, "health", |h| h.shell.audio.stats().is_some());
    let stats = harness.shell.audio.stats().unwrap();
    assert_eq!(stats.format.sample_rate, 48_000);
    assert_eq!(stats.format.buffer_size, 128, "the wanted buffer");
    assert!(harness.shell.silent.is_none());
    let loud = |h: &Harness| h.shell.meters.advice() == Advice::Right;
    wait_until(&mut harness, "input level", loud);
    in_sync(&mut harness);

    let status = Process::new("pw-metadata")
        .args(["-n", "settings", "0", "clock.force-rate", "44100"])
        .stdout(Stdio::null())
        .status();
    assert!(status.unwrap().success());
    wait_until(&mut harness, "new rate", |h| {
        let stats = h.shell.audio.stats();
        live(h) && stats.is_some_and(|stats| stats.format.sample_rate == 44_100)
    });
    in_sync(&mut harness);

    let killed = Process::new("kill").arg(server).status();
    assert!(killed.unwrap().success());
    wait_until(&mut harness, "failure", |h| {
        matches!(h.shell.audio.state, State::Failed(_))
    });
    assert_eq!(chain(&harness), ["gain", "chorus", "reverb"]);
    command(&mut harness, Key::Z);
    assert_eq!(chain(&harness), ["gain", "chorus"]);
    in_sync(&mut harness);
    drop(device);
}

/// Waits until the running engine has the chain on screen.
fn in_sync(harness: &mut Harness) {
    wait_until(harness, "engine in sync", |h| h.shell.session.is_synced());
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
