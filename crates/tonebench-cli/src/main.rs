//! Command-line tools for Tonebench.

mod bench;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use tonebench_dsp::{Descriptor, effects};
use tonebench_engine::{FileKind, Preset, Processor, SPLIT, engine_with_files};

const BLOCK: usize = 256;
/// Sample rates that can be rendered. Captures only work up to 192 kHz.
const RATES: std::ops::RangeInclusive<u32> = 8_000..=768_000;

/// Effects that are loaded from files.
static FILE_KINDS: &[FileKind] = &[
    FileKind {
        descriptor: &tonebench_captures::EFFECTS[0],
        rings_out: false,
        load: |path, rate| Ok(tonebench_captures::load_nam(path, rate)?),
    },
    FileKind {
        descriptor: &tonebench_captures::EFFECTS[1],
        rings_out: false,
        load: |path, rate| Ok(tonebench_captures::load_cab(path, rate)?),
    },
];

#[derive(Parser)]
#[command(version, about = "Guitar effects from the command line")]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List effects and their parameters
    List,
    /// Process a WAV file through a preset
    Render {
        /// Preset file
        #[arg(short, long)]
        preset: PathBuf,
        /// Mono or stereo WAV to read
        #[arg(short, long)]
        input: PathBuf,
        /// Stereo 32-bit float WAV to write; an existing file is replaced
        #[arg(short, long)]
        output: PathBuf,
        /// Seconds to keep processing after the input ends
        #[arg(long, default_value_t = 0.0, value_parser = parse_tail)]
        tail: f32,
    },
    /// Measure how much processing time each effect needs
    Bench {
        /// Also measure this preset
        #[arg(short, long)]
        preset: Option<PathBuf>,
        /// Seconds of audio to process with each
        #[arg(long, default_value_t = 5.0, value_parser = parse_bench)]
        seconds: f32,
    },
}

fn main() -> Result<()> {
    match Args::parse().command {
        Command::List => list(),
        Command::Render {
            preset,
            input,
            output,
            tail,
        } => render(&preset, &input, &output, tail)?,
        Command::Bench { preset, seconds } => bench::run(preset.as_deref(), seconds)?,
    }
    Ok(())
}

fn parse_tail(text: &str) -> Result<f32, String> {
    parse_seconds(text, 0.0)
}

fn parse_bench(text: &str) -> Result<f32, String> {
    parse_seconds(text, 0.1)
}

fn parse_seconds(text: &str, min: f32) -> Result<f32, String> {
    match text.parse() {
        Ok(seconds) if (min..=600.0).contains(&seconds) => Ok(seconds),
        _ => Err(format!("expected {min} to 600 seconds")),
    }
}

fn list() {
    for effect in effects() {
        println!("{} ({})", effect.id, effect.name);
        list_params(effect);
    }
    println!(
        "{} ({}, holds effects in lanes a and b)",
        SPLIT.id, SPLIT.name
    );
    list_params(&SPLIT);
    for kind in FILE_KINDS {
        let effect = kind.descriptor;
        println!("{} ({}, needs a file)", effect.id, effect.name);
        list_params(effect);
    }
}

fn list_params(effect: &Descriptor) {
    for p in effect.params {
        println!(
            "  {:<10} {} to {} {} (default {})",
            p.id, p.min, p.max, p.unit, p.default
        );
    }
}

/// Prepares a preset for playing, with warnings for files it cannot use.
fn open_preset(path: &Path, sample_rate: f32, max_block: usize) -> Result<Processor> {
    let preset = Preset::read(path).with_context(|| format!("cannot use {}", path.display()))?;
    let (mut controller, mut processor) = engine_with_files(sample_rate, max_block, FILE_KINDS);
    controller.load(&preset)?;
    controller.wait_for_files()?;
    for (number, block) in (1..).zip(controller.blocks()) {
        let id = block.effect().id;
        match block.file() {
            Some(file) if file.status().is_problem() => eprintln!(
                "warning: block {number} ({id}): {}: {}",
                file.path().display(),
                file.status()
            ),
            None if block.takes_file() => {
                eprintln!("warning: block {number} ({id}) has no file");
            }
            _ => {}
        }
    }
    processor.settle();
    Ok(processor)
}

fn render(preset: &Path, input: &Path, output: &Path, tail: f32) -> Result<()> {
    let (mut left, mut right, sample_rate) =
        read_wav(input).with_context(|| format!("cannot read {}", input.display()))?;
    let length = left.len() + (tail * sample_rate as f32) as usize;
    left.resize(length, 0.0);
    right.resize(length, 0.0);

    let mut processor = open_preset(preset, sample_rate as f32, BLOCK)?;
    // The file can hold more than full scale, so leave levels to the player.
    processor.set_safety(false);
    processor.process(&mut left, &mut right);

    let spec = hound::WavSpec {
        channels: 2,
        sample_rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(output, spec)
        .with_context(|| format!("cannot write {}", output.display()))?;
    for (l, r) in left.iter().zip(&right) {
        writer.write_sample(*l)?;
        writer.write_sample(*r)?;
    }
    writer.finalize()?;
    Ok(())
}

fn read_wav(path: &Path) -> Result<(Vec<f32>, Vec<f32>, u32)> {
    let mut reader = hound::WavReader::open(path)?;
    let spec = reader.spec();
    ensure!(
        matches!(spec.channels, 1 | 2),
        "expected mono or stereo, found {} channels",
        spec.channels
    );
    ensure!(
        RATES.contains(&spec.sample_rate),
        "unsupported sample rate: {} Hz",
        spec.sample_rate
    );
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let scale = 0.5_f32.powi(i32::from(spec.bits_per_sample) - 1);
            reader
                .samples::<i32>()
                .map(|s| s.map(|s| s as f32 * scale))
                .collect::<Result<_, _>>()?
        }
    };
    let channels = usize::from(spec.channels);
    let left = samples.iter().step_by(channels).copied().collect();
    let right = samples.iter().skip(channels - 1).step_by(channels);
    Ok((left, right.copied().collect(), spec.sample_rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Damaged headers may be read as something odd, but must never panic.
    #[test]
    fn damaged_wav_files_do_not_crash() {
        let name = format!("tonebench-cli-{}-damaged.wav", std::process::id());
        let path = std::env::temp_dir().join(name);
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 48_000,
            bits_per_sample: 24,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&path, spec).unwrap();
        (0..200).for_each(|n| writer.write_sample(n).unwrap());
        writer.finalize().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(read_wav(&path).is_ok());
        for position in 0..bytes.len().min(80) {
            for value in [0, 1, 2, 7, 0x7f, 0x80, 0xff] {
                let mut damaged = bytes.clone();
                damaged[position] = value;
                std::fs::write(&path, &damaged).unwrap();
                let _ = read_wav(&path);
            }
        }
        std::fs::remove_file(&path).unwrap();
    }
}
