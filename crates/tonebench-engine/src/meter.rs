//! Levels passed from the audio thread to the UI without locks.
//!
//! Peaks accumulate in an atomic maximum that reading resets, so none is lost
//! however rarely the UI looks. This works on the bits of the numbers because
//! non-negative floats sort like integers.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

/// Averaging time of the RMS meters.
const RMS_SECONDS: f32 = 0.3;
/// Just under the largest positive 16-bit sample.
const CLIP: f32 = 0.9999;

/// Input and output levels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Levels {
    /// The signal entering the first block, after input gain. `clipped` means
    /// the signal had already reached full scale before that gain.
    pub input: Level,
    /// The final output. `clipped` means it reached full scale before the
    /// safety stage.
    pub output: Level,
}

/// Linear stereo levels; one is full scale.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Level {
    /// Highest sample of each channel since the last reading.
    pub peak: [f32; 2],
    /// RMS of each channel over about 300 ms.
    pub rms: [f32; 2],
    /// Whether full scale was reached since the last reading.
    pub clipped: bool,
}

#[derive(Default)]
pub(crate) struct Meters {
    pub input: Meter,
    pub output: Meter,
}

#[derive(Default)]
pub(crate) struct Meter {
    peak: [AtomicU32; 2],
    rms: [AtomicU32; 2],
    clipped: AtomicBool,
}

impl Meter {
    pub fn take(&self) -> Level {
        Level {
            peak: [take_peak(&self.peak[0]), take_peak(&self.peak[1])],
            rms: [0, 1].map(|i| f32::from_bits(self.rms[i].load(Relaxed))),
            clipped: self.clipped.swap(false, Relaxed),
        }
    }

    pub fn note_clipping(&self, left: &[f32], right: &[f32]) {
        if peak(left).max(peak(right)) >= CLIP {
            self.clipped.store(true, Relaxed);
        }
    }
}

/// Audio-thread state behind one [`Meter`].
pub(crate) struct Follower {
    mean_square: [f32; 2],
    rate: f32,
}

impl Follower {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            mean_square: [0.0; 2],
            rate: 1.0 - (-1.0 / (sample_rate * RMS_SECONDS)).exp(),
        }
    }

    /// Reports a buffer and returns its peak over both channels.
    pub fn measure(&mut self, meter: &Meter, left: &[f32], right: &[f32]) -> f32 {
        let mut highest = 0.0_f32;
        for (i, channel) in [left, right].into_iter().enumerate() {
            let mean = &mut self.mean_square[i];
            for x in channel {
                *mean += (x * x - *mean) * self.rate;
            }
            // Below -120 dB, before the average decays into slow denormals.
            if *mean < 1e-12 {
                *mean = 0.0;
            }
            meter.rms[i].store(mean.sqrt().to_bits(), Relaxed);
            let peak = peak(channel);
            raise_peak(&meter.peak[i], peak);
            highest = highest.max(peak);
        }
        highest
    }
}

pub(crate) fn peak(channel: &[f32]) -> f32 {
    channel.iter().fold(0.0, |peak, x| peak.max(x.abs()))
}

pub(crate) fn raise_peak(shared: &AtomicU32, peak: f32) {
    shared.fetch_max(peak.to_bits(), Relaxed);
}

pub(crate) fn take_peak(shared: &AtomicU32) -> f32 {
    f32::from_bits(shared.swap(0, Relaxed))
}
