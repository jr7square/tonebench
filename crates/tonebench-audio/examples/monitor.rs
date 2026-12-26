//! Lists audio ports, then prints the health of a stream until interrupted.
//!
//! Nothing is connected unless asked for:
//!
//! ```sh
//! cargo run --release -p tonebench-audio --example monitor
//! cargo run --release -p tonebench-audio --example monitor -- --input ID --output LEFT RIGHT
//! ```
//!
//! `--buffer SAMPLES` asks for a buffer where the devices can choose. With both
//! an input and an output, the input is played straight through. Mind your
//! speakers.

use std::error::Error;
use std::thread::sleep;
use std::time::Duration;

use tonebench_audio::{Config, Connection, Event, Port, ports};

fn main() -> Result<(), Box<dyn Error>> {
    let config = parse(std::env::args().skip(1))?;
    let ports = ports()?;
    let (input, output) = (ports.default_input(), ports.default_output());
    println!("Inputs (* suggested)");
    for port in &ports.inputs {
        print(port, input == Some(port));
    }
    println!("\nOutputs (* suggested)");
    for port in &ports.outputs {
        print(port, output.is_some_and(|pair| pair.contains(&port)));
    }

    let nothing = config.input.is_none() && config.output.is_none();
    if nothing && !cfg!(target_os = "linux") {
        return Ok(());
    }
    let connection = Connection::open(&config)?;
    println!("\nOpened at {:?}", connection.format());
    let mut stream = connection.start(Box::new(|_, _| {}));
    loop {
        sleep(Duration::from_secs(1));
        while let Some(event) = stream.poll_event() {
            println!("{event:?}");
            if event == Event::ServerShutdown {
                return Ok(());
            }
        }
        let stats = stream.stats();
        println!(
            "{} Hz, {} samples, latency {:.1} ms, load {:.1}%, {} xruns{}",
            stats.format.sample_rate,
            stats.format.buffer_size,
            stats.latency.as_secs_f64() * 1000.0,
            stats.load * 100.0,
            stats.xruns,
            if stats.heard { "" } else { ", nothing heard" }
        );
    }
}

fn print(port: &Port, suggested: bool) {
    let mark = if suggested { '*' } else { ' ' };
    let kind = if port.physical { "" } else { " (software)" };
    println!("{mark} {port}{kind}\n    {}", port.id);
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Config, String> {
    let mut config = Config {
        client_name: "tonebench-monitor".to_owned(),
        ..Config::default()
    };
    while let Some(arg) = args.next() {
        let mut id = || args.next().ok_or(format!("{arg} needs a port ID"));
        match arg.as_str() {
            "--input" => config.input = Some(id()?),
            "--output" => config.output = Some([id()?, id()?]),
            "--buffer" => {
                let samples = args.next().and_then(|text| text.parse().ok());
                config.buffer_size = Some(samples.ok_or("--buffer needs a number")?);
            }
            _ => return Err(format!("unknown argument {arg}")),
        }
    }
    Ok(config)
}
