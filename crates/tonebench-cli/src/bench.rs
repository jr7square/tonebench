//! Measures how much of the available time processing takes.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use anyhow::Result;
use tonebench_dsp::effects;

use crate::open_preset;

const RATE: f32 = 48_000.0;
const BUFFER: usize = 64;

/// Prints the load of every built-in effect at its default settings, and of a
/// preset if there is one.
pub fn run(preset: Option<&Path>, seconds: f32) -> Result<()> {
    // Opened first so that mistakes show up before the wait.
    let rig = preset.map(|path| open_preset(path, RATE, BUFFER));
    let rig = rig.transpose()?;
    if cfg!(debug_assertions) {
        eprintln!("warning: this is a debug build; use --release for real numbers");
    }
    println!(
        "Share of each {BUFFER}-sample buffer's {:.2} ms at {} kHz",
        budget().as_secs_f32() * 1000.0,
        RATE / 1000.0
    );
    println!("{:<20} {:>9} {:>9} {:>9}", "", "average", "99%", "worst");
    let input = noise((seconds * RATE) as usize);
    for effect in effects() {
        let mut instance = (effect.create)(RATE);
        instance.reset();
        let times = measure(&input, |left, right| instance.process(left, right));
        report(effect.id, times);
    }
    if let (Some(path), Some(mut processor)) = (preset, rig) {
        let name = path.file_stem().unwrap_or(path.as_os_str());
        let times = measure(&input, |left, right| processor.process(left, right));
        report(&format!("preset {}", name.display()), times);
    }
    Ok(())
}

fn budget() -> Duration {
    Duration::from_secs_f32(BUFFER as f32 / RATE)
}

fn measure(input: &[f32], mut process: impl FnMut(&mut [f32], &mut [f32])) -> Vec<Duration> {
    let (buffers, _) = input.as_chunks::<BUFFER>();
    (buffers.iter())
        .map(|buffer| {
            let (mut left, mut right) = (*buffer, *buffer);
            let start = Instant::now();
            process(&mut left, &mut right);
            let time = start.elapsed();
            std::hint::black_box((left, right));
            time
        })
        .collect()
}

fn report(name: &str, mut times: Vec<Duration>) {
    times.sort_unstable();
    let percent = |time: Duration| 100.0 * time.as_secs_f64() / budget().as_secs_f64();
    let total: Duration = times.iter().sum();
    let average = total.as_secs_f64() / times.len() as f64;
    println!(
        "{name:<20} {:>8.2}% {:>8.2}% {:>8.2}%",
        percent(Duration::from_secs_f64(average)),
        percent(times[times.len() * 99 / 100]),
        percent(times[times.len() - 1]),
    );
}

/// White noise at a normal playing level.
fn noise(samples: usize) -> Vec<f32> {
    let mut seed = 1_u32;
    let next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((seed >> 16) as f32 / 32_768.0 - 1.0) * 0.25
    };
    std::iter::repeat_with(next).take(samples).collect()
}
