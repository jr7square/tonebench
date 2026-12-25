//! Live audio, kept away from the UI thread.
//!
//! Talking to an audio server can block for seconds, so one background thread
//! owns the connection. It also watches the stream's health, and wakes the
//! interface only when there is something new to show.

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU32, Ordering::Relaxed},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::Duration,
};

use eframe::egui;
use tonebench_audio::{Callback, Config, Connection, Error, Event, Format, Ports, Stats, Stream};
use tonebench_dsp::{Ramp, db_to_gain};
use tonebench_engine::Processor;

use super::settings::{LEVELS, PortChoice};

/// Name shown to other audio software.
const CLIENT: &str = "Tonebench";
/// Time between health checks.
const CHECK: Duration = Duration::from_millis(250);
/// Time over which the output level moves, also when audio starts.
const FADE_SECONDS: f32 = 0.05;

/// Where live audio stands.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Not in use.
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
pub struct Audio {
    /// Current state.
    pub state: State,
    /// Ports to choose from, once listed.
    pub ports: Option<Result<Ports, Error>>,
    jobs: Option<Sender<Job>>,
    reports: Option<Receiver<(u64, Report)>>,
    /// Number of the latest attempt to connect.
    attempt: u64,
    stats: Arc<Mutex<Option<Stats>>>,
    /// Bits of the output gain.
    level: Arc<AtomicU32>,
}

impl Audio {
    /// Prepares without contacting any server.
    #[must_use]
    pub fn new(level: f32) -> Self {
        let audio = Self {
            state: State::Off,
            ports: None,
            jobs: None,
            reports: None,
            attempt: 0,
            stats: Arc::default(),
            level: Arc::default(),
        };
        audio.set_level(level);
        audio
    }

    /// Asks which ports there are.
    pub fn list(&mut self, ctx: &egui::Context) {
        self.send(ctx, Job::List);
    }

    /// Connects to the chosen ports, replacing any current stream.
    pub fn open(&mut self, ctx: &egui::Context, choice: &PortChoice) {
        self.state = State::Starting;
        self.attempt += 1;
        let config = Config {
            client_name: CLIENT.to_owned(),
            input: Some(choice.input.clone()),
            output: Some(choice.output.clone()),
        };
        self.send(ctx, Job::Open(self.attempt, config));
    }

    /// Plays an engine made for the format in [`Report::Opened`].
    pub fn play(&mut self, ctx: &egui::Context, processor: Processor, sample_rate: f32) {
        self.state = State::Live;
        let callback = callback(processor, sample_rate, self.level.clone());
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

    /// Sets the output level in decibels.
    pub fn set_level(&self, level: f32) {
        let gain = if level <= *LEVELS.start() {
            0.0
        } else {
            db_to_gain(level.min(*LEVELS.end()))
        };
        self.level.store(gain.to_bits(), Relaxed);
    }

    /// Health of the running stream.
    #[must_use]
    pub fn stats(&self) -> Option<Stats> {
        *self.stats.lock().unwrap_or_else(PoisonError::into_inner)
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

/// Runs the engine and the output level on the audio thread.
fn callback(mut processor: Processor, sample_rate: f32, level: Arc<AtomicU32>) -> Callback {
    let mut gain = Ramp::new(0.0, (sample_rate * FADE_SECONDS) as u32);
    Box::new(move |left, right| {
        processor.process(left, right);
        let target = f32::from_bits(level.load(Relaxed));
        if target != gain.target() {
            gain.set(target);
        }
        for (l, r) in left.iter_mut().zip(right) {
            let gain = gain.tick();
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
    fn output_level_fades_in_and_is_limited() {
        let (_controller, processor) = tonebench_engine::engine(48_000.0, 64);
        let audio = Audio::new(-20.0);
        let mut play = callback(processor, 48_000.0, audio.level.clone());
        let mut run = |input: f32| {
            let (mut left, mut right) = (vec![input; 4800], vec![f32::NAN; 4800]);
            play(&mut left, &mut right);
            assert!(right.iter().all(|sample| *sample == 0.0));
            left
        };
        let start = run(1.0);
        assert!(start[0] < 0.001 && start.is_sorted());
        assert!((start[4799] - 0.1).abs() < 1e-4);
        assert_eq!(run(1e9)[4799], 1.0);
        audio.set_level(-60.0);
        assert_eq!(run(1.0)[4799], 0.0);
    }
}
