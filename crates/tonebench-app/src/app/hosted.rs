//! The interface as a plugin, inside of a program for recording.
//!
//! That program, the host, opens and closes the window as it likes while the sound
//! goes on. So the chain and its engine are not the window's: they are in a
//! [`Rig`], from which an [`Interface`] borrows them for every frame. In between,
//! a [`Keeper`] does for the engine what the window would.

use std::{
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use eframe::{
    egui::{self, Ui},
    egui_wgpu,
};
use serde::{Deserialize, Serialize};
use tonebench_engine::{Error, MidiMessage, Preset, Processor};

use super::{
    Shell,
    audio::State,
    document::{Document, load_draft},
    effects::engine,
    files::Dialog,
    library::folder::Draft,
    midi::{self, MidiAction},
    session::Session,
    settings::{INPUT_GAINS, MidiSettings, OUTPUT_GAINS, Store},
    silent, stage,
    tempo::Taps,
};

/// How often the engine is looked after: while it waits for something, and otherwise.
const BUSY: Duration = Duration::from_millis(5);
const IDLE: Duration = Duration::from_millis(10);
/// Capacity of the lock-free DAW MIDI ring buffer.
const MIDI_QUEUE: usize = 256;
/// Longest time to wait for captures before the sound begins without them.
const LOADING: Duration = Duration::from_secs(10);

/// What a project keeps of one plugin.
#[derive(Serialize, Deserialize)]
struct Saved {
    input_gain: f32,
    output_gain: f32,
    draft: Draft,
}

/// The chain of one plugin, with its engine and its name.
struct Contents {
    session: Session,
    document: Document,
    /// Input and output in decibels.
    gains: [f32; 2],
    /// Counts how often the host has replaced all this.
    replaced: u64,
    /// Tap tempo tracker when MIDI taps arrive while the window is closed.
    taps: Taps,
    /// Reference time for headless tap tempo.
    started: Instant,
}

/// Lock-free sender for DAW MIDI messages from the audio thread.
pub struct MidiSender {
    queue: rtrb::Producer<MidiMessage>,
    pending: Arc<AtomicBool>,
}

impl MidiSender {
    /// Pushes one MIDI message without blocking or allocating.
    /// Drops the message if the queue is full.
    pub fn push(&mut self, message: MidiMessage) {
        if self.queue.push(message).is_ok() {
            self.pending.store(true, Ordering::Release);
        }
    }
}

/// One plugin, shared by everything in it.
#[derive(Clone)]
pub struct Rig(Arc<Shared>);

struct Shared {
    contents: Mutex<Contents>,
    /// Beats per minute as the bits of a float, or 0 if the host does not say. Apart,
    /// because the audio thread must never wait.
    tempo: AtomicU32,
    busy: AtomicBool,
    /// The open window.
    window: Mutex<Option<egui::Context>>,
    /// Lock-free MIDI sender taken once by the plugin audio processor.
    midi_tx: Mutex<Option<MidiSender>>,
    /// Consumer half of the DAW MIDI queue (never touched by the audio thread).
    midi_rx: Mutex<rtrb::Consumer<MidiMessage>>,
    /// Set by the audio thread when new DAW MIDI messages are queued.
    midi_pending: Arc<AtomicBool>,
    /// Snapshot of global MIDI settings for headless DAW MIDI handling.
    midi_settings: Mutex<MidiSettings>,
}

impl Default for Rig {
    fn default() -> Self {
        let (controller, _) = engine(silent::SAMPLE_RATE, silent::BLOCK);
        let (producer, consumer) = rtrb::RingBuffer::new(MIDI_QUEUE);
        let pending = Arc::new(AtomicBool::new(false));
        let midi_settings = Store::open().settings.midi;
        Self(Arc::new(Shared {
            contents: Mutex::new(Contents {
                session: Session::new(controller),
                document: Document::default(),
                gains: [0.0; 2],
                replaced: 0,
                taps: Taps::default(),
                started: Instant::now(),
            }),
            tempo: AtomicU32::new(0),
            busy: AtomicBool::new(false),
            window: Mutex::new(None),
            midi_tx: Mutex::new(Some(MidiSender {
                queue: producer,
                pending: Arc::clone(&pending),
            })),
            midi_rx: Mutex::new(consumer),
            midi_pending: pending,
            midi_settings: Mutex::new(midi_settings),
        }))
    }
}

impl Rig {
    fn contents(&self) -> MutexGuard<'_, Contents> {
        (self.0.contents.lock()).unwrap_or_else(PoisonError::into_inner)
    }

    fn window(&self) -> MutexGuard<'_, Option<egui::Context>> {
        (self.0.window.lock()).unwrap_or_else(PoisonError::into_inner)
    }

    /// Everything to be kept in a project.
    #[must_use]
    pub fn save(&self) -> String {
        let contents = self.contents();
        let [input_gain, output_gain] = contents.gains;
        let saved = Saved {
            input_gain,
            output_gain,
            draft: contents.document.to_draft(&contents.session),
        };
        // Everything in it can be written, or else an empty text is no project.
        toml::to_string(&saved).unwrap_or_default()
    }

    /// Goes back to what [`Self::save`] returned. Nothing changes on error.
    ///
    /// # Errors
    ///
    /// Says what cannot be understood.
    pub fn restore(&self, text: &str) -> Result<(), String> {
        let mut saved: Saved = toml::from_str(text).map_err(|error| error.to_string())?;
        saved.draft.preset.upgrade();
        let within = |gain: f32, range: std::ops::RangeInclusive<f32>| {
            if gain.is_finite() {
                gain.clamp(*range.start(), *range.end())
            } else {
                0.0
            }
        };
        let mut contents = self.contents();
        load_draft(&mut contents.session, &saved.draft).map_err(|error| error.to_string())?;
        contents.document = Document::of_draft(&saved.draft);
        contents.gains = [
            within(saved.input_gain, INPUT_GAINS),
            within(saved.output_gain, OUTPUT_GAINS),
        ];
        contents.replaced += 1;
        self.look_after(&mut contents);
        drop(contents);
        if let Some(window) = &*self.window() {
            window.request_repaint();
        }
        Ok(())
    }

    /// Replaces the chain with a preset.
    ///
    /// # Errors
    ///
    /// The preset may have something that does not exist.
    pub fn load(&self, preset: &Preset) -> Result<(), Error> {
        let mut contents = self.contents();
        contents.session.load(preset)?;
        contents.document = Document::default();
        contents.document.name.clone_from(&preset.name);
        contents.replaced += 1;
        Ok(())
    }

    /// Makes an engine that plays the chain from its first sample on. That takes as
    /// long as its captures take to load.
    #[must_use]
    pub fn start(&self, sample_rate: f32) -> Processor {
        let (controller, mut processor) = engine(sample_rate, silent::BLOCK);
        let mut contents = self.contents();
        contents.session.connect(controller);
        let give_up = Instant::now() + LOADING;
        while self.look_after(&mut contents) && Instant::now() < give_up {
            // Makes room for more.
            processor.settle();
            thread::sleep(Duration::from_millis(1));
        }
        processor.settle();
        processor
    }

    /// Tells the tempo of the host. Never waits.
    pub fn set_tempo(&self, tempo: Option<f64>) {
        let tempo = tempo.map_or(0.0, |tempo| tempo as f32);
        self.0.tempo.store(tempo.to_bits(), Ordering::Relaxed);
    }

    /// Takes the lock-free DAW MIDI sender for the audio thread. Returns `None`
    /// if it was already taken.
    #[must_use]
    pub fn take_midi_sender(&self) -> Option<MidiSender> {
        self.0
            .midi_tx
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    /// Updates the global MIDI mappings used while the editor window is closed.
    pub fn set_midi_settings(&self, settings: MidiSettings) {
        *self
            .0
            .midi_settings
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = settings;
    }

    /// Drains queued DAW MIDI messages.
    fn drain_midi(&self) -> Vec<MidiMessage> {
        self.0.midi_pending.swap(false, Ordering::AcqRel);
        let mut rx = self
            .0
            .midi_rx
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut messages = Vec::new();
        while let Ok(message) = rx.pop() {
            messages.push(message);
        }
        messages
    }

    /// Applies queued DAW MIDI messages while the plugin editor window is closed.
    fn apply_headless_midi(&self, contents: &mut Contents) -> bool {
        if !self.0.midi_pending.load(Ordering::Acquire) {
            return false;
        }
        let messages = self.drain_midi();
        if messages.is_empty() {
            return false;
        }
        let settings = self
            .0
            .midi_settings
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let tempo_is_given = self.tempo().is_some();
        let mut acted = false;
        for message in messages {
            for action in midi::route(message, &settings, contents.session.chain()) {
                match action {
                    MidiAction::SetBypassed(id, bypassed) => {
                        contents.session.set_bypassed_live(id, bypassed);
                        acted = true;
                    }
                    MidiAction::RecallSnapshot(slot) => {
                        acted |= contents.session.recall_scene(slot, tempo_is_given);
                    }
                    MidiAction::StepSnapshot(step) => {
                        acted |= contents.session.step_scene(step, tempo_is_given).is_some();
                    }
                    MidiAction::TapTempo if !tempo_is_given => {
                        let now = contents.started.elapsed().as_secs_f64();
                        if let Some(tempo) = contents.taps.tap(now) {
                            contents.session.set_tempo(tempo);
                            acted = true;
                        }
                    }
                    MidiAction::TapTempo
                    | MidiAction::StepPreset(_)
                    | MidiAction::LoadPreset(_) => {}
                }
            }
        }
        acted
    }

    fn tempo(&self) -> Option<f32> {
        let tempo = f32::from_bits(self.0.tempo.load(Ordering::Relaxed));
        (tempo.is_finite() && tempo > 0.0).then_some(tempo)
    }

    /// Whether the engine does not play everything as it should yet.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.0.busy.load(Ordering::Acquire)
    }

    /// Brings the engine up to date. Returns whether it has to wait for something.
    fn look_after(&self, contents: &mut Contents) -> bool {
        let Contents { session, gains, .. } = contents;
        if let Some(tempo) = self.tempo() {
            session.follow_tempo(tempo);
        }
        let [input, output] = *gains;
        session.set_gains(input, output);
        let waits = session.sync_engine().is_ok_and(|progress| progress.busy);
        // What has been loaded is handed over by looking again.
        let busy = session.collect() | waits;
        self.0.busy.store(busy, Ordering::Release);
        busy
    }
}

/// Looks after the engine in the background until it is dropped.
pub struct Keeper {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Keeper {
    /// Begins.
    #[must_use]
    pub fn start(rig: Rig) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let work = move || {
            let mut tempo = None;
            while !stopped.load(Ordering::Acquire) {
                let has_window = {
                    let window = rig.window();
                    if let Some(ctx) = &*window {
                        if rig.0.midi_pending.load(Ordering::Acquire) {
                            ctx.request_repaint();
                        }
                        true
                    } else {
                        false
                    }
                };
                let mut contents = rig.contents();
                let midi_acted = if has_window {
                    false
                } else {
                    rig.apply_headless_midi(&mut contents)
                };
                let busy = rig.look_after(&mut contents) || midi_acted;
                drop(contents);
                if rig.tempo() != tempo {
                    tempo = rig.tempo();
                    if let Some(window) = &*rig.window() {
                        window.request_repaint();
                    }
                }
                thread::park_timeout(if busy { BUSY } else { IDLE });
            }
        };
        Self {
            stop,
            thread: thread::Builder::new().name("rig".into()).spawn(work).ok(),
        }
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

/// The window of a plugin, without the window itself.
pub struct Interface {
    shell: Shell,
    rig: Rig,
    replaced: u64,
    /// The chain when the host was last told about changes.
    known: super::session::Snapshot,
    gains: [f32; 2],
}

impl Interface {
    /// Shows a rig.
    #[must_use]
    pub fn new(ctx: &egui::Context, graphics: &egui_wgpu::RenderState, rig: Rig) -> Self {
        stage::install_renderer(graphics, true);
        Self::with_store(ctx, rig, Store::open())
    }

    fn with_store(ctx: &egui::Context, rig: Rig, mut store: Store) -> Self {
        store.keep_gains();
        let mut shell = Shell::new(ctx, store);
        shell.silent = None;
        shell.hosted = true;
        // Edits that a crash has left behind are offered, but not put here.
        shell.library.opened = true;
        shell.audio.state = State::Live;
        shell.add_included();
        let mut contents = rig.contents();
        contents.document.forget_answers();
        if !contents.session.chain().is_empty() {
            shell.drawer = None;
        }
        let (known, gains) = (contents.session.snapshot().clone(), contents.gains);
        let replaced = contents.replaced;
        drop(contents);
        *rig.window() = Some(ctx.clone());
        Self {
            shell,
            rig,
            replaced,
            known,
            gains,
        }
    }

    /// Draws one frame and handles its input. Returns whether the player has changed
    /// something that belongs in the project.
    pub fn ui(&mut self, ui: &mut Ui) -> bool {
        let Self { shell, rig, .. } = self;
        let mut contents = rig.contents();
        let was_replaced = std::mem::replace(&mut self.replaced, contents.replaced);
        if was_replaced != contents.replaced {
            shell.forget_chain();
        }
        shell.tempo_is_given = rig.tempo().is_some();
        if let Some(tempo) = rig.tempo() {
            contents.session.follow_tempo(tempo);
        }
        let settings = &mut shell.store.settings;
        [settings.input_gain, settings.output_gain] = contents.gains;
        let messages = rig.drain_midi();
        let mut lend = |shell: &mut Shell| {
            std::mem::swap(&mut shell.session, &mut contents.session);
            std::mem::swap(&mut shell.document, &mut contents.document);
        };
        lend(shell);
        let result = catch_unwind(AssertUnwindSafe(|| {
            shell.queue_midi(messages);
            shell.ui(ui);
        }));
        lend(shell);
        rig.set_midi_settings(shell.store.settings.midi.clone());
        let settings = &shell.store.settings;
        contents.gains = [settings.input_gain, settings.output_gain];
        if let Err(panic) = result {
            drop(contents);
            resume_unwind(panic);
        }
        // Not in the middle of a gesture, which would be a change for every step.
        let is_settled = !shell.is_holding();
        let is_new = was_replaced != contents.replaced;
        let differs = self.known != *contents.session.snapshot() || self.gains != contents.gains;
        if (is_settled || is_new) && differs {
            let only_tempo = self
                .known
                .differs_only_in_tempo(contents.session.snapshot());
            let changed = !only_tempo || self.gains != contents.gains;
            self.known.clone_from(contents.session.snapshot());
            self.gains = contents.gains;
            return changed && !is_new;
        }
        false
    }

    /// Takes a request to show a native file dialog.
    pub fn take_dialog(&mut self) -> Option<Dialog> {
        self.shell.take_dialog()
    }

    /// Shows a native file dialog in front of a window.
    pub fn show_dialog<W>(&mut self, ctx: &egui::Context, dialog: Dialog, window: &W)
    where
        W: raw_window_handle::HasWindowHandle + raw_window_handle::HasDisplayHandle,
    {
        self.shell.files.show(ctx, dialog, window);
    }
}

impl Drop for Interface {
    fn drop(&mut self) {
        *self.rig.window() = None;
        // The tuner silences what it listens to.
        self.rig.contents().session.set_muted(false);
    }
}

/// How the graphics hardware is used.
#[must_use]
pub fn graphics() -> egui_wgpu::WgpuConfiguration {
    egui_wgpu::WgpuConfiguration {
        surface: egui_wgpu::SurfaceConfig::LOW_LATENCY,
        wgpu_setup: stage::graphics_setup(),
        ..Default::default()
    }
}

impl Shell {
    /// Lets go of everything about a chain that has been replaced.
    fn forget_chain(&mut self) {
        self.selected = None;
        self.editing = None;
        self.popup = None;
        self.renaming_snapshot = None;
        if matches!(self.midi.learning, Some(midi::LearnTarget::BlockBypass(_))) {
            self.midi.learning = None;
        }
        self.stage.cancel_carry();
        self.drawer = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A rig with a loud pedal, and something that plays it.
    fn rig() -> (Rig, Processor) {
        let rig = Rig::default();
        let mut contents = rig.contents();
        let gain = super::super::effects::find("gain").unwrap();
        let id = contents.session.new_id();
        contents.session.insert(id, gain, 0).unwrap();
        contents.session.set_value(id, 0, 6.0);
        contents.session.commit();
        drop(contents);
        let processor = rig.start(44_100.0);
        (rig, processor)
    }

    fn play(processor: &mut Processor) -> f32 {
        let (mut left, mut right) = ([0.1; 64], [0.1; 64]);
        processor.process(&mut left, &mut right);
        left[63]
    }

    #[test]
    fn plays_from_the_first_sample_on() {
        let (_, mut processor) = rig();
        assert!((play(&mut processor) - 0.2).abs() < 0.001);
    }

    #[test]
    fn a_project_brings_everything_back() {
        let (rig, _) = rig();
        rig.contents().gains = [3.0, -4.0];
        rig.contents().document.name = "Sunday".to_owned();
        let text = rig.save();
        let other = Rig::default();
        other.restore(&text).unwrap();
        assert_eq!(other.save(), text);
        assert!(other.contents().session.is_modified());
        // And goes on with the engine it has.
        let mut processor = other.start(48_000.0);
        let loud = play(&mut processor);
        assert!(
            (loud - 0.2 * 10.0_f32.powf(-1.0 / 20.0)).abs() < 0.001,
            "{loud}"
        );
        assert!(other.restore("nonsense").is_err());
        assert_eq!(other.save(), text);
    }

    #[test]
    fn captures_are_there_from_the_start_and_their_delay_is_known() {
        use crate::app::library::{folder::presets_folder, starter};
        let root = tempfile::tempdir().unwrap();
        starter::install(root.path()).unwrap();
        let path = presets_folder(root.path()).join("Edge of Breakup.toml");
        let (preset, _) = crate::app::files::read(&path).unwrap();
        let rig = Rig::default();
        rig.load(&preset).unwrap();
        // The captures were made at 48 kHz.
        assert_eq!(rig.start(48_000.0).latency(), 0);
        assert!(!rig.is_busy());
        let processor = rig.start(44_100.0);
        assert!(!rig.is_busy());
        assert!(processor.latency() > 0);
    }

    #[test]
    fn follows_the_host_without_a_window() {
        let (rig, mut processor) = rig();
        let empty = Rig::default().save();
        let _keeper = Keeper::start(rig.clone());
        rig.set_tempo(Some(93.0));
        rig.restore(&empty).unwrap();
        let give_up = Instant::now() + Duration::from_secs(10);
        while (play(&mut processor) - 0.1).abs() > 0.001 || rig.contents().session.tempo() != 93.0 {
            assert!(Instant::now() < give_up);
            thread::sleep(Duration::from_millis(1));
        }
        assert!(!rig.contents().session.can_undo());
        assert!(!rig.contents().session.is_modified());
    }

    /// Draws frames until nothing is going on, as a window would. Returns whether
    /// there was something to save.
    fn draw(ctx: &egui::Context, interface: &mut Interface, events: Vec<egui::Event>) -> bool {
        let mut changed = false;
        let mut events = Some(events);
        for frame in 0..30 {
            let size = egui::vec2(1180.0, 740.0);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                time: Some(f64::from(frame) / 60.0),
                events: events.take().unwrap_or_default(),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| changed |= interface.ui(ui));
            output.textures_delta.clear();
        }
        changed
    }

    #[test]
    fn the_chain_outlives_the_window() {
        let (rig, _) = rig();
        let open = || {
            let ctx = egui::Context::default();
            let interface = Interface::with_store(&ctx, rig.clone(), Store::default());
            (ctx, interface)
        };
        let (ctx, mut interface) = open();
        assert!(!draw(&ctx, &mut interface, Vec::new()));
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        draw(&ctx, &mut interface, vec![key(egui::Key::ArrowRight)]);
        assert!(draw(&ctx, &mut interface, vec![key(egui::Key::D)]));
        assert!(!draw(&ctx, &mut interface, Vec::new()));
        drop(interface);
        assert_eq!(rig.contents().session.chain().len(), 2);
        let (ctx, mut interface) = open();
        draw(&ctx, &mut interface, Vec::new());
        // The tempo is not the player's change.
        rig.set_tempo(Some(77.0));
        assert!(!draw(&ctx, &mut interface, Vec::new()));
        assert_eq!(rig.contents().session.tempo(), 77.0);
        // What the host brings is shown, and is nothing new to it.
        rig.restore(&Rig::default().save()).unwrap();
        assert!(!draw(&ctx, &mut interface, Vec::new()));
        assert!(rig.contents().session.chain().is_empty());
    }

    #[test]
    fn daw_midi_controls_bypass_and_snapshots_without_a_window() {
        use tonebench_engine::{CcMode, MidiBinding};

        let (rig, mut processor) = rig();
        let mut midi = rig.take_midi_sender().unwrap();
        {
            let mut contents = rig.contents();
            let id = contents.session.chain()[0].id;
            contents.session.set_midi_bypass(
                id,
                Some(MidiBinding::Cc {
                    channel: None,
                    number: 20,
                    mode: CcMode::Switch,
                }),
            );
            // Snapshot 1: +6 dB (0.1 -> ~0.2), Snapshot 2: 0 dB (0.1 -> ~0.1).
            contents.session.save_scene(0);
            contents.session.select_scene(1, false);
            contents.session.set_value(id, 0, 0.0);
            contents.session.select_scene(0, false);
            contents.session.commit();
        }
        rig.set_midi_settings(MidiSettings {
            snapshot_2: Some(MidiBinding::Cc {
                channel: None,
                number: 71,
                mode: CcMode::Toggle,
            }),
            ..MidiSettings::default()
        });
        let _keeper = Keeper::start(rig.clone());

        // Bypass the +6 dB gain pedal via DAW MIDI CC 20 = 0 (off) with no window open.
        midi.push(MidiMessage::ControlChange {
            channel: 0,
            controller: 20,
            value: 0,
        });
        let give_up = Instant::now() + Duration::from_secs(5);
        while (play(&mut processor) - 0.1).abs() > 0.005 {
            assert!(Instant::now() < give_up, "bypass did not take effect");
            thread::sleep(Duration::from_millis(2));
        }

        // Unbypass via DAW MIDI CC 20 = 127 (on).
        midi.push(MidiMessage::ControlChange {
            channel: 0,
            controller: 20,
            value: 127,
        });
        let give_up = Instant::now() + Duration::from_secs(5);
        while (play(&mut processor) - 0.2).abs() > 0.005 {
            assert!(Instant::now() < give_up, "unbypass did not take effect");
            thread::sleep(Duration::from_millis(2));
        }

        // Switch to Snapshot 2 (0 dB gain) via DAW MIDI CC 71 = 127.
        midi.push(MidiMessage::ControlChange {
            channel: 0,
            controller: 71,
            value: 127,
        });
        let give_up = Instant::now() + Duration::from_secs(5);
        while (play(&mut processor) - 0.1).abs() > 0.005 {
            assert!(Instant::now() < give_up, "snapshot 2 did not take effect");
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(rig.contents().session.active_scene(), 1);
    }
}
