//! Command-line tools for Tonebench.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use tonebench_dsp::effects;
use tonebench_engine::{Preset, engine};

const BLOCK: usize = 256;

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
    }
    Ok(())
}

fn parse_tail(text: &str) -> Result<f32, String> {
    match text.parse() {
        Ok(seconds) if (0.0..=600.0).contains(&seconds) => Ok(seconds),
        _ => Err("expected 0 to 600 seconds".to_owned()),
    }
}

fn list() {
    for effect in effects() {
        println!("{} ({})", effect.id, effect.name);
        for p in effect.params {
            println!(
                "  {:<10} {} to {} {} (default {})",
                p.id, p.min, p.max, p.unit, p.default
            );
        }
    }
}

fn render(preset: &Path, input: &Path, output: &Path, tail: f32) -> Result<()> {
    let text = std::fs::read_to_string(preset)
        .with_context(|| format!("cannot read {}", preset.display()))?;
    let preset = Preset::from_toml(&text)?;
    let (mut left, mut right, sample_rate) =
        read_wav(input).with_context(|| format!("cannot read {}", input.display()))?;
    let length = left.len() + (tail * sample_rate as f32) as usize;
    left.resize(length, 0.0);
    right.resize(length, 0.0);

    let (mut controller, mut processor) = engine(sample_rate as f32, BLOCK);
    controller.load(&preset)?;
    processor.settle();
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
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let scale = 1.0 / (1_i64 << (spec.bits_per_sample - 1)) as f32;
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
