//! Stands in for an audio device until `tonebench-audio` is connected.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use tonebench_engine::Processor;

/// Sample rate to create the engine with.
pub const SAMPLE_RATE: f32 = 48_000.0;
/// Largest slice to create the engine with.
pub const BLOCK: usize = 256;
/// Slices processed after a change, so that fades finish and removed effects
/// come back to be freed.
const TAIL: u32 = 12;
/// About as long as a slice lasts, to use no more time than real audio would.
const PACE: Duration = Duration::from_millis(5);

/// Runs the processor on silence and discards the result, only when there are
/// changes to take in. A real device takes the [`Processor`] in the same way.
pub struct Silent {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Silent {
    /// Takes over a processor.
    #[must_use]
    pub fn start(mut processor: Processor) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let thread = thread::spawn(move || {
            let mut buffers = [[0.0; BLOCK]; 2];
            let mut tail = TAIL;
            while !stopped.load(Ordering::Acquire) {
                let [left, right] = &mut buffers;
                left.fill(0.0);
                right.fill(0.0);
                processor.process(left, right);
                if tail > 0 {
                    tail -= 1;
                    thread::park_timeout(PACE);
                } else {
                    thread::park();
                    tail = TAIL;
                }
            }
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }

    /// Tells the thread that the engine has changed.
    pub fn wake(&self) {
        if let Some(thread) = &self.thread {
            thread.thread().unpark();
        }
    }
}

impl Drop for Silent {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.wake();
        if let Some(thread) = self.thread.take() {
            // A panic there has already been reported and must not hide unsaved
            // work behind a second one.
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    fn keeps_up_with_a_long_stream_of_changes() {
        let (mut controller, processor) = tonebench_engine::engine(SAMPLE_RATE, BLOCK);
        let silent = Silent::start(processor);
        let id = controller.insert("gain", 0).unwrap();
        let give_up = Instant::now() + Duration::from_secs(20);
        for i in 0..5000 {
            while controller.set_param(id, "gain", i as f32 / 1000.0).is_err() {
                assert!(Instant::now() < give_up, "changes are not consumed");
                silent.wake();
                thread::yield_now();
            }
        }
    }
}
