//! JACK backend.

use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::thread::sleep;
use std::time::{Duration, Instant};

use jack::{
    AsyncClient, AudioIn, AudioOut, Client, ClientOptions, Control, LatencyType,
    NotificationHandler, PortFlags, ProcessHandler, ProcessScope, Unowned,
};

use crate::worker::{Shared, Worker};
use crate::{Callback, Config, Error, Event, Format, Port, Ports, Stats, ports::channel_name};

/// Waking a sleeping USB interface can take more than a second.
const START_TIMEOUT: Duration = Duration::from_secs(5);

/// PipeWire 1.6.12 sometimes crashes if a client is closed right after its audio
/// stopped, as its data thread may still be finishing. Out of thousands of
/// closes, a pause of 10 ms already made that about 20 times rarer.
const CLOSE_DELAY: Duration = Duration::from_millis(50);

pub(crate) fn ports() -> Result<Ports, Error> {
    Ok(list(&connect("tonebench-ports")?))
}

fn connect(name: &str) -> Result<Client, Error> {
    match Client::new(name, ClientOptions::NO_START_SERVER) {
        Ok((client, _)) => Ok(client),
        Err(error) => Err(Error::ServerUnavailable(error.to_string())),
    }
}

fn refused(error: jack::Error) -> Error {
    Error::Refused(error.to_string())
}

fn split(id: &str) -> (&str, &str) {
    id.split_once(':').unwrap_or(("", id))
}

/// Lists other clients' ports.
fn list(client: &Client) -> Ports {
    // Seen from the server, a microphone is an output.
    let list = |direction| {
        let ids = client.ports(None, Some(jack::jack_sys::FLOAT_MONO_AUDIO), direction);
        let ports = ids.into_iter().filter_map(|id| {
            let (device, port) = split(&id);
            let flags = client.port_by_name(&id)?.flags().ok()?;
            (device != client.name()).then(|| Port {
                device: device.to_owned(),
                channel: channel_name(port),
                physical: flags.contains(PortFlags::IS_PHYSICAL),
                id: id.clone(),
            })
        });
        ports.collect()
    };
    Ports {
        inputs: list(PortFlags::IS_OUTPUT),
        outputs: list(PortFlags::IS_INPUT),
    }
}

/// Refuses choices that do not exist or would feed back.
fn check(config: &Config, client: &Client) -> Result<(), Error> {
    let ports = list(client);
    let outputs = config.output.as_ref().map_or(&[][..], |ids| ids);
    if let Some(input) = &config.input {
        let (device, port) = split(input);
        let hears_output =
            port.starts_with("monitor_") && outputs.iter().any(|output| split(output).0 == device);
        if device == client.name() || hears_output {
            return Err(Error::Feedback(input.clone()));
        }
        find(&ports.inputs, input)?;
    }
    outputs.iter().try_for_each(|id| find(&ports.outputs, id))
}

fn find(ports: &[Port], id: &str) -> Result<(), Error> {
    if ports.iter().any(|port| port.id == id) {
        Ok(())
    } else {
        Err(Error::PortUnavailable(id.to_owned()))
    }
}

struct Notifications(Arc<Shared>);

impl NotificationHandler for Notifications {
    fn xrun(&mut self, _: &Client) -> Control {
        self.0.xruns.fetch_add(1, Relaxed);
        Control::Continue
    }
}

struct Process {
    input: jack::Port<AudioIn>,
    left: jack::Port<AudioOut>,
    right: jack::Port<AudioOut>,
    worker: Worker,
}

impl ProcessHandler for Process {
    fn process(&mut self, client: &Client, scope: &ProcessScope) -> Control {
        self.worker.run(
            client.sample_rate(),
            self.input.as_slice(scope),
            self.left.as_mut_slice(scope),
            self.right.as_mut_slice(scope),
        );
        Control::Continue
    }
}

type Active = AsyncClient<Notifications, Process>;

/// An open connection that plays silence until started.
pub struct Connection(Stream);

impl Connection {
    /// Joins the audio server and connects the chosen ports, and no others.
    /// Waits until the server asks for audio, which can take seconds.
    pub fn open(config: &Config) -> Result<Self, Error> {
        let client = connect(&config.client_name)?;
        check(config, &client)?;

        let input = client.register_port("input", AudioIn::default());
        let input = input.map_err(refused)?;
        let output = |name| client.register_port(name, AudioOut::default());
        let left = output("out_left").map_err(refused)?;
        let right = output("out_right").map_err(refused)?;
        let latency_ports = [&left, &right].map(jack::Port::clone_unowned);
        let input_latency_port = input.clone_unowned();

        let shared = Arc::<Shared>::default();
        let process = Process {
            input,
            left,
            right,
            worker: Worker(Arc::clone(&shared)),
        };
        let client = client
            .activate_async(Notifications(Arc::clone(&shared)), process)
            .map_err(refused)?;
        let mut stream = Stream {
            client: Some(client),
            input: input_latency_port,
            outputs: latency_ports,
            shared,
            format: Format {
                sample_rate: 0,
                buffer_size: 0,
            },
            reported_shutdown: false,
            reported_panic: false,
        };
        stream.connect(config)?;
        stream.wait_for_format()?;
        Ok(Self(stream))
    }

    /// What the server is running at. Build the callback for this rate.
    #[must_use]
    pub fn format(&self) -> Format {
        self.0.format
    }

    /// Hands the callback to the audio thread.
    #[must_use]
    pub fn start(self, callback: Callback) -> Stream {
        self.0.shared.start(callback);
        self.0
    }
}

/// Running audio. Dropping it stops the audio, then frees the callback on the
/// dropping thread.
pub struct Stream {
    /// Only `None` while being dropped.
    client: Option<Active>,
    input: jack::Port<Unowned>,
    outputs: [jack::Port<Unowned>; 2],
    shared: Arc<Shared>,
    /// Latest known format. Its rate is the last one the caller was told.
    format: Format,
    reported_shutdown: bool,
    reported_panic: bool,
}

impl Stream {
    /// Current health.
    #[must_use]
    pub fn stats(&self) -> Stats {
        let format = self.shared.format().unwrap_or(self.format);
        let frames = |port: &jack::Port<Unowned>, mode| {
            port.get_latency_range(mode).map_or(0, |(_, max)| max)
        };
        let output = self.outputs.iter();
        let output = output.map(|port| frames(port, LatencyType::Playback)).max();
        let input = frames(&self.input, LatencyType::Capture);
        let latency = input.saturating_add(output.unwrap_or(0));
        Stats {
            format,
            latency: Duration::from_secs_f64(f64::from(latency) / f64::from(format.sample_rate)),
            load: self.shared.load(),
            xruns: self.shared.xruns.load(Relaxed),
            heard: self.shared.heard(),
        }
    }

    /// The next thing that went wrong, if any. Call it regularly, for example
    /// once per UI frame.
    pub fn poll_event(&mut self) -> Option<Event> {
        let new = |flag: bool, reported: &mut bool| flag && !std::mem::replace(reported, flag);
        // Handling JACK's shutdown callback takes unsafe code. The `jack` crate
        // handles it for us by invalidating every port, which nothing else does
        // to ours.
        let shut_down = !self.input.is_valid();
        if new(shut_down, &mut self.reported_shutdown) {
            return Some(Event::ServerShutdown);
        }
        let panicked = self.shared.panicked.load(Relaxed);
        if new(panicked, &mut self.reported_panic) {
            return Some(Event::CallbackPanicked);
        }
        let format = self.shared.format()?;
        let old = std::mem::replace(&mut self.format, format);
        (old.sample_rate != format.sample_rate)
            .then_some(Event::SampleRateChanged(format.sample_rate))
    }

    /// Lists the ports that can be chosen in [`Config`], without our own.
    #[must_use]
    pub fn ports(&self) -> Ports {
        list(self.client())
    }

    /// Stops the audio and returns the callback, so that it can be started
    /// again on other ports or after a server restart. Returns `None` if it
    /// panicked.
    #[must_use]
    pub fn stop(self) -> Option<Callback> {
        let callback = self.shared.stop();
        callback.filter(|_| !self.shared.panicked.load(Relaxed))
    }

    fn client(&self) -> &Client {
        let client = self.client.as_ref();
        client.expect("open until dropped").as_client()
    }

    fn connect(&self, config: &Config) -> Result<(), Error> {
        let client = self.client();
        let own = |port: &jack::Port<Unowned>| port.name().map_err(refused);
        if let Some(source) = &config.input {
            let connected = client.connect_ports_by_name(source, &own(&self.input)?);
            connected.map_err(refused)?;
        }
        for (port, target) in self.outputs.iter().zip(config.output.iter().flatten()) {
            let connected = client.connect_ports_by_name(&own(port)?, target);
            connected.map_err(refused)?;
        }
        Ok(())
    }

    /// Before the server first calls us, JACK may report a rate other than the
    /// one it will use, and connecting to a device can change it again.
    fn wait_for_format(&mut self) -> Result<(), Error> {
        self.shared.forget_format();
        let start = Instant::now();
        while start.elapsed() < START_TIMEOUT {
            if let Some(format) = self.shared.format() {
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
        // Closing the client would leak this if the server has gone away.
        drop(self.shared.stop());
        // On an error the server has gone away, and the client with it.
        if let Some(Ok((client, ..))) = self.client.take().map(Active::deactivate) {
            sleep(CLOSE_DELAY);
            drop(client);
        }
    }
}
