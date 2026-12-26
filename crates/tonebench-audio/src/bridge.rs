//! Carries sound from one device to another that runs on its own clock.
//!
//! Two devices never agree on how long a second is, so what one records and the
//! other plays drifts apart until something has to be left out or made up. The
//! reader instead plays very slightly faster or slower, just enough to keep the
//! amount of waiting sound constant. This follows the idea in Adriaensen, "Using
//! a DLL to filter time" (2005): blocks arrive at uneven moments, so the exact
//! amount is estimated from when the last one came, and smoothed.

use std::sync::Arc;
use std::sync::atomic::{
    AtomicU64,
    Ordering::{Acquire, Relaxed, Release},
};
use std::time::Duration;

use rtrb::{Consumer, Producer, RingBuffer};

use crate::resample::Kernel;

/// Seconds of sound that fit. Only a stalled output ever fills it.
const CAPACITY: f64 = 1.0;
/// Time kept in hand for blocks that come late, at first and at most.
const MARGIN: (f64, f64) = (0.0015, 0.02);
/// How much more to keep after running dry.
const MARGIN_STEP: f64 = 0.002;
/// Too much sound by this many seconds is thrown away, not played faster.
const EXCESS: f64 = 0.02;
/// Largest change of speed. The usual drift is a tenth of that.
const MAX_CORRECTION: f64 = 0.003;
/// Time constant of the smoothing in seconds.
const SMOOTHING: f64 = 1.0;
/// How strongly the speed follows the amount of waiting sound, and its history.
const FOLLOW: (f64, f64) = (0.4, 0.04);
/// Largest surplus in seconds to learn from. More comes from a block that was
/// late or early, not from the clocks, and learning it would overshoot.
const LEARNING: f64 = 0.001;
/// Time constant with which sound dies away when there is no more of it.
const DECAY_SECONDS: f64 = 0.002;
const FADE_SECONDS: f64 = 0.005;
/// Output samples made at once.
const CHUNK: usize = 256;
/// How long a large block is expected to come back.
const PEAK_SECONDS: f64 = 2.0;

/// When the latest block came and how much there has been since the start, in one
/// word so that they always belong together: microseconds above, samples below.
/// Both wrap around.
#[derive(Default)]
struct Stamp(AtomicU64);

const COUNT_BITS: u32 = 24;
const COUNT_MASK: u64 = (1 << COUNT_BITS) - 1;
const TIME_MASK: u64 = u64::MAX >> COUNT_BITS;

impl Stamp {
    fn set(&self, now: Duration, count: u64) {
        let micros = now.as_micros() as u64;
        (self.0).store((micros << COUNT_BITS) | (count & COUNT_MASK), Release);
    }

    /// Seconds since the latest block, and samples written but not among `taken`.
    fn since(&self, now: Duration, taken: u64) -> (f64, u64) {
        let stamp = self.0.load(Acquire);
        let micros = (now.as_micros() as u64).wrapping_sub(stamp >> COUNT_BITS) & TIME_MASK;
        // The clocks were read on two threads, so this can be a bit in the future.
        let micros = if micros > TIME_MASK / 2 { 0 } else { micros };
        (micros as f64 / 1e6, stamp.wrapping_sub(taken) & COUNT_MASK)
    }
}

#[derive(Default)]
struct Link {
    stamp: Stamp,
    /// Largest recent input block in samples.
    block: AtomicU64,
}

/// The largest block of the last seconds.
#[derive(Default)]
struct Peak {
    now: usize,
    before: usize,
    age: f64,
}

impl Peak {
    fn update(&mut self, block: usize, seconds: f64) -> usize {
        self.age += seconds;
        if self.age > PEAK_SECONDS {
            self.age = 0.0;
            self.before = std::mem::take(&mut self.now);
        }
        self.now = self.now.max(block);
        self.now.max(self.before)
    }
}

/// Connects a device recording at one rate to another playing at another.
pub(crate) fn bridge(input_rate: u32, output_rate: u32) -> (Writer, Reader) {
    let (rate, output_rate) = (f64::from(input_rate), f64::from(output_rate));
    let ratio = rate / output_rate;
    let (producer, consumer) = RingBuffer::new((rate * CAPACITY) as usize);
    let link = Arc::<Link>::default();
    let kernel = Kernel::new(ratio);
    let longest = 2 * kernel.reach() + (CHUNK as f64 * ratio * 1.1) as usize + 8;
    let writer = Writer {
        ring: producer,
        link: Arc::clone(&link),
        count: 0,
        peak: Peak::default(),
        rate,
    };
    let reader = Reader {
        ring: consumer,
        link,
        history: vec![0.0; longest],
        filled: 0,
        position: 0.0,
        kernel,
        taken: 0,
        rate,
        output_rate,
        peak: Peak::default(),
        playing: false,
        margin: MARGIN.0,
        error: 0.0,
        drift: 0.0,
        fade: 0.0,
        fade_step: (1.0 / (FADE_SECONDS * output_rate)) as f32,
        last: 0.0,
        tail: 0.0,
        decay: (-1.0 / (DECAY_SECONDS * output_rate)).exp() as f32,
        delay: 0.0,
    };
    (writer, reader)
}

/// The recording side.
pub(crate) struct Writer {
    ring: Producer<f32>,
    link: Arc<Link>,
    count: u64,
    peak: Peak,
    rate: f64,
}

impl Writer {
    /// Hands over a block that was recorded just before `now`.
    pub(crate) fn write(&mut self, samples: impl ExactSizeIterator<Item = f32>, now: Duration) {
        let len = samples.len();
        let block = self.peak.update(len, len as f64 / self.rate);
        self.link.block.store(block as u64, Relaxed);
        // No room means that the output has stalled. Once it goes on, it starts
        // over because of all that has been waiting.
        if let Ok(chunk) = self.ring.write_chunk_uninit(len) {
            self.count += chunk.fill_from_iter(samples) as u64;
            self.link.stamp.set(now, self.count);
        }
    }
}

/// The playing side.
pub(crate) struct Reader {
    ring: Consumer<f32>,
    link: Arc<Link>,
    kernel: Kernel,
    /// Samples around the position, which is an index into them.
    history: Vec<f32>,
    filled: usize,
    position: f64,
    /// Samples taken from the ring since the start.
    taken: u64,
    rate: f64,
    output_rate: f64,
    peak: Peak,
    playing: bool,
    /// Seconds kept in hand.
    margin: f64,
    /// Smoothed surplus of waiting samples.
    error: f64,
    /// Learned difference in speed.
    drift: f64,
    fade: f32,
    fade_step: f32,
    last: f32,
    /// What is left of a sound that was cut off.
    tail: f32,
    /// What remains of `tail` after each sample.
    decay: f32,
    delay: f64,
}

impl Reader {
    /// Seconds from a sample's arrival until it is played at the start of a
    /// block, on average.
    pub(crate) fn delay(&self) -> f64 {
        self.delay
    }

    /// Fills a block to be played after `now`, and tells whether sound was
    /// missing or thrown away.
    pub(crate) fn read(&mut self, output: &mut [f32], now: Duration) -> bool {
        let seconds = output.len() as f64 / self.output_rate;
        let ratio = self.rate / self.output_rate;
        let largest_input = self.link.block.load(Relaxed) as f64;
        let largest_output = self.peak.update(output.len(), seconds) as f64 * ratio;
        let reach = self.kernel.reach() as f64;
        // Right before a block arrives, all of this one still has to be there.
        let target = largest_input + largest_output + reach + self.margin * self.rate;
        let mut waiting = self.waiting(now, largest_input);

        let mut dropout = false;
        if self.playing && waiting > target + largest_input + EXCESS * self.rate {
            self.stop();
            dropout = true;
        }
        if !self.playing && largest_input > 0.0 && waiting >= target {
            self.start((waiting - target) as usize);
            waiting = target;
        }
        let mut speed = ratio;
        if self.playing {
            speed *= 1.0 + self.correction(waiting - target, seconds);
            self.delay = (target + self.error) / self.rate;
        }
        for output in output.chunks_mut(CHUNK) {
            dropout |= self.fill(output, speed);
        }
        dropout
    }

    /// Returns whether the sound broke off.
    fn fill(&mut self, output: &mut [f32], speed: f64) -> bool {
        let made = if self.playing {
            self.play(output, speed)
        } else {
            0
        };
        output[made..].fill(0.0);
        let broke_off = self.playing && made < output.len();
        for (index, sample) in output.iter_mut().enumerate() {
            if broke_off && index == made {
                self.stop();
                self.margin = (self.margin + MARGIN_STEP).min(MARGIN.1);
            }
            self.tail *= self.decay;
            if self.tail.abs() < 1e-6 {
                self.tail = 0.0;
            }
            *sample += self.tail;
            self.last = *sample;
        }
        broke_off
    }

    /// Samples recorded after the position, with those that the input must have
    /// recorded since the latest block.
    fn waiting(&self, now: Duration, largest_input: f64) -> f64 {
        let (elapsed, written) = self.link.stamp.since(now, self.taken);
        let since = (elapsed * self.rate).min(2.0 * largest_input);
        written as f64 + since + self.filled as f64 - self.position
    }

    fn correction(&mut self, surplus: f64, seconds: f64) -> f64 {
        let (now, history) = (FOLLOW.0 / self.rate, FOLLOW.1 / self.rate);
        self.error += (surplus - self.error) * (1.0 - (-seconds / SMOOTHING).exp());
        let limit = LEARNING * self.rate;
        let learned = self.error.clamp(-limit, limit) * history * seconds;
        let drift = self.drift + learned;
        self.drift = drift.clamp(-MAX_CORRECTION, MAX_CORRECTION);
        (self.drift + now * self.error).clamp(-MAX_CORRECTION, MAX_CORRECTION)
    }

    /// Starts to play after passing over what is too old.
    fn start(&mut self, skip: usize) {
        self.skip(skip);
        // Silence in place of what came before.
        self.filled = self.kernel.reach() - 1;
        self.history[..self.filled].fill(0.0);
        self.position = self.filled as f64;
        self.error = 0.0;
        self.fade = 0.0;
        self.playing = true;
    }

    /// Lets the sound die away and forgets what has not been played.
    fn stop(&mut self) {
        self.playing = false;
        self.tail = self.last;
        self.skip(usize::MAX);
        self.filled = 0;
        self.position = 0.0;
    }

    fn skip(&mut self, samples: usize) {
        let samples = samples.min(self.ring.slots());
        if let Ok(chunk) = self.ring.read_chunk(samples) {
            chunk.commit_all();
            self.taken += samples as u64;
        }
    }

    /// Plays as much as there is and returns how many samples that made.
    fn play(&mut self, output: &mut [f32], speed: f64) -> usize {
        let reach = self.kernel.reach();
        let end = self.position + (output.len() - 1) as f64 * speed;
        let missing = (end as usize + reach + 1).saturating_sub(self.filled);
        let got = missing.min(self.ring.slots());
        let space = &mut self.history[self.filled..][..got];
        if self.ring.pop_entire_slice(space).is_ok() {
            self.filled += got;
            self.taken += got as u64;
        }
        let mut made = 0;
        for sample in output {
            if self.position as usize + reach >= self.filled {
                break;
            }
            // A sound that begins in the middle would click.
            self.fade = (self.fade + self.fade_step).min(1.0);
            *sample = self.kernel.read(&self.history, self.position) * self.fade;
            self.position += speed;
            made += 1;
        }
        let passed = (self.position as usize + 1 - reach).min(self.filled);
        self.history.copy_within(passed..self.filled, 0);
        self.filled -= passed;
        self.position -= passed as f64;
        made
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use assert_no_alloc::assert_no_alloc;

    use super::*;

    /// A device that asks for or delivers blocks by its own clock.
    struct Device {
        /// Samples per true second.
        speed: f64,
        block: usize,
        /// Blocks arrive up to this many seconds late.
        jitter: f64,
        /// Samples so far.
        count: u64,
    }

    impl Device {
        fn new(speed: f64, block: usize, jitter: f64) -> Self {
            Self {
                speed,
                block,
                jitter,
                count: 0,
            }
        }

        /// When the block that ends the count so far is dealt with.
        fn time(&self, random: &mut u32) -> f64 {
            *random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let late = f64::from(*random >> 8) / f64::from(1 << 24);
            self.count as f64 / self.speed + late * self.jitter
        }
    }

    struct Run {
        heard: Vec<f32>,
        dropouts: usize,
        /// Of the last tenth, in seconds.
        delays: (f64, f64),
    }

    const TONE: f64 = 440.0;

    /// Plays a tone through two simulated devices for some seconds. `blocks`
    /// can change the size of a block and stop a device from working.
    fn run(
        rates: (u32, u32),
        (mut input, mut output): (Device, Device),
        seconds: f64,
        mut blocks: impl FnMut(f64, &mut Device, &mut Device) -> bool,
    ) -> Run {
        let (mut writer, mut reader) = bridge(rates.0, rates.1);
        let mut heard = Vec::new();
        let mut dropouts = 0;
        let mut delays = (f64::MAX, 0.0_f64);
        let mut random = 1;
        // The first block of a recording device takes time to be recorded.
        input.count += input.block as u64;
        let mut next = (input.time(&mut random), output.time(&mut random));
        let mut buffer = vec![0.0; 8192];
        while next.1 < seconds {
            // The clocks count from some moment long before.
            let now = |time: f64| Duration::from_secs_f64(1e6 + time);
            if next.0 <= next.1 {
                let end = input.count;
                let start = end - input.block as u64;
                let samples =
                    (start..end).map(|i| (2.0 * PI * TONE * i as f64 / input.speed).sin());
                let samples = samples.map(|x| x as f32).collect::<Vec<_>>();
                let works = blocks(next.0, &mut input, &mut output);
                if works {
                    assert_no_alloc(|| writer.write(samples.iter().copied(), now(next.0)));
                }
                input.count += input.block as u64;
                next.0 = input.time(&mut random).max(next.0);
            } else {
                let block = &mut buffer[..output.block];
                let dropout = assert_no_alloc(|| reader.read(block, now(next.1)));
                dropouts += usize::from(dropout);
                heard.extend_from_slice(block);
                if next.1 > seconds * 0.9 {
                    delays.0 = delays.0.min(reader.delay());
                    delays.1 = delays.1.max(reader.delay());
                }
                output.count += output.block as u64;
                next.1 = output.time(&mut random).max(next.1);
            }
        }
        Run {
            heard,
            dropouts,
            delays,
        }
    }

    fn largest_step(samples: &[f32]) -> f32 {
        let steps = samples.windows(2).map(|pair| (pair[1] - pair[0]).abs());
        steps.fold(0.0, f32::max)
    }

    /// Strength of everything but the tone, relative to it, by fitting a sine.
    fn noise(samples: &[f32], frequency: f64) -> f64 {
        let (mut s, mut c, mut power) = (0.0, 0.0, 0.0);
        for (i, x) in samples.iter().enumerate() {
            let (sin, cos) = (2.0 * PI * frequency * i as f64).sin_cos();
            s += f64::from(*x) * sin;
            c += f64::from(*x) * cos;
            power += f64::from(*x).powi(2);
        }
        let tone = 2.0 * (s * s + c * c) / samples.len() as f64;
        ((power - tone).max(0.0) / tone).sqrt()
    }

    #[test]
    fn a_microphone_and_speakers_stay_together_for_many_minutes() {
        // Rates, clock errors in ppm, blocks and jitter in seconds.
        for (rates, drift, blocks, jitter) in [
            ((44_100, 48_000), (200.0, 0.0), (441, 480), 0.0007),
            ((48_000, 44_100), (-100.0, 100.0), (480, 128), 0.0007),
            ((48_000, 48_000), (0.0, 200.0), (480, 480), 0.0007),
            ((48_000, 48_000), (0.0, -200.0), (128, 128), 0.0007),
            ((16_000, 48_000), (150.0, 0.0), (160, 256), 0.0007),
            ((96_000, 48_000), (0.0, 0.0), (64, 64), 0.0),
        ] {
            let what = format!("{rates:?} {drift:?} {blocks:?}");
            let speed = |rate: u32, ppm: f64| f64::from(rate) * (1.0 + ppm / 1e6);
            let devices = (
                Device::new(speed(rates.0, drift.0), blocks.0, jitter),
                Device::new(speed(rates.1, drift.1), blocks.1, jitter),
            );
            let played = devices.1.speed;
            let run = run(rates, devices, 600.0, |_, _, _| true);
            assert_eq!(run.dropouts, 0, "{what}");
            let buffers =
                blocks.0 as f64 / f64::from(rates.0) + blocks.1 as f64 / f64::from(rates.1);
            let reach = 16.0 * f64::from(rates.0.max(rates.1)) / f64::from(rates.1);
            let expected = buffers + MARGIN.0 + reach / f64::from(rates.0);
            let (low, high) = run.delays;
            assert!(low > expected - 0.002, "{what}: {low} for {expected}");
            assert!(high < expected + 0.002, "{what}: {high} for {expected}");
            // No clicks, and in tune: the learned speed removes all drift.
            let end = &run.heard[run.heard.len() - played as usize / 4..];
            let limit = (2.0 * PI * TONE / played) as f32 * 1.02;
            assert!(largest_step(&run.heard) < limit, "{what}");
            let noise = noise(end, TONE / played);
            assert!(noise < 0.05, "{what}: {noise}");
        }
    }

    #[test]
    fn learns_to_keep_more_when_blocks_come_very_late() {
        let mut dropouts = Vec::new();
        for seconds in [60.0, 300.0] {
            let devices = (
                Device::new(48_000.0, 128, 0.006),
                Device::new(48_000.0, 128, 0.006),
            );
            let run = run((48_000, 48_000), devices, seconds, |_, _, _| true);
            assert!(run.delays.1 < 0.03, "{:?}", run.delays);
            dropouts.push(run.dropouts);
        }
        assert!((1..=6).contains(&dropouts[0]), "{dropouts:?}");
        assert_eq!(dropouts[0], dropouts[1], "no more after the first minute");
    }

    #[test]
    fn a_pause_is_heard_as_a_short_silence_without_clicks() {
        let devices = (
            Device::new(48_000.0, 480, 0.001),
            Device::new(48_000.0, 480, 0.001),
        );
        // The input stalls once. Its next blocks come as if nothing had happened.
        let run = run((48_000, 48_000), devices, 20.0, |time, _, _| {
            !(5.0..5.1).contains(&time)
        });
        assert!((1..=2).contains(&run.dropouts), "{}", run.dropouts);
        let limit = (2.0 * PI * TONE / 48_000.0) as f32;
        // The decay adds at most a hundredth of the level per sample.
        assert!(largest_step(&run.heard) < limit + 0.012);
        let quiet = run.heard[48_000..].iter().filter(|x| **x == 0.0).count();
        assert!(quiet > 1000 && quiet < 9600, "{quiet}");
        assert!(run.delays.1 < 0.03);
    }

    #[test]
    fn survives_a_stalled_output_and_other_blocks() {
        let devices = (
            Device::new(48_000.0, 128, 0.0),
            Device::new(48_000.0, 128, 0.0),
        );
        let run = run((48_000, 48_000), devices, 60.0, |time, input, output| {
            input.block = if time < 5.0 { 128 } else { 333 };
            if (10.0..10.01).contains(&time) {
                // Two seconds go by.
                output.count += 96_000 / 4;
            }
            output.block = match time {
                ..20.0 => 128,
                ..30.0 => 2048,
                _ => 37,
            };
            true
        });
        assert!((1..=6).contains(&run.dropouts), "{}", run.dropouts);
        let limit = (2.0 * PI * TONE / 48_000.0) as f32;
        assert!(largest_step(&run.heard) < limit + 0.012);
        // All of the large blocks are forgotten again.
        assert!(run.delays.1 < 0.03, "{:?}", run.delays);
    }

    #[test]
    fn a_burst_of_input_does_not_upset_the_speed() {
        let devices = (
            Device::new(48_000.0, 128, 0.0005),
            Device::new(48_000.0, 128, 0.0005),
        );
        let mut burst = 600;
        let run = run((48_000, 48_000), devices, 40.0, |time, input, _| {
            if time > 3.0 {
                input.count -= std::mem::take(&mut burst);
            }
            true
        });
        assert_eq!(run.dropouts, 0);
        assert!(run.delays.1 < 0.0085, "{:?}", run.delays);
    }

    #[test]
    fn a_silent_input_stays_silent() {
        let (_writer, mut reader) = bridge(44_100, 48_000);
        let mut block = [1.0; 480];
        for i in 0..100 {
            assert!(!reader.read(&mut block, Duration::from_millis(10 * i)));
            assert_eq!(block, [0.0; 480]);
        }
    }
}
