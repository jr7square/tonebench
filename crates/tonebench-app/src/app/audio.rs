//! Live audio, kept away from the UI thread.
//!
//! Talking to an audio server can block for seconds, so one background thread
//! owns the connection. It also watches the stream's health, and wakes the
//! interface only when there is something new to show.

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant},
};

use eframe::egui;
use tonebench_audio::{Callback, Config, Connection, Error, Event, Format, Ports, Stats, Stream};
use tonebench_dsp::Ramp;
use tonebench_engine::Processor;

use super::settings::PortChoice;

/// Name shown to other audio software.
const CLIENT: &str = "Tonebench";
/// Time between health checks.
const CHECK: Duration = Duration::from_millis(250);
/// Time after which an input that gives nothing at all is worth mentioning.
const PATIENCE: Duration = Duration::from_secs(3);
/// Time over which audio fades in.
const FADE_SECONDS: f32 = 0.2;

/// Where live audio stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    /// Not in use.
    #[default]
    Off,
    /// Connecting.
    Starting,
    /// Playing.
    Live,
    /// Stopped working, for this reason.
    Failed(String),
}

/// Something the interface must act on. Reports about an earlier attempt to
/// connect are dropped.
pub enum Report {
    /// The available ports.
    Ports(Result<Ports, Error>),
    /// Connected and waiting for [`Audio::play`] with an engine for this format.
    Opened(Format),
    /// Could not connect.
    Refused(Error),
    /// The stream needs attention.
    Event(Event),
}

enum Job {
    List,
    Open(u64, Config),
    /// Ignored unless the numbered attempt is still current.
    Play(u64, Callback),
    Stop,
}

/// Handle to the audio thread.
#[derive(Default)]
pub struct Audio {
    /// Current state.
    pub state: State,
    /// Ports to choose from, once listed.
    pub ports: Option<Result<Ports, Error>>,
    jobs: Option<Sender<Job>>,
    reports: Option<Receiver<(u64, Report)>>,
    /// Number of the latest attempt to connect.
    attempt: u64,
    /// When the current stream began to play.
    since: Option<Instant>,
    stats: Arc<Mutex<Option<Stats>>>,
}

impl Audio {
    /// Asks which ports there are.
    pub fn list(&mut self, ctx: &egui::Context) {
        self.send(ctx, Job::List);
    }

    /// Connects to the chosen ports, replacing any current stream. Asks for blocks
    /// of `buffer` samples where that is possible.
    pub fn open(&mut self, ctx: &egui::Context, choice: &PortChoice, buffer: u32) {
        self.state = State::Starting;
        self.attempt += 1;
        let config = Config {
            client_name: CLIENT.to_owned(),
            input: Some(choice.input.clone()),
            output: choice.output.clone(),
            buffer_size: Some(buffer),
        };
        self.send(ctx, Job::Open(self.attempt, config));
    }

    /// Plays an engine made for the format in [`Report::Opened`].
    pub fn play(&mut self, ctx: &egui::Context, processor: Processor, sample_rate: f32) {
        self.state = State::Live;
        self.since = Some(Instant::now());
        let callback = callback(processor, sample_rate);
        self.send(ctx, Job::Play(self.attempt, callback));
    }

    /// Disconnects.
    pub fn stop(&mut self, ctx: &egui::Context) {
        self.state = State::Off;
        self.attempt += 1;
        if self.jobs.is_some() {
            self.send(ctx, Job::Stop);
        }
    }

    /// Health of the running stream.
    #[must_use]
    pub fn stats(&self) -> Option<Stats> {
        *self.stats.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the input gives perfect silence, which no real one does.
    #[must_use]
    pub fn is_deaf(&self) -> bool {
        self.state == State::Live
            && self.since.is_some_and(|since| since.elapsed() > PATIENCE)
            && self.stats().is_some_and(|stats| !stats.heard)
    }

    /// Takes the next report.
    pub fn poll(&mut self) -> Option<Report> {
        let reports = self.reports.as_ref()?;
        loop {
            let (attempt, report) = reports.try_recv().ok()?;
            if attempt == self.attempt || matches!(report, Report::Ports(_)) {
                return Some(report);
            }
        }
    }

    fn send(&mut self, ctx: &egui::Context, job: Job) {
        let jobs = self.jobs.get_or_insert_with(|| {
            let (jobs, receiver) = channel();
            let (sender, reports) = channel();
            self.reports = Some(reports);
            let worker = Worker {
                ctx: ctx.clone(),
                reports: sender,
                stats: self.stats.clone(),
                attempt: 0,
                connection: None,
                stream: None,
            };
            std::thread::spawn(move || worker.run(&receiver));
            jobs
        });
        // The thread only ends when this handle is dropped.
        let _ = jobs.send(job);
    }
}

struct Worker {
    ctx: egui::Context,
    reports: Sender<(u64, Report)>,
    stats: Arc<Mutex<Option<Stats>>>,
    attempt: u64,
    connection: Option<Connection>,
    stream: Option<Stream>,
}

impl Worker {
    fn run(mut self, jobs: &Receiver<Job>) {
        loop {
            let job = if self.stream.is_some() {
                match jobs.recv_timeout(CHECK) {
                    Ok(job) => job,
                    Err(RecvTimeoutError::Timeout) => {
                        self.check();
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                match jobs.recv() {
                    Ok(job) => job,
                    Err(_) => return,
                }
            };
            match job {
                Job::List => {
                    let ports = tonebench_audio::ports().map(|mut ports| {
                        let foreign = |port: &tonebench_audio::Port| {
                            !port.device.starts_with(CLIENT)
                                && !port.device.starts_with("tonebench-ports")
                        };
                        ports.inputs.retain(foreign);
                        ports.outputs.retain(foreign);
                        ports
                    });
                    self.report(Report::Ports(ports));
                }
                Job::Open(attempt, config) => {
                    self.stop();
                    self.attempt = attempt;
                    match Connection::open(&config) {
                        Ok(connection) => {
                            let format = connection.format();
                            self.connection = Some(connection);
                            self.report(Report::Opened(format));
                        }
                        Err(error) => self.report(Report::Refused(error)),
                    }
                }
                Job::Play(attempt, callback) => {
                    if attempt == self.attempt
                        && let Some(connection) = self.connection.take()
                    {
                        self.stream = Some(connection.start(callback));
                        self.check();
                    }
                }
                Job::Stop => self.stop(),
            }
        }
    }

    fn stop(&mut self) {
        self.connection = None;
        self.stream = None;
        *self.stats.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    fn check(&mut self) {
        let Some(stream) = &mut self.stream else {
            return;
        };
        let event = stream.poll_event();
        let stats = stream.stats();
        let mut shown = self.stats.lock().unwrap_or_else(PoisonError::into_inner);
        let percent = |stats: &Stats| (stats.load * 100.0).round();
        let changed = shown.as_ref().is_none_or(|old| {
            old.format != stats.format
                || old.latency != stats.latency
                || old.xruns != stats.xruns
                || old.heard != stats.heard
                || percent(old) != percent(&stats)
        });
        *shown = Some(stats);
        drop(shown);
        if let Some(event) = event {
            self.report(Report::Event(event));
        } else if changed {
            self.ctx.request_repaint();
        }
    }

    fn report(&self, report: Report) {
        // Nobody listens any more if the application is closing.
        let _ = self.reports.send((self.attempt, report));
        self.ctx.request_repaint();
    }
}

/// Runs the engine on the audio thread, starting gently.
fn callback(mut processor: Processor, sample_rate: f32) -> Callback {
    let mut fade = Ramp::new(0.0, (sample_rate * FADE_SECONDS) as u32);
    fade.set(1.0);
    Box::new(move |left, right| {
        processor.process(left, right);
        for (l, r) in left.iter_mut().zip(right) {
            // Squared, so that it is still silent while the engine moves to
            // the player's output gain.
            let gain = fade.tick().powi(2);
            *l = safe(*l * gain);
            *r = safe(*r * gain);
        }
    })
}

/// Keeps a misbehaving effect from reaching the player's ears at full force.
fn safe(sample: f32) -> f32 {
    if sample.is_finite() {
        sample.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_fades_in_and_is_limited() {
        let (_controller, mut processor) = tonebench_engine::engine(48_000.0, 64);
        processor.set_safety(false);
        let mut play = callback(processor, 48_000.0);
        let mut run = |input: f32| {
            let (mut left, mut right) = (vec![input; 9600], vec![f32::NAN; 9600]);
            play(&mut left, &mut right);
            assert!(right.iter().all(|sample| *sample == 0.0));
            left
        };
        let start = run(0.5);
        // The engine's gain takes up to 20 ms.
        assert!(start[960] < 0.01 && start.is_sorted());
        assert!((start[9599] - 0.5).abs() < 1e-3);
        assert_eq!(run(100.0)[9599], 1.0);
    }

    #[test]
    fn both_channels_fade_in_and_are_limited() {
        let (_controller, mut processor) = tonebench_engine::engine(48_000.0, 64);
        processor.set_safety(false);
        let mut play = callback(processor, 48_000.0);
        let mut run = |input: f32| {
            let (mut left, mut right) = (vec![input; 9600], vec![input; 9600]);
            play(&mut left, &mut right);
            assert_eq!(left, right);
            right
        };
        let start = run(0.5);
        assert!(start[960] < 0.01 && start.is_sorted());
        assert_eq!(run(100.0)[9599], 1.0);
    }
}
