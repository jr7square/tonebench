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
/// preset if there is one. First with the same on both sides, where many effects save
/// half of the work, and then with different sides, which takes longest.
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
    println!(
        "{:<20} {:^29}   {:^29}",
        "", "same sides", "different sides"
    );
    let columns = format!("{:>9} {:>9} {:>9}", "average", "99%", "worst");
    println!("{:<20} {columns}   {columns}", "");
    let [left, right] = [1, 2].map(|seed| noise(seed, (seconds * RATE) as usize));
    let inputs = [[&left[..], &left], [&left, &right]];
    for effect in effects() {
        let mut instance = (effect.create)(RATE);
        let times = inputs.map(|input| {
            instance.reset();
            measure(input, |left, right| instance.process(left, right))
        });
        report(effect.id, times);
    }
    if let (Some(path), Some(mut processor)) = (preset, rig) {
        let name = path.file_stem().unwrap_or(path.as_os_str());
        let times =
            inputs.map(|input| measure(input, |left, right| processor.process(left, right)));
        report(&format!("preset {}", name.display()), times);
    }
    Ok(())
}

fn budget() -> Duration {
    Duration::from_secs_f32(BUFFER as f32 / RATE)
}

fn measure(
    [left, right]: [&[f32]; 2],
    mut process: impl FnMut(&mut [f32], &mut [f32]),
) -> Vec<Duration> {
    let buffers = left.as_chunks::<BUFFER>().0.iter();
    buffers
        .zip(right.as_chunks::<BUFFER>().0)
        .map(|(left, right)| {
            let (mut left, mut right) = (*left, *right);
            let start = Instant::now();
            process(&mut left, &mut right);
            let time = start.elapsed();
            std::hint::black_box((left, right));
            time
        })
        .collect()
}

fn report(name: &str, times: [Vec<Duration>; 2]) {
    let [same, different] = times.map(|mut times| {
        times.sort_unstable();
        let percent = |time: Duration| 100.0 * time.as_secs_f64() / budget().as_secs_f64();
        let average = times.iter().copied().map(percent).sum::<f64>() / times.len() as f64;
        let [most, worst] = [times.len() * 99 / 100, times.len() - 1].map(|n| percent(times[n]));
        format!("{average:>8.2}% {most:>8.2}% {worst:>8.2}%")
    });
    println!("{name:<20} {same}   {different}");
}

/// White noise at a normal playing level.
fn noise(mut seed: u32, samples: usize) -> Vec<f32> {
    let next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((seed >> 16) as f32 / 32_768.0 - 1.0) * 0.25
    };
    std::iter::repeat_with(next).take(samples).collect()
}
