//! The interface with live audio, on a `PipeWire` of its own.

use std::{
    fs,
    path::Path,
    process::{Child, Command as Process, Stdio},
    time::{Duration, Instant},
};

use eframe::egui::Key;
use tonebench_audio::{Config, Connection};

use super::super::{audio::State, meters::Advice, offscreen::Harness, settings::PortChoice};
use super::{chain, click_gear, command, harness, key, wait_until};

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
        let required = std::env::var_os("TONEBENCH_REQUIRE_AUDIO").is_some();
        assert!(!required, "PipeWire is not installed");
        eprintln!("skipped: PipeWire is not installed");
        return;
    };
    let start = Instant::now();
    while !folder.path().join("tonebench-test").exists() {
        assert!(start.elapsed() < Duration::from_secs(5), "no server");
        std::thread::sleep(Duration::from_millis(5));
    }
    let name = "app::tests::live::live_audio_survives_the_server_changing_and_stopping";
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
        ..Config::default()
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
        output: Some(["device:input", "device:input"].map(str::to_owned)),
    });
    let ctx = harness.ctx.clone();
    harness.shell.start_audio(&ctx);
    // Changes made while connecting must not be lost.
    click_gear(&mut harness, "Reverb");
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

    // The tuner needs no output.
    let ports = harness.shell.store.settings.ports.as_mut().unwrap();
    let output = ports.output.take();
    harness.shell.start_audio(&ctx);
    wait_until(&mut harness, "audio without an output", live);
    wait_until(&mut harness, "input level without an output", loud);
    harness.shell.store.settings.ports.as_mut().unwrap().output = output;
    harness.shell.start_audio(&ctx);
    wait_until(&mut harness, "live audio again", live);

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
