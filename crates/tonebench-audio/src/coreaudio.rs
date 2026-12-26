//! macOS, through Core Audio.

use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, ErrorKind, StreamConfig, SupportedBufferSize, SupportedStreamConfig};

use crate::device::{self, Choice, Found, levels};
use crate::duplex::{Health, LONGEST, connect};
use crate::{Error, Ports};

/// How long a device may take to change its settings.
const PATIENCE: Option<Duration> = Some(Duration::from_secs(3));

pub(crate) fn ports() -> Result<Ports, Error> {
    let host = cpal::default_host();
    let default = host.default_input_device();
    let inputs = host.input_devices().map_err(|error| explain(&error))?;
    let inputs = list(inputs, default.as_ref(), cpal::Device::default_input_config);
    let default = host.default_output_device();
    let outputs = host.output_devices().map_err(|error| explain(&error))?;
    let outputs = list(
        outputs,
        default.as_ref(),
        cpal::Device::default_output_config,
    );
    Ok(Ports {
        inputs: device::ports(&inputs, true),
        outputs: device::ports(&outputs, false),
    })
}

/// Everything that can be opened, beginning with the player's default device.
fn list(
    devices: impl Iterator<Item = cpal::Device>,
    default: Option<&cpal::Device>,
    format: impl Fn(&cpal::Device) -> Result<SupportedStreamConfig, cpal::Error>,
) -> Vec<Found> {
    let id = |device: &cpal::Device| Some(device.id().ok()?.id().to_owned());
    let default = default.and_then(id);
    let mut found: Vec<_> = devices
        .filter_map(|device| {
            Some(Found {
                id: id(&device)?,
                name: device.description().ok()?.name().to_owned(),
                channels: format(&device).ok()?.channels().into(),
            })
        })
        .collect();
    found.sort_by_key(|device| Some(&device.id) != default.as_ref());
    found
}

fn explain(error: &cpal::Error) -> Error {
    match error.kind() {
        ErrorKind::PermissionDenied => Error::PermissionDenied,
        ErrorKind::DeviceBusy => Error::Busy,
        ErrorKind::HostUnavailable => Error::ServerUnavailable(error.to_string()),
        _ => Error::Refused(error.to_string()),
    }
}

/// Running devices, which stop when dropped.
pub(crate) struct Devices(#[expect(dead_code, reason = "only dropped")] Vec<cpal::Stream>);

type Format = fn(&cpal::Device) -> Result<SupportedStreamConfig, cpal::Error>;

/// A chosen device and how to open it.
struct Chosen {
    device: cpal::Device,
    config: StreamConfig,
    format: Format,
}

impl Chosen {
    fn new<const N: usize>(
        choice: &Choice<N>,
        format: Format,
        buffer: Option<u32>,
    ) -> Result<Self, Error> {
        let devices = cpal::default_host().devices();
        let mut devices = devices.map_err(|error| explain(&error))?;
        let device = devices.find(|device| device.id().is_ok_and(|id| id.id() == choice.device));
        let device = device.ok_or_else(|| choice.unavailable())?;
        let found = format(&device).map_err(|_| choice.unavailable())?;
        choice.check(found.channels().into())?;
        let buffer_size = match (buffer, found.buffer_size()) {
            (Some(wanted), &SupportedBufferSize::Range { min, max }) => {
                BufferSize::Fixed(device::block_size(wanted, 1, (min, max)))
            }
            _ => BufferSize::Default,
        };
        let config = StreamConfig {
            channels: found.channels(),
            sample_rate: found.sample_rate(),
            buffer_size,
        };
        Ok(Self {
            device,
            config,
            format,
        })
    }

    /// What to do when the device reports something. Dropouts are reported on
    /// the audio thread, the others are not.
    fn watch(&self, health: &Arc<Health>) -> impl FnMut(cpal::Error) + Send + 'static {
        let (device, health) = (self.device.clone(), Arc::clone(health));
        let format = self.format;
        move |error| match error.kind() {
            ErrorKind::Xrun => health.dropout(),
            ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged => {}
            ErrorKind::StreamInvalidated => match format(&device) {
                Ok(format) => health.new_rate.store(format.sample_rate(), Relaxed),
                Err(_) => health.lost.store(true, Relaxed),
            },
            _ => health.lost.store(true, Relaxed),
        }
    }
}

impl Devices {
    /// Starts the chosen devices.
    pub(crate) fn open(
        input: Option<Choice<1>>,
        output: Option<Choice<2>>,
        buffer: Option<u32>,
        health: &Arc<Health>,
    ) -> Result<Self, Error> {
        let prepare_input = |choice| {
            let format = cpal::Device::default_input_config;
            Ok((Chosen::new(&choice, format, buffer)?, choice.channels))
        };
        let prepare_output = |choice| {
            let format = cpal::Device::default_output_config;
            Ok((Chosen::new(&choice, format, buffer)?, choice.channels))
        };
        let input = input.map(prepare_input).transpose()?;
        let output = output.map(prepare_output).transpose()?;
        let (recording, playing) = connect(
            input.as_ref().map(|(chosen, _)| chosen.config.sample_rate),
            output.as_ref().map(|(chosen, _)| chosen.config.sample_rate),
            health,
        );
        let mut streams = Vec::new();
        if let (Some((chosen, channels)), Some(mut work)) = (output, playing) {
            let count = usize::from(chosen.config.channels);
            let stream = chosen.device.build_output_stream(
                chosen.config,
                move |samples: &mut [f32], info: &cpal::OutputCallbackInfo| {
                    let time = info.timestamp();
                    let delay = time.playback.duration_since(time.callback);
                    let mut delay = delay.as_secs_f64();
                    for block in samples.chunks_mut(LONGEST * count) {
                        let (left, right) = work.make(block.len() / count, delay);
                        let sides = left.iter().zip(right);
                        for (frame, (left, right)) in block.chunks_exact_mut(count).zip(sides) {
                            frame.fill(0.0);
                            for (channel, level) in levels(channels, *left, *right) {
                                frame[channel] = level;
                            }
                        }
                        delay += left.len() as f64 / f64::from(chosen.config.sample_rate);
                    }
                },
                chosen.watch(health),
                PATIENCE,
            );
            streams.push(stream.map_err(|error| explain(&error))?);
        }
        if let (Some((chosen, [channel])), Some(mut work)) = (input, recording) {
            let count = usize::from(chosen.config.channels);
            let rate = f64::from(chosen.config.sample_rate);
            let stream = chosen.device.build_input_stream(
                chosen.config,
                move |samples: &[f32], info: &cpal::InputCallbackInfo| {
                    let frames = samples.chunks_exact(count);
                    let time = info.timestamp();
                    // From the capture of the first sample, but the last is the
                    // one that has just arrived.
                    let delay = time.callback.duration_since(time.capture).as_secs_f64();
                    let delay = (delay - frames.len() as f64 / rate).max(0.0);
                    work.take(frames.map(|frame| frame[channel]), delay);
                },
                chosen.watch(health),
                PATIENCE,
            );
            streams.push(stream.map_err(|error| explain(&error))?);
        }
        for stream in &streams {
            stream.play().map_err(|error| explain(&error))?;
        }
        Ok(Self(streams))
    }
}
