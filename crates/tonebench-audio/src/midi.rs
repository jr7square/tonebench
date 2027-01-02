//! Live MIDI input.
//!
//! Uses `midir` for cross-platform MIDI input (ALSA on Linux, CoreMIDI on macOS,
//! WinMM on Windows). Opening and listing can talk to the OS MIDI subsystem, so
//! keep them off the UI thread.

#[cfg(feature = "midi")]
use std::sync::Arc;

#[cfg(feature = "midi")]
use midir::{Ignore, MidiInput, MidiInputConnection};

/// A MIDI input port that can be listened to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MidiPort {
    /// Stable backend identifier, kept in settings.
    pub id: String,
    /// Human-readable port name.
    pub name: String,
}

/// Why MIDI input could not be listed or opened.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MidiError {
    /// Standalone MIDI input was not enabled in this build.
    #[error("standalone MIDI input is not enabled")]
    Unsupported,
    /// The OS MIDI subsystem could not be reached.
    #[error("cannot open MIDI: {0}")]
    Init(String),
    /// The chosen MIDI port is not plugged in or no longer exists.
    #[error("MIDI port `{0}` is not available")]
    PortUnavailable(String),
    /// Connecting to the MIDI port failed.
    #[error("cannot connect to MIDI port: {0}")]
    Connect(String),
}

/// Lists available MIDI input ports.
#[cfg(feature = "midi")]
pub fn ports(client_name: &str) -> Result<Vec<MidiPort>, MidiError> {
    let midi_in =
        MidiInput::new(client_name).map_err(|error| MidiError::Init(error.to_string()))?;
    let mut found = Vec::new();
    for port in midi_in.ports() {
        let Ok(name) = midi_in.port_name(&port) else {
            continue;
        };
        if name.starts_with(client_name) {
            continue;
        }
        found.push(MidiPort {
            id: port.id(),
            name,
        });
    }
    Ok(found)
}

/// Lists available MIDI input ports.
#[cfg(not(feature = "midi"))]
pub fn ports(_client_name: &str) -> Result<Vec<MidiPort>, MidiError> {
    Err(MidiError::Unsupported)
}

/// Active MIDI input connection(s). Dropping closes them cleanly.
pub struct MidiStream {
    #[cfg(feature = "midi")]
    _connections: Vec<MidiInputConnection<()>>,
}

impl MidiStream {
    /// Opens one MIDI input port matching `port_id` (by stable ID or port name).
    #[cfg(feature = "midi")]
    pub fn open<F>(client_name: &str, port_id: &str, mut callback: F) -> Result<Self, MidiError>
    where
        F: FnMut(u64, &[u8]) + Send + 'static,
    {
        let mut midi_in =
            MidiInput::new(client_name).map_err(|error| MidiError::Init(error.to_string()))?;
        midi_in.ignore(Ignore::All);
        let ports = midi_in.ports();
        let target = ports
            .iter()
            .find(|port| port.id() == port_id)
            .or_else(|| {
                ports
                    .iter()
                    .find(|port| midi_in.port_name(port).is_ok_and(|name| name == port_id))
            })
            .cloned()
            .ok_or_else(|| MidiError::PortUnavailable(port_id.to_owned()))?;
        let connection = midi_in
            .connect(
                &target,
                "tonebench-midi-in",
                move |timestamp, bytes, ()| callback(timestamp, bytes),
                (),
            )
            .map_err(|error| MidiError::Connect(error.to_string()))?;
        Ok(Self {
            _connections: vec![connection],
        })
    }

    /// Opens one MIDI input port matching `port_id`.
    #[cfg(not(feature = "midi"))]
    pub fn open<F>(_client_name: &str, _port_id: &str, _callback: F) -> Result<Self, MidiError>
    where
        F: FnMut(u64, &[u8]) + Send + 'static,
    {
        Err(MidiError::Unsupported)
    }

    /// Opens every currently available MIDI input port (ignoring our own).
    /// Returns the opened stream and how many ports were connected.
    #[cfg(feature = "midi")]
    pub fn open_all<F>(client_name: &str, callback: F) -> Result<(Self, usize), MidiError>
    where
        F: Fn(u64, &[u8]) + Send + Sync + 'static,
    {
        let list = ports(client_name)?;
        let callback = Arc::new(callback);
        let mut connections = Vec::new();
        for port in list {
            let mut midi_in = match MidiInput::new(client_name) {
                Ok(midi_in) => midi_in,
                Err(_) => continue,
            };
            midi_in.ignore(Ignore::All);
            let Some(target) = midi_in.find_port_by_id(&port.id) else {
                continue;
            };
            let cb = Arc::clone(&callback);
            if let Ok(connection) = midi_in.connect(
                &target,
                "tonebench-midi-in",
                move |timestamp, bytes, ()| cb(timestamp, bytes),
                (),
            ) {
                connections.push(connection);
            }
        }
        let count = connections.len();
        Ok((
            Self {
                _connections: connections,
            },
            count,
        ))
    }

    /// Opens every currently available MIDI input port.
    #[cfg(not(feature = "midi"))]
    pub fn open_all<F>(_client_name: &str, _callback: F) -> Result<(Self, usize), MidiError>
    where
        F: Fn(u64, &[u8]) + Send + Sync + 'static,
    {
        Err(MidiError::Unsupported)
    }
}
