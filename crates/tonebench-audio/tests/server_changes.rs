//! Reactions to the server changing or disappearing.
//!
//! The user's own server must not be disturbed, so this starts a second
//! `PipeWire` with no devices and its own socket, and repeats this test in a
//! child process that can only see that one. Skipped without `PipeWire`, unless
//! `TONEBENCH_REQUIRE_AUDIO` is set.

#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::thread::sleep;
use std::time::{Duration, Instant};

use tonebench_audio::{Config, Connection, Event, Stream};

const TEST: &str = "survives_format_changes_and_shutdown";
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

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn private(program: impl AsRef<std::ffi::OsStr>, directory: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .env("PIPEWIRE_RUNTIME_DIR", directory)
        .env("PIPEWIRE_REMOTE", "tonebench-test");
    command
}

fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(start.elapsed() < Duration::from_secs(5), "no {what}");
        sleep(Duration::from_millis(5));
    }
}

#[test]
fn survives_format_changes_and_shutdown() {
    if let Ok(pid) = std::env::var(SERVER_PID) {
        return follow_changes(&pid);
    }
    // Socket paths are limited to about 100 bytes, which rules out `target`.
    let directory = std::env::temp_dir().join(format!("tonebench-{}", std::process::id()));
    std::fs::create_dir(&directory).unwrap();
    let config = directory.join("server.conf");
    std::fs::write(&config, SERVER_CONFIG).unwrap();

    let server = private("pipewire", &directory)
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
    wait_until("server", || directory.join("tonebench-test").exists());

    let status = private(std::env::current_exe().unwrap(), &directory)
        .args(["--exact", TEST, "--nocapture"])
        .env(SERVER_PID, server.0.id().to_string())
        .status()
        .unwrap();
    drop(server);
    std::fs::remove_dir_all(&directory).unwrap();
    assert!(status.success());
}

fn set(key: &str, value: u32) {
    // Inherits the environment that limits this process to the private server.
    let status = Command::new("pw-metadata")
        .args(["-n", "settings", "0", key, &value.to_string()])
        .stdout(Stdio::null())
        .status();
    assert!(status.unwrap().success());
}

fn follow_changes(server_pid: &str) {
    let connection = match Connection::open(&Config {
        client_name: "tonebench-test".to_owned(),
        input: None,
        output: None,
    }) {
        Ok(connection) => connection,
        Err(error) => panic!("{error}"),
    };
    assert_eq!(connection.format().sample_rate, 48_000);
    let ports = tonebench_audio::ports().unwrap();
    assert!(!ports.inputs.iter().any(|port| port.physical));

    let size = Arc::new(AtomicUsize::new(0));
    let mut stream = connection.start(Box::new({
        let size = Arc::clone(&size);
        move |left, _| size.store(left.len(), SeqCst)
    }));
    for frames in [64, 2048, 128, 1024, 256] {
        set("clock.force-quantum", frames);
        wait_until("new size", || size.load(SeqCst) == frames as usize);
        assert_eq!(stream.stats().format.buffer_size, frames);
        assert_eq!(stream.poll_event(), None);
    }

    set("clock.force-rate", 44_100);
    assert_eq!(next_event(&mut stream), Event::SampleRateChanged(44_100));
    assert_eq!(stream.poll_event(), None);
    // A new connection must learn the new rate straight away.
    let second = Connection::open(&Config {
        client_name: "tonebench-second".to_owned(),
        input: None,
        output: None,
    });
    assert_eq!(second.ok().unwrap().format().sample_rate, 44_100);

    let killed = Command::new("kill").arg(server_pid).status();
    assert!(killed.unwrap().success());
    assert_eq!(next_event(&mut stream), Event::ServerShutdown);
    assert_eq!(stream.poll_event(), None);
    assert_eq!(stream.stats().format.sample_rate, 44_100);
    // The callback may hold large models, so it must survive to be reused.
    let callback = stream.stop().unwrap();
    assert_eq!(Arc::strong_count(&size), 2);
    drop(callback);
    assert_eq!(Arc::strong_count(&size), 1);
}

fn next_event(stream: &mut Stream) -> Event {
    let mut event = None;
    wait_until("event", || {
        event = stream.poll_event();
        event.is_some()
    });
    event.unwrap()
}
