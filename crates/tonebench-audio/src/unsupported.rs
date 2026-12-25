//! Stand-in for platforms without a backend.

use std::convert::Infallible;

use crate::{Callback, Config, Error, Event, Format, Ports, Stats};

pub(crate) fn ports() -> Result<Ports, Error> {
    Err(Error::Unsupported)
}

/// An open connection that plays silence until started.
#[derive(Debug)]
pub struct Connection(Infallible);

impl Connection {
    /// Always fails on this platform.
    pub fn open(_: &Config) -> Result<Self, Error> {
        Err(Error::Unsupported)
    }

    /// What the server is running at.
    #[must_use]
    pub fn format(&self) -> Format {
        match self.0 {}
    }

    /// Hands the callback to the audio thread.
    #[must_use]
    pub fn start(self, _: Callback) -> Stream {
        match self.0 {}
    }
}

/// Running audio. Dropping it stops the audio.
#[derive(Debug)]
pub struct Stream(Infallible);

impl Stream {
    /// Current health.
    #[must_use]
    pub fn stats(&self) -> Stats {
        match self.0 {}
    }

    /// The next thing that went wrong, if any.
    pub fn poll_event(&mut self) -> Option<Event> {
        match self.0 {}
    }

    /// Lists the ports that can be chosen, without our own.
    #[must_use]
    pub fn ports(&self) -> Ports {
        match self.0 {}
    }

    /// Stops the audio and returns the callback.
    #[must_use]
    pub fn stop(self) -> Option<Callback> {
        match self.0 {}
    }
}
