//! Tonebench as a plugin for recording programs, in the formats VST3 and CLAP.

mod editor;
mod input;
mod window;

use std::{
    num::NonZeroU32,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use nice_plug::prelude::*;
use tonebench_app::app::hosted::{Keeper, MidiSender, Rig};
use tonebench_engine::{MidiMessage, Processor};

pub use editor::Board;

/// Key of the chain in a project. Never changes.
const RIG: &str = "rig";

/// What the host sees of the plugin.
struct Project {
    rig: Rig,
    /// Counts changes. Hosts only know by a parameter that there is something new to
    /// save, and the chain itself does not fit into parameters.
    changes: IntParam,
}

/// Number after which the count of changes begins again.
const CHANGES: i32 = 1000;

impl Project {
    fn new(rig: Rig) -> Self {
        let range = IntRange::Linear {
            min: 0,
            max: CHANGES,
        };
        let changes = IntParam::new("Changes", 0, range);
        Self {
            rig,
            changes: changes.hide().hide_in_generic_ui().non_automatable(),
        }
    }
}

// SAFETY: the pointer is to a field of this, which is never moved out of its `Arc`.
#[allow(unsafe_code)]
unsafe impl Params for Project {
    fn param_map(&self) -> Vec<(String, ParamPtr, String)> {
        vec![("changes".to_owned(), self.changes.as_ptr(), String::new())]
    }

    fn serialize_fields(&self) -> std::collections::BTreeMap<String, String> {
        [(RIG.to_owned(), self.rig.save())].into()
    }

    fn deserialize_fields(&self, fields: &std::collections::BTreeMap<String, String>) {
        if let Some(Err(error)) = fields.get(RIG).map(|text| self.rig.restore(text)) {
            eprintln!("Tonebench cannot read this project: {error}");
        }
    }
}

/// The plugin.
pub struct Tonebench {
    project: Arc<Project>,
    _keeper: Keeper,
    midi: Option<MidiSender>,
    playing: Option<Playing>,
    /// What the host was last told about the delay.
    latency: Arc<AtomicU32>,
    offline: bool,
}

/// An engine and the format it is for.
struct Playing {
    processor: Processor,
    sample_rate: f32,
    /// The right side where the host has only one.
    right: Vec<f32>,
}

impl Default for Tonebench {
    fn default() -> Self {
        let rig = Rig::default();
        let midi = rig.take_midi_sender();
        Self {
            _keeper: Keeper::start(rig.clone()),
            midi,
            project: Arc::new(Project::new(rig)),
            playing: None,
            latency: Arc::default(),
            offline: false,
        }
    }
}

const fn layout(inputs: u32, outputs: u32) -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(inputs),
        main_output_channels: NonZeroU32::new(outputs),
        ..AudioIOLayout::const_default()
    }
}

impl Plugin for Tonebench {
    const NAME: &'static str = "Tonebench";
    const VENDOR: &'static str = "Tonebench";
    const URL: &'static str = "https://github.com/jr7square/tonebench";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[layout(2, 2), layout(1, 2), layout(1, 1)];
    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;

    type Editor = Board;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.project.clone()
    }

    fn editor(&mut self, _executor: AsyncExecutor<Self>) -> Option<Board> {
        Some(Board::new(self.project.clone()))
    }

    fn activate(
        &mut self,
        _layout: &AudioIOLayout,
        config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.offline = config.process_mode == ProcessMode::Offline;
        let block = config.max_buffer_size as usize;
        match &mut self.playing {
            // Hosts do this for many reasons, and none of them should be heard.
            Some(playing) if playing.sample_rate == config.sample_rate => {
                playing.right.resize(block, 0.0);
            }
            playing => {
                *playing = Some(Playing {
                    processor: self.project.rig.start(config.sample_rate),
                    sample_rate: config.sample_rate,
                    right: vec![0.0; block],
                });
            }
        }
        if let Some(playing) = &self.playing {
            let latency = playing.processor.latency() as u32;
            self.latency.store(latency, Ordering::Relaxed);
            context.set_latency_samples(latency);
        }
        true
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let rig = &self.project.rig;
        rig.set_tempo(context.transport().tempo);
        while let Some(event) = context.next_event() {
            if let Some(message) = midi_from_event(&event)
                && let Some(midi) = &mut self.midi
            {
                midi.push(message);
            }
        }
        // Nobody waits for the sound while it is written to a file, so nothing in it
        // may be missing.
        while self.offline && rig.is_busy() {
            std::thread::sleep(Duration::from_millis(1));
        }
        let Some(playing) = &mut self.playing else {
            return ProcessStatus::Error("not active");
        };
        let played = catch_unwind(AssertUnwindSafe(|| playing.play(buffer.as_slice())));
        if played.is_err() {
            // An effect is broken, which must not take the project down as well.
            self.playing = None;
            for channel in buffer.as_slice() {
                channel.fill(0.0);
            }
            return ProcessStatus::Error("an effect stopped working");
        }
        let latency = playing.processor.latency() as u32;
        if self.latency.swap(latency, Ordering::Relaxed) != latency {
            context.set_latency_samples(latency);
        }
        // Delays and reverbs ring for as long as they like.
        ProcessStatus::KeepAlive
    }
}

/// Converts a DAW MIDI event into a [`MidiMessage`], without allocating.
fn midi_from_event(event: &NoteEvent<()>) -> Option<MidiMessage> {
    match *event {
        NoteEvent::MidiCC {
            channel, cc, value, ..
        } => Some(MidiMessage::ControlChange {
            channel: channel & 0x0F,
            controller: cc & 0x7F,
            value: (value * 127.0).round().clamp(0.0, 127.0) as u8,
        }),
        NoteEvent::NoteOn {
            channel,
            key,
            velocity,
            ..
        } => {
            let channel = channel.number().unwrap_or(0) & 0x0F;
            let note = key.number()? & 0x7F;
            let vel = (velocity * 127.0).round().clamp(0.0, 127.0) as u8;
            if vel == 0 {
                Some(MidiMessage::NoteOff { channel, note })
            } else {
                Some(MidiMessage::NoteOn {
                    channel,
                    note,
                    velocity: vel,
                })
            }
        }
        NoteEvent::NoteOff { channel, key, .. } => Some(MidiMessage::NoteOff {
            channel: channel.number().unwrap_or(0) & 0x0F,
            note: key.number()? & 0x7F,
        }),
        NoteEvent::MidiProgramChange {
            channel, program, ..
        } => Some(MidiMessage::ProgramChange {
            channel: channel & 0x0F,
            program: program & 0x7F,
        }),
        _ => None,
    }
}

impl Playing {
    fn play(&mut self, channels: &mut [&mut [f32]]) {
        match channels {
            [left, right, ..] => self.processor.process(left, right),
            [only] => {
                let right = &mut self.right[..only.len()];
                right.copy_from_slice(only);
                self.processor.process(only, right);
                for (left, right) in only.iter_mut().zip(right) {
                    *left = (*left + *right) / 2.0;
                }
            }
            [] => {}
        }
        for sample in channels.iter_mut().flat_map(|channel| channel.iter_mut()) {
            if !sample.is_finite() {
                *sample = 0.0;
            }
        }
    }
}

impl ClapPlugin for Tonebench {
    const CLAP_ID: &'static str = "io.github.jr7square.tonebench";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A pedalboard for guitar");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> =
        Some("https://github.com/jr7square/tonebench/issues");
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::MultiEffects,
        ClapFeature::Stereo,
        ClapFeature::Mono,
    ];
}

impl Vst3Plugin for Tonebench {
    const VST3_CLASS_ID: [u8; 16] = *b"TonebenchBoard01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[
        Vst3SubCategory::Fx,
        Vst3SubCategory::Distortion,
        Vst3SubCategory::Stereo,
    ];
}

/// The entry points that hosts look for.
#[allow(unsafe_code, missing_docs)]
mod entry {
    use super::{ClapPlugin, Plugin, Tonebench, Vst3Plugin};

    nice_plug::nice_export_clap!(Tonebench);
    nice_plug::nice_export_vst3!(Tonebench);

    const _: fn() = || {
        fn is<P: Plugin + ClapPlugin + Vst3Plugin>() {}
        is::<Tonebench>();
    };
}

#[cfg(test)]
mod tests {
    use nice_plug::midi::{Channel, Key, VoiceID};

    use super::*;

    #[test]
    fn converts_daw_note_and_cc_events_to_midi_messages() {
        let cc = NoteEvent::MidiCC {
            timing: 0,
            channel: 2,
            cc: 64,
            value: 1.0,
        };
        assert_eq!(
            midi_from_event(&cc),
            Some(MidiMessage::ControlChange {
                channel: 2,
                controller: 64,
                value: 127,
            })
        );

        let note_on = NoteEvent::NoteOn {
            timing: 0,
            voice_id: VoiceID::Wildcard,
            channel: Channel::Number(1),
            key: Key::Number(60),
            velocity: 0.5,
        };
        assert_eq!(
            midi_from_event(&note_on),
            Some(MidiMessage::NoteOn {
                channel: 1,
                note: 60,
                velocity: 64,
            })
        );

        let note_zero = NoteEvent::NoteOn {
            timing: 0,
            voice_id: VoiceID::Wildcard,
            channel: Channel::Number(1),
            key: Key::Number(60),
            velocity: 0.0,
        };
        assert_eq!(
            midi_from_event(&note_zero),
            Some(MidiMessage::NoteOff {
                channel: 1,
                note: 60,
            })
        );

        let pc = NoteEvent::MidiProgramChange {
            timing: 0,
            channel: 0,
            program: 3,
        };
        assert_eq!(
            midi_from_event(&pc),
            Some(MidiMessage::ProgramChange {
                channel: 0,
                program: 3,
            })
        );
    }
}
