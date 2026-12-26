//! Behaviour against a running audio server. Skipped if there is none, unless
//! `TONEBENCH_REQUIRE_AUDIO` is set.
//!
//! These tests only connect their own clients to each other.

#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, sync_channel};
use std::thread::{ThreadId, sleep};
use std::time::Duration;

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use tonebench_audio::{Callback, Config, Connection, Error, Event, Stream};

// Aborts the test if the closure given to `assert_no_alloc` allocates or frees.
#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

/// A client whose name no other test or program uses.
fn config(input: Option<&str>) -> Config {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let count = COUNT.fetch_add(1, SeqCst);
    Config {
        client_name: format!("tonebench-test-{}-{count}", std::process::id()),
        input: input.map(str::to_owned),
        ..Config::default()
    }
}

/// Opens an unconnected client, or returns `None` if there is no server.
fn try_open() -> Option<(String, Connection)> {
    let config = config(None);
    match Connection::open(&config) {
        Ok(connection) => Some((config.client_name, connection)),
        Err(Error::ServerUnavailable(reason)) => {
            let required = std::env::var_os("TONEBENCH_REQUIRE_AUDIO").is_some();
            assert!(!required, "no audio server: {reason}");
            eprintln!("skipped: {reason}");
            None
        }
        Err(error) => panic!("{error}"),
    }
}

/// Connects a client that sends everything it hears to the test.
fn record(port: &str) -> (Stream, Receiver<f32>) {
    let connection = Connection::open(&config(Some(port))).unwrap();
    let (sender, receiver) = sync_channel(1 << 20);
    let callback: Callback = Box::new(move |left, _| {
        left.iter().for_each(|x| sender.try_send(*x).unwrap());
    });
    (connection.start(callback), receiver)
}

/// Counts up by one per sample, exactly representable for minutes.
fn counter() -> Callback {
    let mut count = 0.0;
    Box::new(move |left, right| {
        for (l, r) in left.iter_mut().zip(right) {
            count += 1.0;
            (*l, *r) = (count, 0.0);
        }
    })
}

fn assert_clean(stream: &mut Stream) {
    assert_eq!(stream.poll_event(), None);
    assert_eq!(stream.stats().xruns, 0);
}

#[test]
fn passes_every_sample_through_exactly() {
    let Some((source_name, source)) = try_open() else {
        return;
    };
    let source_port = format!("{source_name}:out_left");
    let through_config = config(Some(&source_port));
    let through = Connection::open(&through_config).unwrap();
    let port = |name| format!("{}:{name}", through_config.client_name);
    let (left_recorder, left) = record(&port("out_left"));
    let (right_recorder, right) = record(&port("out_right"));

    // Tells the channels apart; both must have received the input.
    let mut through = through.start(Box::new(|_, right| {
        right.iter_mut().for_each(|x| *x = -*x);
    }));
    let source = source.start(counter());

    for (channel, sign) in [(left, 1.0), (right, -1.0)] {
        let mut heard = channel.iter().skip_while(|x| *x == 0.0);
        let first = heard.next().unwrap() * sign;
        for offset in 1_u16..48_000 {
            assert_eq!(heard.next().unwrap() * sign, first + f32::from(offset));
        }
    }
    assert_clean(&mut through);
    drop((source, left_recorder, right_recorder));
}

#[test]
fn never_connects_or_lists_its_own_ports() {
    let Some((name, connection)) = try_open() else {
        return;
    };
    let is_ours = |port: &tonebench_audio::Port| port.device == name;
    let stream = connection.start(Box::new(|_, _| {}));
    let ports = tonebench_audio::ports().unwrap();
    assert_eq!(ports.inputs.iter().filter(|p| is_ours(p)).count(), 2);
    assert_eq!(ports.outputs.iter().filter(|p| is_ours(p)).count(), 1);
    let ports = stream.ports();
    assert!(!ports.inputs.iter().chain(&ports.outputs).any(is_ours));
    drop(stream);

    let own_output = Config {
        input: Some(format!("{name}:out_left")),
        client_name: name,
        ..Config::default()
    };
    let result = Connection::open(&own_output).err();
    assert!(matches!(result, Some(Error::Feedback(_))), "{result:?}");
}

#[test]
fn refuses_bad_choices() {
    if try_open().is_none() {
        return;
    }
    let mut choice = config(Some("no such device:capture_1"));
    let result = Connection::open(&choice).err();
    assert!(
        matches!(result, Some(Error::PortUnavailable(_))),
        "{result:?}"
    );

    // Refused before anything is looked up, so no real device is involved.
    choice.input = Some("Interface:monitor_FL".to_owned());
    choice.output = Some(["Interface:playback_FL", "Interface:playback_FR"].map(str::to_owned));
    let result = Connection::open(&choice).err();
    assert!(matches!(result, Some(Error::Feedback(_))), "{result:?}");
}

#[test]
fn adds_the_latency_of_both_sides() {
    if try_open().is_none() {
        return;
    }
    // Stands in for an interface with 100 samples of latency each way.
    let name = config(None).client_name;
    let options = jack::ClientOptions::NO_START_SERVER;
    let (device, _) = jack::Client::new(&name, options).unwrap();
    let capture = device.register_port("capture_1", jack::AudioOut::default());
    let playback = ["playback_1", "playback_2"]
        .map(|port| device.register_port(port, jack::AudioIn::default()));
    let (capture, playback) = (capture.unwrap(), playback.map(Result::unwrap));
    let (started, first_buffer) = sync_channel(1);
    let process = jack::contrib::ClosureProcessHandler::new(move |_: &_, _: &_| {
        let _ = started.try_send(());
        jack::Control::Continue
    });
    let device = device.activate_async((), process).unwrap();
    // Before that, older versions of PipeWire take samples for whole buffers.
    first_buffer.recv_timeout(Duration::from_secs(5)).unwrap();
    let range = |port: &jack::Port<_>, mode| port.set_latency_range(mode, (100, 100));
    range(&capture.clone_unowned(), jack::LatencyType::Capture).unwrap();
    for port in &playback {
        range(&port.clone_unowned(), jack::LatencyType::Playback).unwrap();
    }

    let choice = Config {
        output: Some(["playback_1", "playback_2"].map(|port| format!("{name}:{port}"))),
        ..config(Some(&format!("{name}:capture_1")))
    };
    let connection = Connection::open(&choice).unwrap();
    let rate = f64::from(connection.format().sample_rate);
    let stream = connection.start(Box::new(|_, _| {}));
    for port in [capture.clone_unowned()]
        .iter()
        .chain(&playback.each_ref().map(|p| p.clone_unowned()))
    {
        assert_eq!(port.connected_count(), Ok(1));
    }
    sleep(Duration::from_millis(300));
    let latency = stream.stats().latency.as_secs_f64() * rate;
    assert!((latency - 200.0).abs() < 1.0, "{latency}");
    drop(device);
}

#[test]
fn left_and_right_reach_the_chosen_ports() {
    if try_open().is_none() {
        return;
    }
    let name = config(None).client_name;
    let (device, _) = jack::Client::new(&name, jack::ClientOptions::NO_START_SERVER).unwrap();
    let ports = ["playback_1", "playback_2"].map(|port| {
        device
            .register_port(port, jack::AudioIn::default())
            .unwrap()
    });
    let _device = device.activate_async((), ()).unwrap();
    let choice = Config {
        output: Some(["playback_1", "playback_2"].map(|port| format!("{name}:{port}"))),
        ..config(None)
    };
    let _connection = Connection::open(&choice).unwrap();
    for (port, ours) in ports.iter().zip(["out_left", "out_right"]) {
        let source = format!("{}:{ours}", choice.client_name);
        assert_eq!(port.is_connected_to(&source), Ok(true), "{ours}");
    }
}

/// Reports the thread it is freed on.
struct Canary(std::sync::mpsc::Sender<ThreadId>);

impl Drop for Canary {
    fn drop(&mut self) {
        self.0.send(std::thread::current().id()).unwrap();
    }
}

#[test]
fn stops_cleanly_and_gives_the_callback_back() {
    let Some((name, connection)) = try_open() else {
        return;
    };
    let calls = Arc::new(AtomicUsize::new(0));
    let (freed, freed_on) = std::sync::mpsc::channel();
    let callback: Callback = Box::new({
        let (calls, canary) = (Arc::clone(&calls), Canary(freed));
        move |_, _| {
            let _ = &canary;
            calls.fetch_add(1, SeqCst);
        }
    });
    let run = || sleep(Duration::from_millis(300));

    let stream = connection.start(callback);
    run();
    let callback = stream.stop().unwrap();
    let stopped_at = calls.load(SeqCst);
    assert!(stopped_at > 0);
    let ports = tonebench_audio::ports().unwrap();
    assert!(!ports.inputs.iter().any(|port| port.device == name));
    run();
    assert_eq!(calls.load(SeqCst), stopped_at);
    assert!(freed_on.try_recv().is_err());

    // The same callback carries on in another stream, and is freed here.
    let stream = Connection::open(&config(None)).unwrap().start(callback);
    run();
    drop(stream);
    assert!(calls.load(SeqCst) > stopped_at);
    assert_eq!(freed_on.try_recv(), Ok(std::thread::current().id()));
}

#[test]
fn reports_a_panicking_callback_once() {
    let Some((_, connection)) = try_open() else {
        return;
    };
    let callback: Callback = Box::new(|_, _| panic!("this panic is part of the test"));
    let mut stream = connection.start(callback);
    sleep(Duration::from_millis(300));
    assert_eq!(stream.poll_event(), Some(Event::CallbackPanicked));
    assert_eq!(stream.poll_event(), None);
    assert!(stream.stop().is_none());
}

fn run_engine(duration: Duration) {
    let Some((source_name, source)) = try_open() else {
        return;
    };
    let through_config = config(Some(&format!("{source_name}:out_left")));
    let through = Connection::open(&through_config).unwrap();
    let rate = through.format().sample_rate;
    let (mut controller, mut processor) = tonebench_engine::engine(rate as f32, 512);
    for effect in ["gain", "eq", "eq", "gain"] {
        controller.insert(effect, usize::MAX).unwrap();
    }
    let samples = Arc::new(AtomicUsize::new(0));
    let mut stream = through.start(Box::new({
        let samples = Arc::clone(&samples);
        move |left, right| {
            assert_no_alloc(|| processor.process(left, right));
            // The chain is flat, so silence would mean it is not running.
            if left.iter().chain(right.iter()).any(|x| x.abs() > 0.1) {
                samples.fetch_add(left.len(), SeqCst);
            }
        }
    }));
    let mut time = 0_u32;
    let source = source.start(Box::new(move |left, _| {
        for x in left {
            *x = 0.5 * (time as f32 / rate as f32 * 100.0 * std::f32::consts::TAU).sin();
            time = (time + 1) % rate;
        }
    }));
    sleep(Duration::from_millis(500));
    let start = samples.load(SeqCst);
    sleep(duration);
    let played = samples.load(SeqCst) - start;
    let stats = stream.stats();
    println!("{played} samples in {duration:?}, {stats:?}");
    assert_clean(&mut stream);
    let expected = duration.as_secs_f32() * rate as f32;
    assert!((played as f32 / expected - 1.0).abs() < 0.1);
    assert!(stats.load > 0.0 && stats.load < 1.0);
    drop(source);
}

#[test]
fn engine_runs_without_dropouts() {
    run_engine(Duration::from_secs(2));
}

#[test]
#[ignore = "takes 30 seconds"]
fn engine_runs_for_long_without_dropouts() {
    run_engine(Duration::from_secs(30));
}
