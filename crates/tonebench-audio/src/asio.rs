//! Windows, through ASIO drivers, which go around the system's own mixer.
//!
//! ASIO is made for one program that uses one driver, from one thread with a
//! plain COM apartment. So a thread that never ends does all of it, one job after
//! another. Drivers are loaded into this process and some take long or hang, so
//! nobody waits for that thread without a limit.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread::spawn;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    BufferSize, Data, ErrorKind, FromSample, HostId, I24, InputCallbackInfo, OutputCallbackInfo,
    SampleFormat, SizedSample, StreamConfig, SupportedBufferSize, SupportedStreamConfig,
};

use super::SHARED;
use crate::device::{self, Choice, Found, levels};
use crate::duplex::{Health, LONGEST, Playing, Recording, connect, connect_one};
use crate::ports::ASIO;
use crate::{Error, Ports};

/// How long looking for drivers, opening one and closing it may take.
const LISTING: Duration = Duration::from_secs(15);
const OPENING: Duration = Duration::from_secs(20);
const CLOSING: Duration = Duration::from_secs(5);
/// Time between looks at whether the driver still works, and how long it may do
/// nothing. Not all of them say that their device has gone.
const CHECK: Duration = Duration::from_millis(500);
const PATIENCE: Duration = Duration::from_secs(3);
/// Some drivers ask to be started again whenever they have been started.
const SETTLE: Duration = Duration::from_secs(1);
/// The rate for drivers that do not know theirs before they run.
const USUAL_RATE: u32 = 48_000;
/// Just below full scale, because the integers there end one step earlier.
const LOUDEST: f32 = 1.0 - f32::EPSILON;

/// The drivers found last, for as long as looking again would disturb something.
static KNOWN: Mutex<(Vec<Found>, Vec<Found>)> = Mutex::new((Vec::new(), Vec::new()));

enum Job {
    List(Sender<()>),
    Open(Box<Plan>, Sender<Result<Devices, Error>>),
    Close(Sender<()>),
}

struct Plan {
    driver: String,
    input: Option<Choice<1>>,
    output: Option<Choice<2>>,
    buffer: Option<u32>,
    health: Arc<Health>,
}

/// Inputs and outputs of every driver whose device is there.
pub(crate) fn ports() -> Ports {
    let (tell, done) = channel();
    if jobs().send(Job::List(tell)).is_ok() {
        // What is known has to do if this takes too long.
        let _ = done.recv_timeout(LISTING);
    }
    let known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    Ports {
        inputs: device::ports(&known.0, true),
        outputs: device::ports(&known.1, false),
    }
}

/// The driver that a choice is about, or `None` if it is not about ASIO.
pub(crate) fn driver(
    input: Option<&Choice<1>>,
    output: Option<&Choice<2>>,
) -> Result<Option<String>, Error> {
    let name = |id: &str| id.strip_prefix(ASIO).map(str::to_owned);
    let input = input.map(|choice| name(&choice.device));
    let output = output.map(|choice| name(&choice.device));
    match (input, output) {
        (Some(input), Some(output)) if input != output => Err(Error::Refused(
            "with ASIO, the input and the output have to be on the same device".to_owned(),
        )),
        (input, output) => Ok(input.or(output).flatten()),
    }
}

/// A running driver, which stops when dropped.
pub(crate) struct Devices(());

impl Devices {
    /// Starts a driver with the chosen channels.
    pub(crate) fn open(
        driver: String,
        input: Option<Choice<1>>,
        output: Option<Choice<2>>,
        buffer: Option<u32>,
        health: &Arc<Health>,
    ) -> Result<Self, Error> {
        let plan = Box::new(Plan {
            driver,
            input,
            output,
            buffer,
            health: Arc::clone(health),
        });
        let (tell, opened) = channel();
        let stuck = || Error::Refused("the ASIO driver does not respond".to_owned());
        jobs().send(Job::Open(plan, tell)).map_err(|_| stuck())?;
        opened.recv_timeout(OPENING).map_err(|_| stuck())?
    }
}

impl Drop for Devices {
    fn drop(&mut self) {
        let (tell, closed) = channel();
        if jobs().send(Job::Close(tell)).is_ok() {
            let _ = closed.recv_timeout(CLOSING);
        }
    }
}

fn jobs() -> &'static Sender<Job> {
    static JOBS: OnceLock<Sender<Job>> = OnceLock::new();
    JOBS.get_or_init(|| {
        let (jobs, receiver) = channel();
        spawn(move || work(&receiver));
        jobs
    })
}

fn work(jobs: &Receiver<Job>) {
    let mut running: Option<Running> = None;
    loop {
        let job = match jobs.recv_timeout(CHECK) {
            Ok(job) => job,
            Err(RecvTimeoutError::Timeout) => {
                if let Some(running) = &mut running {
                    running.check();
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        // Nobody listens any more if it took too long.
        match job {
            Job::List(tell) => {
                // Only one driver can be loaded, and loading one could disturb
                // a device that is playing in another way.
                if running.is_none() && SHARED.load(Relaxed) == 0 {
                    let found = guard(|| Ok(find_all())).unwrap_or_default();
                    *KNOWN.lock().unwrap_or_else(PoisonError::into_inner) = found;
                }
                let _ = tell.send(());
            }
            Job::Open(plan, tell) => {
                // Only one can be open, so an earlier one is not needed any more.
                running = None;
                let opened = guard(|| Running::new(&plan)).map(|new| {
                    running = Some(new);
                    Devices(())
                });
                if let Err(unheard) = tell.send(opened) {
                    // Dropping it here would wait for this very thread.
                    std::mem::forget(unheard);
                    running = None;
                }
            }
            Job::Close(tell) => {
                running = None;
                let _ = tell.send(());
            }
        }
    }
}

/// Keeps this thread going when a driver gives answers that make no sense.
fn guard<T>(work: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    let broken = |_| Err(Error::Refused("the ASIO driver failed".to_owned()));
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(broken)
}

/// Loads every driver for a moment, as they only then know their channels.
fn devices() -> Result<impl Iterator<Item = cpal::Device>, Error> {
    let host = cpal::host_from_id(HostId::Asio).map_err(|error| explain(&error))?;
    host.devices().map_err(|error| explain(&error))
}

fn name(device: &cpal::Device) -> Option<String> {
    Some(device.id().ok()?.id().to_owned())
}

fn find_all() -> (Vec<Found>, Vec<Found>) {
    let (mut inputs, mut outputs) = (Vec::new(), Vec::new());
    for device in devices().into_iter().flatten() {
        let Some(driver) = name(&device) else {
            continue;
        };
        let found = |format: Result<SupportedStreamConfig, cpal::Error>| {
            Some(Found {
                id: format!("{ASIO}{driver}"),
                name: if driver.contains("ASIO") {
                    driver.clone()
                } else {
                    format!("{driver} (ASIO)")
                },
                channels: format.ok()?.channels().into(),
            })
        };
        inputs.extend(found(device.default_input_config()));
        outputs.extend(found(device.default_output_config()));
    }
    (inputs, outputs)
}

fn explain(error: &cpal::Error) -> Error {
    match error.kind() {
        ErrorKind::DeviceBusy => Error::Busy,
        _ => Error::Refused(format!(
            "{error}. Is it switched on, and not in use elsewhere?"
        )),
    }
}

/// An open driver.
struct Running {
    /// Stops when dropped.
    #[expect(dead_code, reason = "only dropped")]
    streams: Vec<cpal::Stream>,
    health: Arc<Health>,
    beats: Arc<AtomicU32>,
    /// The latest number of beats, and when it was new.
    last: (u32, Instant),
}

impl Running {
    fn new(plan: &Plan) -> Result<Self, Error> {
        let Plan { input, output, .. } = plan;
        let unavailable = || {
            let input = input.as_ref().map(Choice::unavailable);
            let output = output.as_ref().map(Choice::unavailable);
            input.or(output).unwrap_or(Error::NotRunning)
        };
        let device = devices()?.find(|device| name(device).as_ref() == Some(&plan.driver));
        let device = device.ok_or_else(unavailable)?;
        // Every channel costs time, so none after the last chosen one is opened.
        let input = input.as_ref().map(|choice| {
            let format = device.default_input_config();
            let format = format.map_err(|_| choice.unavailable())?;
            choice.check(format.channels().into())?;
            Ok((format, choice.channels[0], choice.channels[0] + 1))
        });
        let output = output.as_ref().map(|choice| {
            let format = device.default_output_config();
            let format = format.map_err(|_| choice.unavailable())?;
            choice.check(format.channels().into())?;
            let [left, right] = choice.channels;
            Ok((format, choice.channels, left.max(right) + 1))
        });
        let (input, output) = (input.transpose()?, output.transpose()?);
        let format = input.as_ref().map(|(format, ..)| format);
        let format = format.or(output.as_ref().map(|(format, ..)| format));
        let format = format.ok_or(Error::NotRunning)?;
        let rate = match format.sample_rate() {
            0 => usual_rate(&device),
            rate => rate,
        };
        let wanted = match (plan.buffer, format.buffer_size()) {
            (Some(wanted), &SupportedBufferSize::Range { min, max }) => {
                let longest = max.min(LONGEST as u32);
                BufferSize::Fixed(device::block_size(wanted, 1, (min, longest)))
            }
            _ => BufferSize::Default,
        };
        let open = |size| {
            let opening = Opening {
                device: &device,
                rate,
                size,
                health: &plan.health,
                beats: Arc::default(),
            };
            opening.start(input.as_ref(), output.as_ref())
        };
        // Many drivers only do the size that is set in their own window.
        open(wanted).or_else(|_| open(BufferSize::Default))
    }

    fn check(&mut self) {
        let beats = self.beats.load(Relaxed);
        if beats != self.last.0 {
            self.last = (beats, Instant::now());
        } else if self.last.1.elapsed() > PATIENCE {
            self.health.lost.store(true, Relaxed);
        }
    }
}

fn usual_rate(device: &cpal::Device) -> u32 {
    let formats = device.supported_output_configs().ok();
    let rates: Vec<_> = (formats.into_iter().flatten())
        .map(|format| format.min_sample_rate())
        .collect();
    let usual = rates.is_empty() || rates.contains(&USUAL_RATE);
    if usual { USUAL_RATE } else { rates[0] }
}

/// How to start a driver.
struct Opening<'a> {
    device: &'a cpal::Device,
    rate: u32,
    size: BufferSize,
    health: &'a Arc<Health>,
    beats: Arc<AtomicU32>,
}

impl Opening<'_> {
    fn start(
        self,
        input: Option<&(SupportedStreamConfig, usize, usize)>,
        output: Option<&(SupportedStreamConfig, [usize; 2], usize)>,
    ) -> Result<Running, Error> {
        let (recording, playing) = if input.is_some() && output.is_some() {
            let (recording, playing) = connect_one(self.rate, self.health);
            (Some(recording), Some(playing))
        } else {
            connect(
                input.map(|_| self.rate),
                output.map(|_| self.rate),
                self.health,
            )
        };
        // They are called in this order, so what was just recorded can be played.
        let mut streams = Vec::new();
        if let (Some((format, channel, count)), Some(work)) = (input, recording) {
            streams.push(self.record(format.sample_format(), *channel, *count, work)?);
        }
        if let (Some((format, channels, count)), Some(work)) = (output, playing) {
            streams.push(self.play(format.sample_format(), *channels, *count, work)?);
        }
        for stream in &streams {
            stream.play().map_err(|error| explain(&error))?;
        }
        Ok(Running {
            streams,
            health: Arc::clone(self.health),
            beats: self.beats,
            last: (0, Instant::now()),
        })
    }

    fn config(&self, count: usize) -> StreamConfig {
        StreamConfig {
            channels: count as u16,
            sample_rate: self.rate,
            buffer_size: self.size,
        }
    }

    fn record(
        &self,
        format: SampleFormat,
        channel: usize,
        count: usize,
        mut work: Recording,
    ) -> Result<cpal::Stream, Error> {
        let rate = f64::from(self.rate);
        let beats = Arc::clone(&self.beats);
        let callback = move |data: &Data, info: &InputCallbackInfo| {
            beats.fetch_add(1, Relaxed);
            let time = info.timestamp();
            // From the capture of the first sample, but the last is the one that
            // has just arrived.
            let delay = time.callback.duration_since(time.capture).as_secs_f64();
            let delay = (delay - (data.len() / count) as f64 / rate).max(0.0);
            let place = (channel, count);
            match format {
                SampleFormat::I16 => take::<i16>(data, place, &mut work, delay),
                SampleFormat::I24 => take::<I24>(data, place, &mut work, delay),
                SampleFormat::I32 => take::<i32>(data, place, &mut work, delay),
                SampleFormat::F32 => take::<f32>(data, place, &mut work, delay),
                SampleFormat::F64 => take::<f64>(data, place, &mut work, delay),
                _ => {}
            }
        };
        let stream = self.device.build_input_stream_raw(
            self.config(count),
            format,
            callback,
            self.watch(),
            None,
        );
        stream.map_err(|error| explain(&error))
    }

    fn play(
        &self,
        format: SampleFormat,
        channels: [usize; 2],
        count: usize,
        mut work: Playing,
    ) -> Result<cpal::Stream, Error> {
        let rate = f64::from(self.rate);
        let beats = Arc::clone(&self.beats);
        let callback = move |data: &mut Data, info: &OutputCallbackInfo| {
            beats.fetch_add(1, Relaxed);
            let time = info.timestamp();
            let delay = time.playback.duration_since(time.callback).as_secs_f64();
            let place = (channels, count);
            match format {
                SampleFormat::I16 => make::<i16>(data, place, &mut work, delay, rate),
                SampleFormat::I24 => make::<I24>(data, place, &mut work, delay, rate),
                SampleFormat::I32 => make::<i32>(data, place, &mut work, delay, rate),
                SampleFormat::F32 => make::<f32>(data, place, &mut work, delay, rate),
                SampleFormat::F64 => make::<f64>(data, place, &mut work, delay, rate),
                _ => {}
            }
        };
        let stream = self.device.build_output_stream_raw(
            self.config(count),
            format,
            callback,
            self.watch(),
            None,
        );
        stream.map_err(|error| explain(&error))
    }

    /// What to do when the driver reports something. It wants to be opened again
    /// after a change in its own window, which is the same as a new rate.
    fn watch(&self) -> impl FnMut(cpal::Error) + Send + 'static {
        let (health, rate, started) = (Arc::clone(self.health), self.rate, Instant::now());
        move |error| match error.kind() {
            ErrorKind::Xrun => health.dropout(),
            ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged => {}
            ErrorKind::StreamInvalidated => {
                if started.elapsed() > SETTLE {
                    health.new_rate.store(rate, Relaxed);
                }
            }
            _ => health.lost.store(true, Relaxed),
        }
    }
}

/// Hands over one of the channels that were recorded.
fn take<T: SizedSample>(
    data: &Data,
    (channel, count): (usize, usize),
    work: &mut Recording,
    delay: f64,
) where
    f32: FromSample<T>,
{
    let frames = data.as_slice::<T>().unwrap_or_default().chunks_exact(count);
    work.take(frames.map(|frame| f32::from_sample_(frame[channel])), delay);
}

/// Makes what is played on the chosen channels, and silence on the others.
fn make<T: SizedSample + FromSample<f32>>(
    data: &mut Data,
    (channels, count): ([usize; 2], usize),
    work: &mut Playing,
    mut delay: f64,
    rate: f64,
) {
    let samples = data.as_slice_mut::<T>().unwrap_or_default();
    for block in samples.chunks_mut(LONGEST * count) {
        let (left, right) = work.make(block.len() / count, delay);
        delay += left.len() as f64 / rate;
        for (frame, (left, right)) in block.chunks_exact_mut(count).zip(left.iter().zip(right)) {
            frame.fill(T::EQUILIBRIUM);
            for (channel, level) in levels(channels, *left, *right) {
                frame[channel] = T::from_sample_(level.clamp(-1.0, LOUDEST));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_scale_never_wraps_around() {
        for (level, expected) in [(1.0_f32, 1.0), (-1.0, -1.0), (0.5, 0.5), (0.0, 0.0)] {
            let level = level.clamp(-1.0, LOUDEST);
            let back = [
                f32::from_sample_(i16::from_sample_(level)),
                f32::from_sample_(I24::from_sample_(level)),
                f32::from_sample_(i32::from_sample_(level)),
            ];
            for level in back {
                assert!((level - expected).abs() < 1e-4, "{level} is not {expected}");
            }
        }
    }

    #[test]
    fn a_choice_is_about_one_driver_or_none() {
        let input = |device: &str| Choice {
            device: device.to_owned(),
            channels: [0],
        };
        let output = |device: &str| Choice {
            device: device.to_owned(),
            channels: [0, 1],
        };
        let (a, b) = (input("asio:A"), output("asio:A"));
        assert_eq!(driver(Some(&a), Some(&b)), Ok(Some("A".to_owned())));
        assert_eq!(driver(Some(&a), None), Ok(Some("A".to_owned())));
        assert_eq!(driver(None, Some(&b)), Ok(Some("A".to_owned())));
        let (c, d) = (input("{0.0.1}"), output("{0.0.0}"));
        assert_eq!(driver(Some(&c), Some(&d)), Ok(None));
        assert_eq!(driver(Some(&c), None), Ok(None));
        for (input, output) in [(&a, &d), (&c, &b), (&a, &output("asio:B"))] {
            assert!(driver(Some(input), Some(output)).is_err());
        }
    }
}
