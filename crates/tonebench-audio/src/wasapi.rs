//! Windows, through WASAPI's shared mode.
//!
//! Shared mode has blocks of 10 ms by default, but drivers that can do less say
//! so through `IAudioClient3`, down to about 3 ms, without taking the device away
//! from other programs. Inputs are opened raw where possible: what Windows does to
//! make speech clearer ruins a guitar.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, channel};
use std::thread::{JoinHandle, sleep, spawn};
use std::time::{Duration, Instant};

use thread_priority::windows::{
    WinAPIThreadPriority, set_winapi_thread_priority, thread_native_id,
};
use wasapi::{
    AudioClient, AudioClientProperties, Device, DeviceEnumerator, DeviceState, Direction, Handle,
    SampleType, StreamMode, StreamOption, TimingMode, WasapiError, WaveFormat, initialize_mta,
};

use crate::device::{self, Choice, Found, block_size};
use crate::duplex::{Health, LONGEST, Playing, Recording, connect};
use crate::layout::{Layout, Sample};
use crate::{Error, Ports};

/// Blocks waiting to be played. One is being played while the next is made.
const QUEUED: u32 = 2;
/// How often to look whether to stop, or whether the device has gone, in ms.
const WAIT: u32 = 100;
/// Time without any sound after which a device that was working is given up.
const PATIENCE: Duration = Duration::from_secs(2);
/// A device whose settings were changed takes a moment to come back.
const SETTLE: Duration = Duration::from_millis(300);

// From winerror.h and audioclient.h.
const E_ACCESSDENIED: u32 = 0x8007_0005;
const E_NOTFOUND: u32 = 0x8007_0490;
const AUDCLNT_E_DEVICE_INVALIDATED: u32 = 0x8889_0004;
const AUDCLNT_E_DEVICE_IN_USE: u32 = 0x8889_000A;
const AUDCLNT_E_SERVICE_NOT_RUNNING: u32 = 0x8889_0010;

pub(crate) fn ports() -> Result<Ports, Error> {
    // It does not matter if this thread has already chosen another way.
    let _ = initialize_mta();
    let list = |direction| {
        let devices = find_all(direction).map_err(|error| explain(&error))?;
        let input = matches!(direction, Direction::Capture);
        Ok(device::ports(&devices, input))
    };
    Ok(Ports {
        inputs: list(Direction::Capture)?,
        outputs: list(Direction::Render)?,
    })
}

/// Everything plugged in, beginning with the player's default device.
fn find_all(direction: Direction) -> Result<Vec<Found>, WasapiError> {
    let enumerator = DeviceEnumerator::new()?;
    let default = enumerator.get_default_device(direction);
    let default = default.and_then(|device| device.get_id()).ok();
    let collection = enumerator.get_device_collection(direction)?;
    let mut devices = Vec::new();
    for index in 0..collection.get_nbr_devices()? {
        // One that has just been unplugged must not hide the others.
        let device = collection.get_device_at_index(index);
        if let Some(device) = device.ok().and_then(|device| describe(&device).ok()) {
            devices.push(device);
        }
    }
    devices.sort_by_key(|device| Some(&device.id) != default.as_ref());
    Ok(devices)
}

fn describe(device: &Device) -> Result<Found, WasapiError> {
    // The first way does not have to open the device.
    let format = device
        .get_device_format()
        .or_else(|_| device.get_iaudioclient()?.get_mixformat())?;
    Ok(Found {
        id: device.get_id()?,
        name: device.get_friendlyname()?,
        channels: format.get_nchannels().into(),
    })
}

fn code(error: &WasapiError) -> u32 {
    match error {
        WasapiError::Windows(error) => error.code().0.cast_unsigned(),
        _ => 0,
    }
}

fn explain(error: &WasapiError) -> Error {
    match code(error) {
        E_ACCESSDENIED => Error::PermissionDenied,
        AUDCLNT_E_DEVICE_IN_USE => Error::Busy,
        AUDCLNT_E_SERVICE_NOT_RUNNING => {
            Error::ServerUnavailable("Windows Audio is not running".to_owned())
        }
        _ => Error::Refused(error.to_string()),
    }
}

/// Running threads, one for each device.
pub(crate) struct Devices {
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Devices {
    /// Starts the chosen devices.
    pub(crate) fn open(
        input: Option<Choice<1>>,
        output: Option<Choice<2>>,
        buffer: Option<u32>,
        health: &Arc<Health>,
    ) -> Result<Self, Error> {
        let mut devices = Self {
            stop: Arc::default(),
            threads: Vec::new(),
        };
        // Dropped before `devices` if something fails, which ends the threads.
        let (give_recording, recording) = channel();
        let (give_playing, playing) = channel();
        let input = input.map(|choice| {
            let [channel] = choice.channels;
            devices.spawn(
                choice,
                Direction::Capture,
                buffer,
                health,
                move |device, stop| {
                    recording
                        .recv()
                        .map_or(Ok(()), |work| record(device, work, channel, stop))
                },
            )
        });
        let output = output.map(|choice| {
            let channels = choice.channels;
            devices.spawn(
                choice,
                Direction::Render,
                buffer,
                health,
                move |device, stop| {
                    playing
                        .recv()
                        .map_or(Ok(()), |work| play(device, work, channels, stop))
                },
            )
        });
        let rate = |opened: Option<Receiver<Result<u32, Error>>>| {
            let gone = |_| Err(Error::NotRunning);
            opened
                .map(|opened| opened.recv().unwrap_or_else(gone))
                .transpose()
        };
        let (recording, playing) = connect(rate(input)?, rate(output)?, health);
        // A thread that is no longer there has said why.
        if let Some(work) = recording {
            let _ = give_recording.send(work);
        }
        if let Some(work) = playing {
            let _ = give_playing.send(work);
        }
        Ok(devices)
    }

    /// Opens a device on a thread of its own, where all of it stays, and then
    /// does something with it. Its rate can be received once it is open.
    fn spawn<const N: usize>(
        &mut self,
        choice: Choice<N>,
        direction: Direction,
        buffer: Option<u32>,
        health: &Arc<Health>,
        work: impl FnOnce(&Opened, &AtomicBool) -> Result<(), WasapiError> + Send + 'static,
    ) -> Receiver<Result<u32, Error>> {
        let (tell, opened) = channel();
        let (stop, health) = (Arc::clone(&self.stop), Arc::clone(health));
        self.threads.push(spawn(move || {
            let _ = initialize_mta();
            let device = match Opened::new(&choice, direction, buffer) {
                Ok(device) => device,
                Err(error) => {
                    let _ = tell.send(Err(error));
                    return;
                }
            };
            let _ = tell.send(Ok(device.rate));
            let thread = thread_native_id();
            // Without it, there are only more dropouts while the PC is busy.
            let _ = set_winapi_thread_priority(thread, WinAPIThreadPriority::TimeCritical);
            if work(&device, &stop).is_err() {
                drop(device);
                find_out(&choice.device, &stop, &health);
            }
        }));
        opened
    }
}

impl Drop for Devices {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

/// Tells why a device stopped: it has gone, or its settings were changed.
fn find_out(id: &str, stop: &AtomicBool, health: &Health) {
    if stop.load(Relaxed) {
        return;
    }
    sleep(SETTLE);
    let rate = || -> Result<Option<u32>, WasapiError> {
        let device = DeviceEnumerator::new()?.get_device(id)?;
        if device.get_state()? != DeviceState::Active {
            return Ok(None);
        }
        let format = device.get_iaudioclient()?.get_mixformat()?;
        Ok(Some(format.get_samplespersec()))
    };
    match rate() {
        Ok(Some(rate)) => health.new_rate.store(rate, Relaxed),
        _ => health.lost.store(true, Relaxed),
    }
}

/// A device that is ready to start.
struct Opened {
    client: AudioClient,
    event: Handle,
    layout: Layout,
    rate: u32,
    /// Samples between two wake-ups.
    period: u32,
    /// Samples that fit in its buffer.
    capacity: u32,
    /// What the system and the hardware add, in seconds.
    latency: f64,
}

impl Opened {
    fn new<const N: usize>(
        choice: &Choice<N>,
        direction: Direction,
        buffer: Option<u32>,
    ) -> Result<Self, Error> {
        let enumerator = DeviceEnumerator::new().map_err(|error| explain(&error))?;
        let device = enumerator.get_device(&choice.device);
        let device = device.map_err(|_| choice.unavailable())?;
        let known = device.get_state().is_ok_and(|x| x == DeviceState::Active)
            && device.get_direction() == direction;
        if !known {
            return Err(choice.unavailable());
        }
        let explain = |error| match code(&error) {
            E_NOTFOUND | AUDCLNT_E_DEVICE_INVALIDATED => choice.unavailable(),
            _ => explain(&error),
        };
        let format = || device.get_iaudioclient()?.get_mixformat();
        let format = format().map_err(explain)?;
        let float = format.get_subformat().map_err(explain)? == SampleType::Float;
        let sample = Sample::choose(float, format.get_bitspersample());
        let layout = Layout {
            sample: sample.ok_or_else(|| Error::Refused("unknown sample format".to_owned()))?,
            channels: format.get_nchannels().into(),
        };
        choice.check(layout.channels)?;
        let small = initialize(&device, direction, &format, buffer);
        let (client, period) = small
            .or_else(|_| initialize_plainly(&device, direction, &format))
            .map_err(explain)?;
        let ready = || -> Result<_, WasapiError> {
            let event = client.set_get_eventhandle()?;
            let latency = client.get_stream_latency()?;
            Ok((event, client.get_buffer_size()?, latency as f64 / 1e7))
        };
        let (event, capacity, latency) = ready().map_err(explain)?;
        Ok(Self {
            client,
            event,
            layout,
            rate: format.get_samplespersec(),
            period,
            capacity,
            latency,
        })
    }

    fn buffer(&self) -> Vec<u8> {
        vec![0; self.capacity as usize * self.layout.frame()]
    }

    /// Waits until there may be something to do. A device that has gone does not
    /// always say so, which is why one without a block since `last` is asked.
    fn wait(&self, last: Option<Instant>) -> Result<bool, WasapiError> {
        let woken = self.event.wait_for_event(WAIT).is_ok();
        if !woken {
            self.client.get_current_padding()?;
        }
        if last.is_some_and(|last| last.elapsed() > PATIENCE) {
            return Err(WasapiError::EventTimeout);
        }
        Ok(woken)
    }
}

/// Without this, Windows may remove "noise" and level out loudness. Drivers that
/// cannot leave it out refuse, and then it stays.
fn ask_for_raw(client: &AudioClient, direction: Direction) {
    if direction == Direction::Capture {
        let raw = AudioClientProperties::new().set_option(StreamOption::Raw);
        let _ = client.set_properties(raw);
    }
}

/// Opens a device with blocks as small as wanted, if it can do them.
fn initialize(
    device: &Device,
    direction: Direction,
    format: &WaveFormat,
    buffer: Option<u32>,
) -> Result<(AudioClient, u32), WasapiError> {
    let mut client = device.get_iaudioclient()?;
    ask_for_raw(&client, direction);
    let can = client.get_shared_mode_engine_period(format)?;
    let wanted = buffer.unwrap_or(can.default);
    let period = block_size(wanted, can.fundamental, (can.min, can.max));
    client.initialize_shared_audio_stream(format, TimingMode::Events, period)?;
    Ok((client, period))
}

/// Opens a device with the blocks that it always has.
fn initialize_plainly(
    device: &Device,
    direction: Direction,
    format: &WaveFormat,
) -> Result<(AudioClient, u32), WasapiError> {
    let mut client = device.get_iaudioclient()?;
    ask_for_raw(&client, direction);
    let (period, _) = client.get_device_period()?;
    let mode = StreamMode::EventsShared {
        autoconvert: false,
        buffer_duration_hns: period * i64::from(QUEUED),
    };
    client.initialize_client(format, direction, mode, None)?;
    let samples = period * i64::from(format.get_samplespersec()) / 10_000_000;
    Ok((client, samples as u32))
}

/// The input's thread. Neither this nor the next one allocates, waits for
/// anything but the device, or frees once it has started.
fn record(
    device: &Opened,
    mut work: Recording,
    channel: usize,
    stop: &AtomicBool,
) -> Result<(), WasapiError> {
    let Opened { client, layout, .. } = device;
    let capture = client.get_audiocaptureclient()?;
    let mut buffer = device.buffer();
    let mut last = None;
    client.start_stream()?;
    while !stop.load(Relaxed) {
        if !device.wait(last)? {
            continue;
        }
        while capture.get_next_packet_size()?.unwrap_or(0) > 0 {
            let (frames, info) = capture.read_from_device(&mut buffer)?;
            // The flag has no meaning on the first one.
            if info.flags.data_discontinuity && last.is_some() {
                work.dropout();
            }
            last = Some(Instant::now());
            let bytes = &buffer[..frames as usize * layout.frame()];
            work.take(layout.pick(bytes, channel), device.latency);
        }
    }
    client.stop_stream()
}

/// The output's thread.
fn play(
    device: &Opened,
    mut work: Playing,
    channels: [usize; 2],
    stop: &AtomicBool,
) -> Result<(), WasapiError> {
    let Opened { client, layout, .. } = device;
    let render = client.get_audiorenderclient()?;
    let mut buffer = device.buffer();
    let mut last = None;
    let queued = (device.period * QUEUED).min(device.capacity);
    render.write_to_device(&buffer[..queued as usize * layout.frame()], None)?;
    client.start_stream()?;
    while !stop.load(Relaxed) {
        if !device.wait(last)? {
            continue;
        }
        last = Some(Instant::now());
        let mut waiting = client.get_current_padding()?;
        if waiting == 0 {
            work.dropout();
        }
        while waiting < queued {
            let frames = (queued - waiting).min(LONGEST as u32);
            let delay = f64::from(waiting) / f64::from(device.rate) + device.latency;
            let sides = work.make(frames as usize, delay);
            let bytes = &mut buffer[..frames as usize * layout.frame()];
            layout.place(bytes, channels, sides);
            render.write_to_device(bytes, None)?;
            waiting += frames;
        }
    }
    client.stop_stream()
}
