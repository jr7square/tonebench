//! The audio-thread half of a stream, and what it shares with the other half.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use crate::{Callback, Format};

/// How long a load peak takes to fall to zero.
const LOAD_FALL_SECONDS: f32 = 1.0;

/// Every atomic stands alone, so relaxed ordering is enough.
#[derive(Default)]
pub(crate) struct Shared {
    /// The audio thread only ever tries this lock, so it never waits. It lives
    /// here because JACK cannot hand back what the audio thread owned once the
    /// server has gone away.
    callback: Mutex<Option<Callback>>,
    sample_rate: AtomicU32,
    /// Zero until the server has asked for audio.
    buffer_size: AtomicU32,
    /// Bits of an `f32`.
    load: AtomicU32,
    pub(crate) xruns: AtomicU32,
    pub(crate) panicked: AtomicBool,
    /// Whether the input was ever anything but perfect silence.
    heard: AtomicBool,
}

impl Shared {
    /// Hands the audio thread a callback.
    pub(crate) fn start(&self, callback: Callback) {
        *self.callback.lock().unwrap_or_else(PoisonError::into_inner) = Some(callback);
    }

    /// Takes the callback back, after the block in progress if there is one.
    pub(crate) fn stop(&self) -> Option<Callback> {
        let mut callback = self.callback.lock().unwrap_or_else(PoisonError::into_inner);
        callback.take()
    }

    /// The format of the latest block, if there was one since `forget_format`.
    pub(crate) fn format(&self) -> Option<Format> {
        let buffer_size = self.buffer_size.load(Relaxed);
        (buffer_size > 0).then(|| Format {
            sample_rate: self.sample_rate.load(Relaxed),
            buffer_size,
        })
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn forget_format(&self) {
        self.buffer_size.store(0, Relaxed);
    }

    pub(crate) fn load(&self) -> f32 {
        f32::from_bits(self.load.load(Relaxed))
    }

    pub(crate) fn heard(&self) -> bool {
        self.heard.load(Relaxed)
    }
}

/// Runs the callback on the audio thread, or silence while there is none.
/// Never allocates, waits or frees.
pub(crate) struct Worker(pub(crate) Arc<Shared>);

impl Worker {
    /// Processes one block.
    pub(crate) fn run(&self, sample_rate: u32, input: &[f32], left: &mut [f32], right: &mut [f32]) {
        let start = Instant::now();
        // The slices are empty if the server is shutting down.
        let len = input.len().min(left.len()).min(right.len());
        if len == 0 {
            return;
        }
        let shared = &self.0;
        let (left, right) = (&mut left[..len], &mut right[..len]);
        shared.sample_rate.store(sample_rate, Relaxed);
        shared.buffer_size.store(len as u32, Relaxed);
        if !shared.heard() && input[..len].iter().any(|sample| *sample != 0.0) {
            shared.heard.store(true, Relaxed);
        }

        let panicked = shared.panicked.load(Relaxed);
        let mut slot = shared.callback.try_lock().ok().filter(|_| !panicked);
        let Some(callback) = slot.as_mut().and_then(|slot| slot.as_mut()) else {
            left.fill(0.0);
            right.fill(0.0);
            return;
        };
        left.copy_from_slice(&input[..len]);
        right.copy_from_slice(&input[..len]);
        // Unwinding into the server's C code would abort the whole app. The
        // callback is never called again, so its broken state cannot be seen.
        if let Err(payload) = catch_unwind(AssertUnwindSafe(|| callback(left, right))) {
            std::mem::forget(payload);
            shared.panicked.store(true, Relaxed);
            left.fill(0.0);
            right.fill(0.0);
        }

        let available = len as f32 / sample_rate as f32;
        let load = start.elapsed().as_secs_f32() / available;
        let fallen = shared.load() - available / LOAD_FALL_SECONDS;
        let load = load.max(fallen);
        shared.load.store(load.to_bits(), Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use assert_no_alloc::{AllocDisabler, assert_no_alloc};

    use super::*;

    // Aborts the test if the audio-thread code allocates or frees.
    #[global_allocator]
    static ALLOCATOR: AllocDisabler = AllocDisabler;

    #[test]
    fn follows_any_block_size_without_allocating() {
        let worker = Worker(Arc::default());
        let shared = Arc::clone(&worker.0);
        let input: Vec<f32> = (1_u16..=4096).map(f32::from).collect();
        let (mut left, mut right) = (vec![9.0; 4096], vec![9.0; 4096]);

        assert_eq!(shared.format(), None);
        worker.run(48_000, &[0.0; 64], &mut left[..64], &mut right[..64]);
        assert!(!shared.heard());
        worker.run(48_000, &input, &mut left, &mut right);
        assert!(left.iter().chain(&right).all(|x| *x == 0.0));
        assert!(shared.heard());

        let callback: Callback = Box::new(|_, right| right.iter_mut().for_each(|x| *x = -*x));
        worker.0.start(callback);
        for len in [64, 4096, 1, 1024, 37] {
            let (left, right) = (&mut left[..len], &mut right[..len]);
            assert_no_alloc(|| worker.run(96_000, &input[..len], left, right));
            assert_eq!(left, &input[..len]);
            assert!(right.iter().zip(&input).all(|(x, y)| *x == -y));
            let format = shared.format().unwrap();
            assert_eq!(format.buffer_size as usize, len);
            assert_eq!(format.sample_rate, 96_000);
        }
        worker.run(48_000, &[], &mut [], &mut []);
        assert!(shared.stop().is_some());
    }

    #[test]
    fn a_panic_becomes_silence() {
        let worker = Worker(Arc::default());
        let callback: Callback = Box::new(|left, _| {
            left.fill(9.0);
            panic!("this panic is part of the test");
        });
        worker.0.start(callback);
        for _ in 0..2 {
            let (mut left, mut right) = ([1.0; 8], [1.0; 8]);
            worker.run(48_000, &[1.0; 8], &mut left, &mut right);
            assert_eq!((left, right), ([0.0; 8], [0.0; 8]));
        }
        assert!(worker.0.panicked.load(Relaxed));
    }

    #[test]
    fn load_shows_slow_callbacks_and_falls_again() {
        let worker = Worker(Arc::default());
        let shared = Arc::clone(&worker.0);
        let mut slow = true;
        let callback: Callback = Box::new(move |_, _| {
            if std::mem::take(&mut slow) {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        });
        worker.0.start(callback);
        let block = || worker.run(48_000, &[0.0; 4800], &mut [0.0; 4800], &mut [0.0; 4800]);
        block();
        let peak = shared.load();
        assert!(peak >= 0.5, "{peak}");
        block();
        assert!((peak - shared.load() - 0.1).abs() < 0.01);
    }
}
