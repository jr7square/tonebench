//! What happens on the audio threads of separate input and output devices.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::Instant;

#[cfg(any(test, all(windows, feature = "asio")))]
use rtrb::RingBuffer;
use rtrb::{Consumer, Producer};

use crate::bridge::{Reader, Writer, bridge};
use crate::worker::{Shared, Worker};

/// Longest block handled in one go.
pub(crate) const LONGEST: usize = 4096;

/// What the audio threads tell the others, besides [`Shared`]. Every atomic
/// stands alone, so relaxed ordering is enough.
#[derive(Default)]
#[cfg_attr(target_os = "linux", expect(dead_code))]
pub(crate) struct Health {
    pub(crate) shared: Arc<Shared>,
    /// Parts of the delay in seconds, as bits of an `f32`.
    input_delay: AtomicU32,
    waiting_delay: AtomicU32,
    output_delay: AtomicU32,
    /// A device has gone.
    pub(crate) lost: AtomicBool,
    /// The new rate, once a device has changed it.
    pub(crate) new_rate: AtomicU32,
}

impl Health {
    /// Seconds from the input connector to the output connector.
    pub(crate) fn delay(&self) -> f64 {
        let parts = [&self.input_delay, &self.waiting_delay, &self.output_delay];
        let seconds = parts.map(|part| f64::from(f32::from_bits(part.load(Relaxed))));
        seconds.iter().sum()
    }

    pub(crate) fn dropout(&self) {
        self.shared.xruns.fetch_add(1, Relaxed);
    }
}

/// Connects the devices that are in use, given their rates.
pub(crate) fn connect(
    input_rate: Option<u32>,
    output_rate: Option<u32>,
    health: &Arc<Health>,
) -> (Option<Recording>, Option<Playing>) {
    let (writer, reader) = input_rate
        .zip(output_rate)
        .map(|(input, output)| bridge(input, output))
        .unzip();
    let (target, source) = (writer.map(Target::Bridge), reader.map(Source::Bridge));
    link(
        input_rate.zip(Some(target)),
        output_rate.zip(Some(source)),
        health,
    )
}

/// Connects both sides of one device. They share a clock, and the output is
/// always asked for right after the input was given, so nothing has to wait.
#[cfg(any(test, all(windows, feature = "asio")))]
pub(crate) fn connect_one(rate: u32, health: &Arc<Health>) -> (Recording, Playing) {
    let (producer, consumer) = RingBuffer::new(rate as usize);
    let block = Arc::<AtomicU32>::default();
    let target = Target::Same(producer, Arc::clone(&block));
    let source = Source::Same(Same {
        ring: consumer,
        block,
        playing: false,
    });
    let (input, output) = ((rate, Some(target)), (rate, Some(source)));
    match link(Some(input), Some(output), health) {
        (Some(recording), Some(playing)) => (recording, playing),
        _ => unreachable!("both were asked for"),
    }
}

fn link(
    input: Option<(u32, Option<Target>)>,
    output: Option<(u32, Option<Source>)>,
    health: &Arc<Health>,
) -> (Option<Recording>, Option<Playing>) {
    let started = Instant::now();
    let sound = |rate| Sound {
        worker: Worker(Arc::clone(&health.shared)),
        rate,
        input: vec![0.0; LONGEST],
        left: vec![0.0; LONGEST],
        right: vec![0.0; LONGEST],
    };
    let recording = input.map(|(rate, target)| Recording {
        to: target.unwrap_or_else(|| Target::Nowhere(sound(rate))),
        started,
        health: Arc::clone(health),
    });
    let playing = output.map(|(rate, from)| Playing {
        from,
        sound: sound(rate),
        started,
        health: Arc::clone(health),
    });
    (recording, playing)
}

/// Runs the callback on blocks that it can hold.
struct Sound {
    worker: Worker,
    rate: u32,
    input: Vec<f32>,
    left: Vec<f32>,
    right: Vec<f32>,
}

impl Sound {
    fn run(&mut self, len: usize) {
        self.worker.run(
            self.rate,
            &self.input[..len],
            &mut self.left[..len],
            &mut self.right[..len],
        );
    }
}

enum Target {
    Bridge(Writer),
    /// The other side of the same device, and the size of the latest block.
    #[cfg_attr(not(any(test, all(windows, feature = "asio"))), expect(dead_code))]
    Same(Producer<f32>, Arc<AtomicU32>),
    /// Without an output, the input keeps the callback going.
    Nowhere(Sound),
}

enum Source {
    Bridge(Reader),
    #[cfg_attr(not(any(test, all(windows, feature = "asio"))), expect(dead_code))]
    Same(Same),
}

/// Takes what the same device has just recorded.
struct Same {
    ring: Consumer<f32>,
    /// Size of the latest block in samples.
    block: Arc<AtomicU32>,
    playing: bool,
}

impl Same {
    /// Fills a block, and tells whether sound was missing or thrown away.
    fn read(&mut self, output: &mut [f32]) -> bool {
        let was_playing = self.playing;
        let block = self.block.load(Relaxed).max(1) as usize;
        // Whole blocks that nobody asked for would be heard late ever after.
        let old = self.ring.slots().saturating_sub(output.len()) / block * block;
        if let Ok(chunk) = self.ring.read_chunk(old) {
            chunk.commit_all();
        }
        let got = self.ring.slots().min(output.len());
        let (sound, silence) = output.split_at_mut(got);
        // There are that many, so this cannot fail.
        let _ = self.ring.pop_entire_slice(sound);
        silence.fill(0.0);
        self.playing |= got > 0;
        was_playing && (old > 0 || !silence.is_empty())
    }
}

/// The thread of the input device. Never allocates, waits or frees.
pub(crate) struct Recording {
    to: Target,
    started: Instant,
    health: Arc<Health>,
}

impl Recording {
    /// Counts sound that the device has lost.
    #[cfg(windows)]
    pub(crate) fn dropout(&self) {
        self.health.dropout();
    }

    /// Takes what was just recorded. `delay` is what the device needs to deliver
    /// a sample, in seconds.
    pub(crate) fn take(&mut self, mut samples: impl ExactSizeIterator<Item = f32>, delay: f64) {
        store(&self.health.input_delay, delay);
        match &mut self.to {
            Target::Bridge(writer) => writer.write(samples, self.started.elapsed()),
            Target::Same(ring, block) => {
                block.store(samples.len() as u32, Relaxed);
                // No room means that nobody listens.
                if let Ok(chunk) = ring.write_chunk_uninit(samples.len()) {
                    chunk.fill_from_iter(samples);
                }
            }
            Target::Nowhere(sound) => {
                while samples.len() > 0 {
                    let len = samples.len().min(LONGEST);
                    let input = sound.input[..len].iter_mut();
                    input.zip(&mut samples).for_each(|(to, from)| *to = from);
                    sound.run(len);
                }
            }
        }
    }
}

/// The thread of the output device. Never allocates, waits or frees.
pub(crate) struct Playing {
    from: Option<Source>,
    sound: Sound,
    started: Instant,
    health: Arc<Health>,
}

impl Playing {
    /// Counts sound that came too late for the device.
    #[cfg(windows)]
    pub(crate) fn dropout(&self) {
        self.health.dropout();
    }

    /// Makes the next samples for both sides, at most [`LONGEST`]. `delay` is the
    /// time until the first of them is heard, in seconds.
    pub(crate) fn make(&mut self, len: usize, delay: f64) -> (&[f32], &[f32]) {
        let sound = &mut self.sound;
        let len = len.min(LONGEST);
        store(&self.health.output_delay, delay);
        let input = &mut sound.input[..len];
        let dropout = match &mut self.from {
            Some(Source::Bridge(reader)) => {
                let dropout = reader.read(input, self.started.elapsed());
                store(&self.health.waiting_delay, reader.delay());
                dropout
            }
            Some(Source::Same(same)) => same.read(input),
            None => false,
        };
        if dropout {
            self.health.dropout();
        }
        sound.run(len);
        (&sound.left[..len], &sound.right[..len])
    }
}

fn store(delay: &AtomicU32, seconds: f64) {
    delay.store((seconds as f32).to_bits(), Relaxed);
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use assert_no_alloc::assert_no_alloc;

    use super::*;

    #[test]
    fn an_input_alone_reaches_the_callback() {
        let health = Arc::<Health>::default();
        let (recording, playing) = connect(Some(44_100), None, &health);
        assert!(playing.is_none());
        let mut recording = recording.unwrap();
        let (sender, heard) = std::sync::mpsc::channel();
        health.shared.start(Box::new(move |left, _| {
            sender.send(left.to_vec()).unwrap();
        }));
        let samples: Vec<f32> = (0_u16..5000).map(f32::from).collect();
        recording.take(samples.iter().copied(), 0.01);
        let heard: Vec<_> = heard.try_iter().flatten().collect();
        assert_eq!(heard, samples);
        let format = health.shared.format().unwrap();
        assert_eq!((format.sample_rate, format.buffer_size), (44_100, 904));
        assert!((health.delay() - 0.01).abs() < 1e-6);
    }

    #[test]
    fn one_device_hears_itself_at_once() {
        let health = Arc::<Health>::default();
        let (mut recording, mut playing) = connect_one(48_000, &health);
        health.shared.start(Box::new(|_, right| right.fill(0.5)));
        let block = |number: u16| [f32::from(number); 64];
        // The output may be asked first, or join later.
        assert_eq!(playing.make(64, 0.0).0, [0.0; 64]);
        for number in 1..=3 {
            recording.take(block(number).into_iter(), 0.002);
        }
        for number in 4..100 {
            assert_no_alloc(|| {
                recording.take(block(number).into_iter(), 0.002);
                let (left, right) = playing.make(64, 0.003);
                assert_eq!(left, block(number));
                assert_eq!(right, [0.5; 64]);
            });
        }
        assert_eq!(health.shared.xruns.load(Relaxed), 0);
        assert!((health.delay() - 0.005).abs() < 1e-6);

        // Missing and surplus blocks are counted, and leave no delay behind.
        assert_eq!(playing.make(64, 0.003).0, [0.0; 64]);
        assert_eq!(health.shared.xruns.load(Relaxed), 1);
        recording.take(block(7).into_iter(), 0.002);
        recording.take(block(8).into_iter(), 0.002);
        assert_eq!(playing.make(64, 0.003).0, block(8));
        assert_eq!(health.shared.xruns.load(Relaxed), 2);

        // A block too long for one go is played in parts.
        let long: Vec<f32> = (0_u16..8192).map(f32::from).collect();
        recording.take(long.iter().copied(), 0.002);
        let first = playing.make(8192, 0.003).0.to_vec();
        let second = playing.make(8192 - LONGEST, 0.003).0.to_vec();
        assert_eq!([first, second].concat(), long);
        assert_eq!(health.shared.xruns.load(Relaxed), 2);
    }

    #[test]
    fn two_devices_run_without_allocating_and_know_their_delay() {
        let health = Arc::<Health>::default();
        let (recording, playing) = connect(Some(48_000), Some(48_000), &health);
        let (mut recording, mut playing) = (recording.unwrap(), playing.unwrap());
        health.shared.start(Box::new(|_, right| right.fill(0.5)));
        let block = [0.25_f32; 480];
        let mut loudest = 0.0_f32;
        // Slower than real time never runs dry.
        for _ in 0..30 {
            assert_no_alloc(|| {
                recording.take(block.iter().copied(), 0.002);
                let (left, right) = playing.make(480, 0.003);
                loudest = left.iter().copied().fold(loudest, f32::max);
                assert_eq!(right, [0.5; 480]);
            });
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!((loudest - 0.25).abs() < 1e-3, "{loudest}");
        assert!((0.02..0.2).contains(&health.delay()), "{}", health.delay());
        assert!(health.shared.heard());
    }
}
