//! Passes the instrument's signal to the UI without locks.
//!
//! The audio thread overwrites a ring of samples and never waits. The ring is
//! twice as long as what a reader may take, so a reader can only be overtaken
//! if it stalls for the time of the other half; it then notices.

use std::sync::{
    Arc,
    atomic::{AtomicU32, AtomicUsize, Ordering},
};

/// How much is kept for a reader that is late.
const KEPT_SECONDS: f32 = 0.2;

struct Ring {
    samples: Box<[AtomicU32]>,
    /// Samples written since the start, wrapping around.
    written: AtomicUsize,
}

impl Ring {
    fn mask(&self) -> usize {
        self.samples.len() - 1
    }
}

pub(crate) struct TapWriter(Arc<Ring>);

pub(crate) struct TapReader {
    ring: Arc<Ring>,
    read: usize,
}

pub(crate) fn tap(sample_rate: f32) -> (TapWriter, TapReader) {
    let kept = ((sample_rate * KEPT_SECONDS) as usize).next_power_of_two();
    let ring = Arc::new(Ring {
        samples: (0..2 * kept).map(|_| AtomicU32::new(0)).collect(),
        written: AtomicUsize::new(0),
    });
    (TapWriter(Arc::clone(&ring)), TapReader { ring, read: 0 })
}

impl TapWriter {
    /// Adds the average of both channels.
    pub fn write(&mut self, left: &[f32], right: &[f32]) {
        let ring = &*self.0;
        let mut at = ring.written.load(Ordering::Relaxed);
        for (l, r) in left.iter().zip(right) {
            let mono = 0.5 * (l + r);
            ring.samples[at & ring.mask()].store(mono.to_bits(), Ordering::Relaxed);
            at = at.wrapping_add(1);
        }
        ring.written.store(at, Ordering::Release);
    }
}

impl TapReader {
    /// Appends what was written since the last call, or its latest part.
    pub fn read(&mut self, into: &mut Vec<f32>) {
        let ring = &*self.ring;
        let kept = ring.samples.len() / 2;
        let written = ring.written.load(Ordering::Acquire);
        let count = written.wrapping_sub(self.read).min(kept);
        let start = written.wrapping_sub(count);
        let old_len = into.len();
        into.extend((0..count).map(|i| {
            let sample = &ring.samples[start.wrapping_add(i) & ring.mask()];
            f32::from_bits(sample.load(Ordering::Relaxed))
        }));
        self.read = written;
        let since = ring.written.load(Ordering::Acquire).wrapping_sub(written);
        if since > kept / 2 {
            into.truncate(old_len);
        }
    }
}
