//! Neural Amp Modeler captures and cabinet impulse responses.
//!
//! [`EFFECTS`] describes the two effects. Their `create` functions give a
//! pass-through; [`load_nam`] and [`load_cab`] build the real thing from a file.
//! Loading reads, parses and allocates, so call it on a worker thread and hand
//! the result to the audio thread.

mod about;
mod cab;
mod convnet;
mod convolver;
mod nam;
mod network;
mod resample;
mod speaker;
mod tone;
mod wav;

use std::{fs::File, io::Read, path::Path};

pub use about::{About, about_nam};
pub use cab::load_cab;
pub use nam::load_nam;
pub use speaker::is_full_rig;
use tonebench_dsp::{Descriptor, Effect};

/// The effects in this crate.
pub static EFFECTS: [Descriptor; 2] = [nam::DESCRIPTOR, cab::DESCRIPTOR];

/// Why a file could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The file could not be read.
    #[error("could not read the file: {0}")]
    Io(#[from] std::io::Error),
    /// The file is larger than any sensible capture.
    #[error("the file is larger than {} MB", MAX_FILE >> 20)]
    TooLarge,
    /// The capture is malformed or uses something this version cannot play.
    #[error("could not load the capture: {0}")]
    Nam(#[from] nam_rs::Error),
    /// The impulse response is not a readable WAV file.
    #[error("could not read the WAV file: {0}")]
    Wav(#[from] hound::Error),
    /// The file is readable, but its contents make no sense.
    #[error("{0}")]
    Invalid(&'static str),
    /// A sample rate outside 8 to 192 kHz.
    #[error("unsupported sample rate: {0} Hz")]
    SampleRate(f64),
}

const MAX_FILE: u64 = 64 << 20;

fn read_file(path: &Path) -> Result<Vec<u8>, Error> {
    // Checked before opening, because opening a pipe can block for ever.
    if !std::fs::metadata(path)?.is_file() {
        return Err(Error::Invalid("not a regular file"));
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_FILE + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(Error::TooLarge);
    }
    Ok(bytes)
}

fn check_rate(rate: f64) -> Result<u32, Error> {
    if (8_000.0..=192_000.0).contains(&rate) {
        Ok(rate.round() as u32)
    } else {
        Err(Error::SampleRate(rate))
    }
}

/// Dot product of equally long slices, in a fixed order of operations so that
/// results never depend on how a buffer was split.
#[inline]
fn dot(a: &[f32], b: &[f32]) -> f32 {
    const LANES: usize = 16;
    let mut sums = [0.0_f32; LANES];
    let (a_blocks, a_rest) = a.as_chunks::<LANES>();
    let (b_blocks, b_rest) = b.as_chunks::<LANES>();
    for (a, b) in a_blocks.iter().zip(b_blocks) {
        for ((sum, a), b) in sums.iter_mut().zip(a).zip(b) {
            *sum += a * b;
        }
    }
    let rest: f32 = a_rest.iter().zip(b_rest).map(|(a, b)| a * b).sum();
    sums.iter().sum::<f32>() + rest
}

/// Stands in for an effect whose file has not been loaded.
struct PassThrough;

impl Effect for PassThrough {
    fn set_param(&mut self, _index: usize, _value: f32) {}
    fn reset(&mut self) {}
    fn process(&mut self, _left: &mut [f32], _right: &mut [f32]) {}
}
