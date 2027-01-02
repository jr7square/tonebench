//! Live MIDI input and message routing.
//!
//! Standalone MIDI runs on a background thread so opening or listing MIDI
//! devices never blocks the UI thread. Message routing is pure and shared with
//! the VST3/CLAP plugin.

use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui;
use tonebench_audio::midi::{self, MidiError, MidiPort, MidiStream};
use tonebench_engine::{BlockId, MidiMessage, SNAPSHOT_COUNT, SwitchAction};

use super::{session, settings::MidiSettings};

/// Name shown to the OS MIDI subsystem.
const CLIENT: &str = "Tonebench";

/// Special port value in [`MidiSettings::port`] meaning listen to all MIDI inputs.
pub const ALL_PORTS: &str = "*";

/// Where standalone MIDI input stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum MidiState {
    /// Not listening to any standalone port.
    #[default]
    Off,
    /// Listening to one or more standalone MIDI ports.
    Connected(String),
    /// Could not open the chosen port.
    Failed(String),
}

/// What the player is currently MIDI-learning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LearnTarget {
    /// Bypass switch of a specific pedal in the current preset.
    BlockBypass(BlockId),
    /// Global tap tempo trigger.
    TapTempo,
    /// Global recall of snapshot `0..SNAPSHOT_COUNT`.
    Snapshot(usize),
    /// Global step to previous snapshot.
    PrevSnapshot,
    /// Global step to next snapshot.
    NextSnapshot,
    /// Global step to previous preset.
    PrevPreset,
    /// Global step to next preset.
    NextPreset,
}

/// Concrete effect of one incoming MIDI message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiAction {
    /// Switch a block on or off without mutating the saved snapshot.
    SetBypassed(BlockId, bool),
    /// Tap the tempo once.
    TapTempo,
    /// Recall snapshot `0..SNAPSHOT_COUNT`.
    RecallSnapshot(usize),
    /// Step to the previous (`-1`) or next (`1`) populated snapshot.
    StepSnapshot(isize),
    /// Step to the previous (`-1`) or next (`1`) preset.
    StepPreset(isize),
    /// Load preset by zero-based index in the set list (or library).
    LoadPreset(usize),
}

/// Maps one incoming MIDI message to all matching actions.
#[must_use]
pub fn route(
    message: MidiMessage,
    settings: &MidiSettings,
    chain: &[session::Block],
) -> Vec<MidiAction> {
    if !message.matches_channel(settings.channel) {
        return Vec::new();
    }
    let mut actions = Vec::new();
    let mut claimed_program = false;
    let is_program = matches!(message, MidiMessage::ProgramChange { .. });

    for block in chain {
        let Some(binding) = block.midi_bypass else {
            continue;
        };
        if let Some(action) = binding.switch_action(message) {
            let bypassed = match action {
                SwitchAction::Toggle => !block.bypassed,
                SwitchAction::SetBypassed(bypassed) => bypassed,
            };
            actions.push(MidiAction::SetBypassed(block.id, bypassed));
            claimed_program |= is_program;
        }
    }

    if settings
        .tap_tempo
        .is_some_and(|binding| binding.triggers(message))
    {
        actions.push(MidiAction::TapTempo);
        claimed_program |= is_program;
    }

    for slot in 0..SNAPSHOT_COUNT {
        if settings
            .snapshot(slot)
            .is_some_and(|binding| binding.triggers(message))
        {
            actions.push(MidiAction::RecallSnapshot(slot));
            claimed_program |= is_program;
        }
    }

    if settings
        .prev_snapshot
        .is_some_and(|binding| binding.triggers(message))
    {
        actions.push(MidiAction::StepSnapshot(-1));
        claimed_program |= is_program;
    }
    if settings
        .next_snapshot
        .is_some_and(|binding| binding.triggers(message))
    {
        actions.push(MidiAction::StepSnapshot(1));
        claimed_program |= is_program;
    }
    if settings
        .prev_preset
        .is_some_and(|binding| binding.triggers(message))
    {
        actions.push(MidiAction::StepPreset(-1));
        claimed_program |= is_program;
    }
    if settings
        .next_preset
        .is_some_and(|binding| binding.triggers(message))
    {
        actions.push(MidiAction::StepPreset(1));
        claimed_program |= is_program;
    }

    if !claimed_program
        && settings.program_changes_preset
        && let MidiMessage::ProgramChange { program, .. } = message
    {
        actions.push(MidiAction::LoadPreset(usize::from(program)));
    }

    actions
}

/// Something the standalone MIDI worker reports back to the UI thread.
pub enum Report {
    /// Available MIDI input ports.
    Ports(Result<Vec<MidiPort>, MidiError>),
    /// Connection state changed.
    State(MidiState),
    /// An incoming MIDI message arrived.
    Message(MidiMessage),
}

enum Job {
    List,
    Connect(String),
    Disconnect,
}

/// Handle to the standalone MIDI worker and current MIDI Learn / activity state.
#[derive(Default)]
pub struct Midi {
    /// Standalone connection state.
    pub state: MidiState,
    /// Available standalone MIDI ports, once listed.
    pub ports: Option<Result<Vec<MidiPort>, MidiError>>,
    /// Active MIDI Learn target, if any.
    pub learning: Option<LearnTarget>,
    /// Most recent MIDI message and UI timestamp (for activity flash).
    pub last_message: Option<(MidiMessage, f64)>,
    jobs: Option<Sender<Job>>,
    reports: Option<Receiver<Report>>,
}

impl Midi {
    /// Asks the worker for available MIDI input ports.
    pub fn list(&mut self, ctx: &egui::Context) {
        self.send(ctx, Job::List);
    }

    /// Connects to a specific port ID or [`ALL_PORTS`].
    pub fn connect(&mut self, ctx: &egui::Context, port: String) {
        self.send(ctx, Job::Connect(port));
    }

    /// Disconnects from any open MIDI input ports.
    pub fn disconnect(&mut self, ctx: &egui::Context) {
        self.state = MidiState::Off;
        if self.jobs.is_some() {
            self.send(ctx, Job::Disconnect);
        }
    }

    /// Takes the next report from the worker, if any.
    pub fn poll(&mut self) -> Option<Report> {
        self.reports.as_ref()?.try_recv().ok()
    }

    fn send(&mut self, ctx: &egui::Context, job: Job) {
        let jobs = self.jobs.get_or_insert_with(|| {
            let (jobs, receiver) = channel();
            let (reports_tx, reports_rx) = channel();
            self.reports = Some(reports_rx);
            let worker = Worker {
                ctx: ctx.clone(),
                reports: reports_tx,
                stream: None,
            };
            std::thread::spawn(move || worker.run(&receiver));
            jobs
        });
        let _ = jobs.send(job);
    }
}

struct Worker {
    ctx: egui::Context,
    reports: Sender<Report>,
    stream: Option<MidiStream>,
}

impl Worker {
    fn run(mut self, jobs: &Receiver<Job>) {
        while let Ok(job) = jobs.recv() {
            match job {
                Job::List => {
                    let result = midi::ports(CLIENT);
                    self.report(Report::Ports(result));
                }
                Job::Connect(port) => {
                    self.stream = None;
                    let tx = self.reports.clone();
                    let ctx = self.ctx.clone();
                    let dispatch = move |_timestamp: u64, bytes: &[u8]| {
                        if let Some(message) = MidiMessage::parse(bytes) {
                            let _ = tx.send(Report::Message(message));
                            ctx.request_repaint();
                        }
                    };
                    if port == ALL_PORTS {
                        match MidiStream::open_all(CLIENT, dispatch) {
                            Ok((stream, count)) => {
                                self.stream = Some(stream);
                                let label = match count {
                                    0 => "All inputs (none found)".to_owned(),
                                    1 => "All inputs (1 device)".to_owned(),
                                    n => format!("All inputs ({n} devices)"),
                                };
                                self.report(Report::State(MidiState::Connected(label)));
                            }
                            Err(error) => {
                                self.report(Report::State(MidiState::Failed(error.to_string())));
                            }
                        }
                    } else {
                        let name = midi::ports(CLIENT)
                            .ok()
                            .and_then(|ports| {
                                ports
                                    .into_iter()
                                    .find(|p| p.id == port || p.name == port)
                                    .map(|p| p.name)
                            })
                            .unwrap_or_else(|| port.clone());
                        match MidiStream::open(CLIENT, &port, dispatch) {
                            Ok(stream) => {
                                self.stream = Some(stream);
                                self.report(Report::State(MidiState::Connected(name)));
                            }
                            Err(error) => {
                                self.report(Report::State(MidiState::Failed(error.to_string())));
                            }
                        }
                    }
                }
                Job::Disconnect => {
                    self.stream = None;
                    self.report(Report::State(MidiState::Off));
                }
            }
        }
    }

    fn report(&self, report: Report) {
        let _ = self.reports.send(report);
        self.ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use tonebench_engine::{CcMode, MidiBinding, engine};

    use super::*;
    use crate::app::{effects, session::Session};

    #[test]
    fn routes_bypass_tap_snapshots_and_program_changes() {
        let (controller, _processor) = engine(48_000.0, 64);
        let mut session = Session::new(controller);
        let id = session.new_id();
        session
            .insert(id, effects::find("gain").unwrap(), 0)
            .unwrap();
        session.set_midi_bypass(
            id,
            Some(MidiBinding::Cc {
                channel: None,
                number: 10,
                mode: CcMode::Toggle,
            }),
        );

        let settings = MidiSettings {
            channel: Some(2),
            program_changes_preset: true,
            tap_tempo: Some(MidiBinding::Cc {
                channel: None,
                number: 64,
                mode: CcMode::Toggle,
            }),
            snapshot_1: Some(MidiBinding::Program {
                channel: None,
                number: 0,
            }),
            next_preset: Some(MidiBinding::Note {
                channel: None,
                number: 36,
            }),
            ..MidiSettings::default()
        };

        // Wrong channel is ignored.
        let wrong_ch = MidiMessage::ControlChange {
            channel: 0, // Channel 1 != 2
            controller: 10,
            value: 127,
        };
        assert!(route(wrong_ch, &settings, session.chain()).is_empty());

        // Right channel toggles bypass.
        let bypass = MidiMessage::ControlChange {
            channel: 1, // Channel 2
            controller: 10,
            value: 127,
        };
        assert_eq!(
            route(bypass, &settings, session.chain()),
            vec![MidiAction::SetBypassed(id, true)]
        );

        // Tap tempo CC.
        let tap = MidiMessage::ControlChange {
            channel: 1,
            controller: 64,
            value: 127,
        };
        assert_eq!(
            route(tap, &settings, session.chain()),
            vec![MidiAction::TapTempo]
        );

        // PC 0 is claimed by snapshot_1, so it does NOT also fire LoadPreset(0).
        let pc0 = MidiMessage::ProgramChange {
            channel: 1,
            program: 0,
        };
        assert_eq!(
            route(pc0, &settings, session.chain()),
            vec![MidiAction::RecallSnapshot(0)]
        );

        // Unclaimed PC 3 loads preset 3.
        let pc3 = MidiMessage::ProgramChange {
            channel: 1,
            program: 3,
        };
        assert_eq!(
            route(pc3, &settings, session.chain()),
            vec![MidiAction::LoadPreset(3)]
        );

        // Note triggers next preset.
        let note = MidiMessage::NoteOn {
            channel: 1,
            note: 36,
            velocity: 100,
        };
        assert_eq!(
            route(note, &settings, session.chain()),
            vec![MidiAction::StepPreset(1)]
        );
    }
}
