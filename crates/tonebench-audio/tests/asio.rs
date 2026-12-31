//! ASIO with the sample driver of Steinberg's SDK, which has 16 inputs and outputs
//! but no hardware. Its first input is a sine wave.
//!
//! Skipped where it is not installed, unless `TONEBENCH_REQUIRE_ASIO` is set. Other
//! drivers are listed but never opened.

#![cfg(all(windows, feature = "asio"))]
#![allow(clippy::unwrap_used)]

use std::sync::mpsc::channel;
use std::thread::sleep;
use std::time::Duration;

use tonebench_audio::{Config, Connection, Error, Port, Ports, ports};

fn sample_driver() -> Option<(Ports, Vec<Port>, Vec<Port>)> {
    let all = ports().unwrap_or_default();
    let ours = |ports: &[Port]| -> Vec<Port> {
        let ours = |port: &&Port| port.is_asio() && port.device.contains("ASIO Sample");
        ports.iter().filter(ours).cloned().collect()
    };
    let (inputs, outputs) = (ours(&all.inputs), ours(&all.outputs));
    if inputs.is_empty() || outputs.is_empty() {
        let required = std::env::var_os("TONEBENCH_REQUIRE_ASIO").is_some();
        assert!(!required, "the sample driver is not installed: {all:?}");
        eprintln!("skipped: the sample driver is not installed");
        return None;
    }
    Some((all, inputs, outputs))
}

// One test, as only one driver can be open at a time.
#[test]
fn plays_through_a_driver() {
    let Some((all, inputs, outputs)) = sample_driver() else {
        return;
    };
    assert_eq!((inputs.len(), outputs.len()), (16, 16), "{all:?}");
    let config = Config {
        input: Some(inputs[0].id.clone()),
        output: Some([outputs[0].id.clone(), outputs[1].id.clone()]),
        // It can only do 256.
        buffer_size: Some(64),
        ..Config::default()
    };

    // Twice, because a driver has to be let go to be opened again.
    for _ in 0..2 {
        let connection = Connection::open(&config).unwrap();
        let format = connection.format();
        assert_eq!(format.buffer_size, 256);
        assert!([44_100, 48_000].contains(&format.sample_rate), "{format:?}");
        let (tell, heard) = channel();
        let mut stream = connection.start(Box::new(move |left, right| {
            let _ = tell.send(left.to_vec());
            right.fill(1.0);
        }));
        sleep(Duration::from_secs(1));
        // Known from before, as looking again would stop the driver.
        let listed = ports().unwrap();
        assert_eq!(listed, all);
        sleep(Duration::from_secs(1));
        assert_eq!(stream.poll_event(), None);
        let stats = stream.stats();
        assert!(stats.heard);
        let latency = stats.latency.as_secs_f64() * f64::from(format.sample_rate);
        assert!((256.0..1024.0).contains(&latency), "{latency} samples");
        assert!(stream.stop().is_some());

        let heard: Vec<_> = heard.try_iter().collect();
        assert!(heard.len() > 100, "only {} blocks", heard.len());
        let peak = |block: &Vec<f32>| block.iter().fold(0.0_f32, |peak, x| peak.max(x.abs()));
        // Every block is one turn of the wave, so none may be cut or missing.
        for block in &heard[2..] {
            assert!((0.05..=1.0).contains(&peak(block)), "{}", peak(block));
            let difference = block.iter().zip(&heard[2]).map(|(a, b)| (a - b).abs());
            assert!(difference.fold(0.0, f32::max) < 1e-4);
        }
    }

    // An input alone, for the tuner, and an output alone.
    for (input, output) in [(true, false), (false, true)] {
        let config = Config {
            input: config.input.clone().filter(|_| input),
            output: config.output.clone().filter(|_| output),
            ..Config::default()
        };
        let mut stream = Connection::open(&config)
            .unwrap()
            .start(Box::new(|_, _| {}));
        sleep(Duration::from_millis(300));
        assert_eq!(stream.poll_event(), None);
        assert_eq!(stream.stats().heard, input);
    }

    let open = |input: &str, output: &str| {
        Connection::open(&Config {
            input: Some(input.to_owned()),
            output: Some([output.to_owned(), output.to_owned()]),
            ..Config::default()
        })
        .err()
    };
    let gone = Error::PortUnavailable("asio:Nothing:0".to_owned());
    assert_eq!(open("asio:Nothing:0", "asio:Nothing:0"), Some(gone));
    let channel = format!("{}9", inputs[9].id);
    let gone = Error::PortUnavailable(channel.clone());
    assert_eq!(open(&channel, &outputs[0].id), Some(gone));
    let mixed = open(&inputs[0].id, "{0.0.0}:0");
    assert!(matches!(mixed, Some(Error::Refused(_))), "{mixed:?}");
}
