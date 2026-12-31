//! Windows, through WASAPI, or ASIO for devices that have a driver for it.

use std::sync::Arc;
#[cfg(feature = "asio")]
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use crate::Error;
#[cfg(feature = "asio")]
use crate::Ports;
use crate::device::Choice;
use crate::duplex::Health;

#[cfg(feature = "asio")]
#[path = "asio.rs"]
mod asio;
#[path = "wasapi.rs"]
mod wasapi;

#[cfg(not(feature = "asio"))]
pub(crate) use wasapi::ports;

/// Everything there is. The system's own devices come first, so that the player
/// decides about using ASIO.
#[cfg(feature = "asio")]
pub(crate) fn ports() -> Result<Ports, Error> {
    let shared = wasapi::ports();
    let direct = asio::ports();
    if direct.inputs.is_empty() && direct.outputs.is_empty() {
        return shared;
    }
    let mut ports = shared.unwrap_or_default();
    ports.inputs.extend(direct.inputs);
    ports.outputs.extend(direct.outputs);
    Ok(ports)
}

/// How many connections through the system's own mixer there are.
#[cfg(feature = "asio")]
static SHARED: AtomicU32 = AtomicU32::new(0);

/// Running devices, which stop when dropped.
#[expect(dead_code, reason = "only dropped")]
pub(crate) enum Devices {
    Shared(Shared),
    #[cfg(feature = "asio")]
    Direct(asio::Devices),
}

impl Devices {
    /// Starts the chosen devices.
    pub(crate) fn open(
        input: Option<Choice<1>>,
        output: Option<Choice<2>>,
        buffer: Option<u32>,
        health: &Arc<Health>,
    ) -> Result<Self, Error> {
        #[cfg(feature = "asio")]
        if let Some(driver) = asio::driver(input.as_ref(), output.as_ref())? {
            let devices = asio::Devices::open(driver, input, output, buffer, health)?;
            return Ok(Self::Direct(devices));
        }
        let counted = Counted::new();
        let devices = wasapi::Devices::open(input, output, buffer, health)?;
        Ok(Self::Shared(Shared(devices, counted)))
    }
}

/// The system's own devices.
#[expect(dead_code, reason = "only dropped")]
pub(crate) struct Shared(wasapi::Devices, Counted);

/// Adds to the number of connections until dropped.
struct Counted(());

impl Counted {
    fn new() -> Self {
        #[cfg(feature = "asio")]
        SHARED.fetch_add(1, Relaxed);
        Self(())
    }
}

#[cfg(feature = "asio")]
impl Drop for Counted {
    fn drop(&mut self) {
        SHARED.fetch_sub(1, Relaxed);
    }
}
