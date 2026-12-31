//! Backend for systems where input and output are devices of their own.

use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::device::choices;
use crate::duplex::Health;
use crate::{Callback, Config, Error, Event, Format, Ports, Stats};

#[cfg(target_os = "macos")]
#[path = "coreaudio.rs"]
mod system;
#[cfg(windows)]
#[path = "windows.rs"]
mod system;

pub(crate) use system::ports;

/// Bluetooth headsets can take seconds to change over to recording.
const START_TIMEOUT: Duration = Duration::from_secs(8);

/// An open connection that plays silence until started.
pub struct Connection(Stream);

impl Connection {
    /// Opens the chosen devices, and no others. Waits until they ask for audio,
    /// which can take seconds.
    pub fn open(config: &Config) -> Result<Self, Error> {
        let (input, output) = choices(config)?;
        let health = Arc::<Health>::default();
        let devices = system::Devices::open(input, output, config.buffer_size, &health)?;
        let mut stream = Stream {
            devices,
            health,
            format: Format {
                sample_rate: 0,
                buffer_size: 0,
            },
            reported_loss: false,
            reported_panic: false,
            reported_rate: false,
        };
        stream.wait_for_format()?;
        Ok(Self(stream))
    }

    /// What the output runs at, or the input if there is no output. Build the
    /// callback for this rate.
    #[must_use]
    pub fn format(&self) -> Format {
        self.0.format
    }

    /// Hands the callback to the audio thread.
    #[must_use]
    pub fn start(self, callback: Callback) -> Stream {
        self.0.health.shared.start(callback);
        self.0
    }
}

/// Running audio. Dropping it stops the audio, then frees the callback on the
/// dropping thread.
pub struct Stream {
    /// Stops the devices when dropped.
    #[expect(dead_code, reason = "only dropped")]
    devices: system::Devices,
    health: Arc<Health>,
    format: Format,
    reported_loss: bool,
    reported_panic: bool,
    reported_rate: bool,
}

impl Stream {
    /// Current health.
    #[must_use]
    pub fn stats(&self) -> Stats {
        let shared = &self.health.shared;
        // In steps that are worth showing, as the estimate always moves a bit.
        let tenths = (self.health.delay() * 10_000.0).round().max(0.0);
        Stats {
            format: shared.format().unwrap_or(self.format),
            latency: Duration::from_micros(tenths as u64 * 100),
            load: shared.load(),
            xruns: shared.xruns.load(Relaxed),
            heard: shared.heard(),
        }
    }

    /// The next thing that went wrong, if any. Call it regularly, for example
    /// once per UI frame.
    pub fn poll_event(&mut self) -> Option<Event> {
        let new = |flag: bool, reported: &mut bool| flag && !std::mem::replace(reported, flag);
        if new(self.health.lost.load(Relaxed), &mut self.reported_loss) {
            return Some(Event::ServerShutdown);
        }
        let panicked = self.health.shared.panicked.load(Relaxed);
        if new(panicked, &mut self.reported_panic) {
            return Some(Event::CallbackPanicked);
        }
        let rate = self.health.new_rate.load(Relaxed);
        new(rate > 0, &mut self.reported_rate).then_some(Event::SampleRateChanged(rate))
    }

    /// Lists the ports that can be chosen in [`Config`].
    #[must_use]
    pub fn ports(&self) -> Ports {
        ports().unwrap_or_default()
    }

    /// Stops the audio and returns the callback, so that it can be started
    /// again on other ports. Returns `None` if it panicked.
    #[must_use]
    pub fn stop(self) -> Option<Callback> {
        let shared = &self.health.shared;
        let callback = shared.stop();
        callback.filter(|_| !shared.panicked.load(Relaxed))
    }

    fn wait_for_format(&mut self) -> Result<(), Error> {
        let start = Instant::now();
        while start.elapsed() < START_TIMEOUT && !self.health.lost.load(Relaxed) {
            if let Some(format) = self.health.shared.format() {
                self.format = format;
                return Ok(());
            }
            sleep(Duration::from_millis(1));
        }
        Err(Error::NotRunning)
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // Frees it here and not on an audio thread, which may be the last to go.
        drop(self.health.shared.stop());
    }
}
