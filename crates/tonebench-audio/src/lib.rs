//! Live audio input and output.
//!
//! Opening is split in two because an audio callback is built for one sample
//! rate, which is only certain once the server is running us:
//!
//! 1. [`Connection::open`] joins the audio server and plays silence.
//! 2. Read [`Connection::format`] and build the callback for it.
//! 3. [`Connection::start`] hands the callback to the audio thread.
//!
//! Only the ports named in [`Config`] are ever connected. Linux uses JACK,
//! which `PipeWire` provides; other platforms return [`Error::Unsupported`].
//!
//! Opening, listing and stopping talk to the server and may block for a while,
//! so keep them off the UI thread. [`Stream::stats`] and
//! [`Stream::poll_event`] return at once.

use std::time::Duration;

mod ports;

#[cfg(target_os = "linux")]
#[path = "jack.rs"]
mod backend;
#[cfg(not(target_os = "linux"))]
#[path = "unsupported.rs"]
mod backend;
#[cfg(target_os = "linux")]
mod worker;

pub use backend::{Connection, Stream};
pub use ports::{Port, Ports};

/// Processes the left and right channels in place on the audio thread. Both
/// start out holding the mono input. The length can change from call to call.
pub type Callback = Box<dyn FnMut(&mut [f32], &mut [f32]) + Send>;

/// What to open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// Name shown to other audio software. The server may add a suffix.
    pub client_name: String,
    /// [`Port::id`] to record from, or `None` to leave the input unconnected.
    pub input: Option<String>,
    /// Left and right [`Port::id`] to play to, or `None` to leave the outputs
    /// unconnected.
    pub output: Option<[String; 2]>,
}

/// What the server is running at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    /// Samples per second.
    pub sample_rate: u32,
    /// Samples per callback. This can change at any time.
    pub buffer_size: u32,
}

/// Health of a running stream.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    /// Current format.
    pub format: Format,
    /// Delay from the input connector to the output connector as reported by
    /// the server. Unconnected sides count as zero.
    pub latency: Duration,
    /// Recent peak share of the available time used by the callback. At 1.0
    /// the callback alone is too slow to keep up.
    pub load: f32,
    /// Dropouts reported by the server since opening, whoever caused them.
    pub xruns: u32,
}

/// Something that makes a stream unusable. Each is reported once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The audio server went away. Open a new connection.
    ServerShutdown,
    /// The rate is now this. The callback still runs, but was built for the
    /// old rate; open a new connection.
    SampleRateChanged(u32),
    /// The callback panicked and has been replaced by silence.
    CallbackPanicked,
}

/// Why audio could not be opened.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// This platform has no audio backend.
    #[error("live audio is not supported on this platform yet")]
    Unsupported,
    /// No audio server could be reached.
    #[error("cannot reach the audio server: {0}")]
    ServerUnavailable(String),
    /// The server is reachable but never asked for audio.
    #[error("the audio server is not running audio")]
    NotRunning,
    /// The chosen port is gone, or is not an audio port of the right direction.
    #[error("audio port `{0}` is not available")]
    PortUnavailable(String),
    /// The input would hear the output.
    #[error("recording from `{0}` would feed the output back into the input")]
    Feedback(String),
    /// The server refused something.
    #[error("the audio server refused the request: {0}")]
    Refused(String),
}

/// Lists the ports that can be chosen in [`Config`].
///
/// Prefer [`Stream::ports`] while a stream is open; it leaves out our own.
pub fn ports() -> Result<Ports, Error> {
    backend::ports()
}
