//! Asks the audio server for a small buffer, for this process only.
//!
//! `PipeWire` reads the wanted buffer from an environment variable when a
//! client opens. A running process cannot safely change its own environment, so
//! the program starts itself again with the variable set.

use std::{ffi::OsString, io};

const SERVER_VARIABLE: &str = "PIPEWIRE_LATENCY";
/// Tells that we set [`SERVER_VARIABLE`], rather than the player.
const OUR_VARIABLE: &str = "TONEBENCH_BUFFER";
/// `PipeWire` wants a duration, written as samples at some rate.
#[cfg(target_os = "linux")]
const RATE: u32 = 48_000;

/// What this process has asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Nothing; the server decides.
    None,
    /// This many samples, from our settings.
    Ours(u32),
    /// Something the player set outside, which is respected.
    Theirs(String),
}

impl Request {
    /// Reads the environment.
    #[must_use]
    pub fn current() -> Self {
        Self::from_variables(
            std::env::var(SERVER_VARIABLE).ok(),
            std::env::var(OUR_VARIABLE).ok(),
        )
    }

    fn from_variables(server: Option<String>, ours: Option<String>) -> Self {
        match (server, ours.and_then(|text| text.parse().ok())) {
            (Some(_), Some(samples)) => Self::Ours(samples),
            (Some(text), None) => Self::Theirs(text),
            (None, _) => Self::None,
        }
    }
}

/// Starts the program again, asking for `buffer` samples. Only returns if that
/// fails.
///
/// Call it at launch only while [`Request::current`] is [`Request::None`]. The
/// new process then sees something else, so this cannot loop.
#[cfg(target_os = "linux")]
pub fn relaunch(buffer: u32, arguments: impl IntoIterator<Item = OsString>) -> io::Error {
    use std::os::unix::process::CommandExt as _;
    match std::env::current_exe() {
        Ok(program) => std::process::Command::new(program)
            .args(arguments)
            .env(SERVER_VARIABLE, format!("{buffer}/{RATE}"))
            .env(OUR_VARIABLE, buffer.to_string())
            .exec(),
        Err(error) => error,
    }
}

/// Not needed where `PipeWire` is not used.
#[cfg(not(target_os = "linux"))]
pub fn relaunch(_buffer: u32, _arguments: impl IntoIterator<Item = OsString>) -> io::Error {
    io::ErrorKind::Unsupported.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respects_what_the_player_set() {
        let request = |server: Option<&str>, ours: Option<&str>| {
            Request::from_variables(server.map(str::to_owned), ours.map(str::to_owned))
        };
        assert_eq!(request(None, None), Request::None);
        assert_eq!(request(Some("128/48000"), Some("128")), Request::Ours(128));
        let theirs = Request::Theirs("32/96000".to_owned());
        assert_eq!(request(Some("32/96000"), None), theirs);
    }
}
