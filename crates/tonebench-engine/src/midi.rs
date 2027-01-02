//! MIDI messages and bindings.
//!
//! Pure data types shared by presets, settings, standalone MIDI input, and the
//! VST3/CLAP plugin. Performs no I/O.

use std::fmt;

use serde::{Deserialize, Serialize};

/// A parsed MIDI channel voice message relevant to controlling Tonebench.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MidiMessage {
    /// Control Change (`0xB0..=0xBF`). `channel` is `0..16`, `controller` and `value` are `0..128`.
    ControlChange {
        /// Zero-based MIDI channel (`0..16`).
        channel: u8,
        /// Controller number (`0..128`).
        controller: u8,
        /// Controller value (`0..128`).
        value: u8,
    },
    /// Note On (`0x90..=0x9F`) with non-zero velocity.
    NoteOn {
        /// Zero-based MIDI channel (`0..16`).
        channel: u8,
        /// MIDI note number (`0..128`).
        note: u8,
        /// Velocity (`1..128`).
        velocity: u8,
    },
    /// Note Off (`0x80..=0x8F`) or Note On with velocity 0.
    NoteOff {
        /// Zero-based MIDI channel (`0..16`).
        channel: u8,
        /// MIDI note number (`0..128`).
        note: u8,
    },
    /// Program Change (`0xC0..=0xCF`).
    ProgramChange {
        /// Zero-based MIDI channel (`0..16`).
        channel: u8,
        /// Program number (`0..128`).
        program: u8,
    },
}

impl MidiMessage {
    /// Parses a raw MIDI 1.0 message slice (as delivered by OS MIDI APIs).
    /// Returns `None` for SysEx, real-time, or unsupported/malformed messages.
    #[must_use]
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let &status = bytes.first()?;
        if !(0x80..0xF0).contains(&status) {
            return None;
        }
        let kind = status & 0xF0;
        let channel = status & 0x0F;
        match kind {
            0x80 => {
                let note = *bytes.get(1)? & 0x7F;
                Some(Self::NoteOff { channel, note })
            }
            0x90 => {
                let note = *bytes.get(1)? & 0x7F;
                let velocity = *bytes.get(2)? & 0x7F;
                if velocity == 0 {
                    Some(Self::NoteOff { channel, note })
                } else {
                    Some(Self::NoteOn {
                        channel,
                        note,
                        velocity,
                    })
                }
            }
            0xB0 => {
                let controller = *bytes.get(1)? & 0x7F;
                let value = *bytes.get(2)? & 0x7F;
                Some(Self::ControlChange {
                    channel,
                    controller,
                    value,
                })
            }
            0xC0 => {
                let program = *bytes.get(1)? & 0x7F;
                Some(Self::ProgramChange { channel, program })
            }
            _ => None,
        }
    }

    /// One-based MIDI channel (`1..=16`).
    #[must_use]
    pub const fn channel_number(self) -> u8 {
        let zero_based = match self {
            Self::ControlChange { channel, .. }
            | Self::NoteOn { channel, .. }
            | Self::NoteOff { channel, .. }
            | Self::ProgramChange { channel, .. } => channel,
        };
        (zero_based & 0x0F) + 1
    }

    /// Whether this message passes a global channel filter (`None` = Omni, `Some(1..=16)`).
    #[must_use]
    pub fn matches_channel(self, filter: Option<u8>) -> bool {
        filter.is_none_or(|wanted| wanted == self.channel_number())
    }
}

/// How a Control Change message drives a pedal bypass switch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CcMode {
    /// Every CC with value >= 64 toggles the switch (ideal for momentary footswitches).
    #[default]
    Toggle,
    /// Values >= 64 switch the pedal on, values < 64 bypass it (ideal for DAW automation
    /// and latching foot controllers).
    Switch,
}

impl CcMode {
    fn is_default(&self) -> bool {
        *self == Self::Toggle
    }
}

/// What a matched bypass binding asks a pedal to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchAction {
    /// Flip between on and bypassed.
    Toggle,
    /// Explicitly set bypassed (`true` = bypassed, `false` = on).
    SetBypassed(bool),
}

/// A MIDI message that triggers a control or action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MidiBinding {
    /// Control Change message (`0..=127`).
    Cc {
        /// Optional one-based MIDI channel (`1..=16`). `None` matches any channel.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        channel: Option<u8>,
        /// Controller number (`0..=127`).
        number: u8,
        /// How CC values drive a pedal bypass switch. Ignored for momentary triggers.
        #[serde(default, skip_serializing_if = "CcMode::is_default")]
        mode: CcMode,
    },
    /// Note On message (`0..=127`).
    Note {
        /// Optional one-based MIDI channel (`1..=16`). `None` matches any channel.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        channel: Option<u8>,
        /// Note number (`0..=127`).
        number: u8,
    },
    /// Program Change message (`0..=127`).
    Program {
        /// Optional one-based MIDI channel (`1..=16`). `None` matches any channel.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        channel: Option<u8>,
        /// Program number (`0..=127`).
        number: u8,
    },
}

impl MidiBinding {
    /// Builds a binding from a learned incoming MIDI message.
    /// Returns `None` for Note Off messages so releasing a key/pad does not overwrite a binding.
    #[must_use]
    pub fn learn(message: MidiMessage, mode: CcMode) -> Option<Self> {
        match message {
            MidiMessage::ControlChange { controller, .. } => Some(Self::Cc {
                channel: None,
                number: controller & 0x7F,
                mode,
            }),
            MidiMessage::NoteOn { note, .. } => Some(Self::Note {
                channel: None,
                number: note & 0x7F,
            }),
            MidiMessage::ProgramChange { program, .. } => Some(Self::Program {
                channel: None,
                number: program & 0x7F,
            }),
            MidiMessage::NoteOff { .. } => None,
        }
    }

    /// Clamps channel (`1..=16`) and message number (`0..=127`) into valid MIDI ranges.
    #[must_use]
    pub fn sanitized(self) -> Self {
        let clamp_ch = |ch: Option<u8>| ch.filter(|&c| (1..=16).contains(&c));
        match self {
            Self::Cc {
                channel,
                number,
                mode,
            } => Self::Cc {
                channel: clamp_ch(channel),
                number: number.min(127),
                mode,
            },
            Self::Note { channel, number } => Self::Note {
                channel: clamp_ch(channel),
                number: number.min(127),
            },
            Self::Program { channel, number } => Self::Program {
                channel: clamp_ch(channel),
                number: number.min(127),
            },
        }
    }

    /// Returns whether this binding triggers a momentary action (tap tempo, snapshot select,
    /// preset step).
    #[must_use]
    pub fn triggers(self, message: MidiMessage) -> bool {
        match (self, message) {
            (
                Self::Cc {
                    channel, number, ..
                },
                MidiMessage::ControlChange {
                    controller, value, ..
                },
            ) => message.matches_channel(channel) && controller == number && value >= 64,
            (Self::Note { channel, number }, MidiMessage::NoteOn { note, .. }) => {
                message.matches_channel(channel) && note == number
            }
            (Self::Program { channel, number }, MidiMessage::ProgramChange { program, .. }) => {
                message.matches_channel(channel) && program == number
            }
            _ => false,
        }
    }

    /// Evaluates this binding as a pedal bypass switch.
    #[must_use]
    pub fn switch_action(self, message: MidiMessage) -> Option<SwitchAction> {
        match (self, message) {
            (
                Self::Cc {
                    channel,
                    number,
                    mode,
                },
                MidiMessage::ControlChange {
                    controller, value, ..
                },
            ) if message.matches_channel(channel) && controller == number => match mode {
                CcMode::Switch => Some(SwitchAction::SetBypassed(value < 64)),
                CcMode::Toggle => (value >= 64).then_some(SwitchAction::Toggle),
            },
            (Self::Note { channel, number }, MidiMessage::NoteOn { note, .. })
                if message.matches_channel(channel) && note == number =>
            {
                Some(SwitchAction::Toggle)
            }
            (Self::Program { channel, number }, MidiMessage::ProgramChange { program, .. })
                if message.matches_channel(channel) && program == number =>
            {
                Some(SwitchAction::Toggle)
            }
            _ => None,
        }
    }

    /// Flips `CcMode` between `Toggle` and `Switch` if this is a CC binding.
    #[must_use]
    pub fn with_toggled_mode(self) -> Self {
        match self {
            Self::Cc {
                channel,
                number,
                mode,
            } => Self::Cc {
                channel,
                number,
                mode: match mode {
                    CcMode::Toggle => CcMode::Switch,
                    CcMode::Switch => CcMode::Toggle,
                },
            },
            other => other,
        }
    }

    /// Compact badge label (e.g. `CC 42`, `C4`, `PC 3`).
    #[must_use]
    pub fn short_label(self) -> String {
        match self {
            Self::Cc { number, .. } => format!("CC {number}"),
            Self::Note { number, .. } => note_name(number),
            Self::Program { number, .. } => format!("PC {}", number + 1),
        }
    }

    /// Full human-readable description including optional channel.
    #[must_use]
    pub fn label(self) -> String {
        let ch = match self {
            Self::Cc { channel, .. }
            | Self::Note { channel, .. }
            | Self::Program { channel, .. } => channel,
        };
        let prefix = ch.map_or_else(String::new, |c| format!("Ch {c} \u{b7} "));
        match self {
            Self::Cc { number, .. } => format!("{prefix}CC {number}"),
            Self::Note { number, .. } => format!("{prefix}Note {} ({number})", note_name(number)),
            Self::Program { number, .. } => format!("{prefix}PC {}", number + 1),
        }
    }
}

impl fmt::Display for MidiBinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label())
    }
}

/// Standard note name for a MIDI note number (`60` -> `"C4"`).
#[must_use]
pub fn note_name(note: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    let octave = i16::from(note / 12) - 1;
    format!("{}{octave}", NAMES[usize::from(note % 12)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_channel_voice_messages_and_ignores_others() {
        assert_eq!(
            MidiMessage::parse(&[0xB2, 64, 127]),
            Some(MidiMessage::ControlChange {
                channel: 2,
                controller: 64,
                value: 127,
            })
        );
        assert_eq!(
            MidiMessage::parse(&[0x90, 60, 100]),
            Some(MidiMessage::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100,
            })
        );
        // Note On with velocity 0 is Note Off.
        assert_eq!(
            MidiMessage::parse(&[0x90, 60, 0]),
            Some(MidiMessage::NoteOff {
                channel: 0,
                note: 60,
            })
        );
        assert_eq!(
            MidiMessage::parse(&[0xC3, 5]),
            Some(MidiMessage::ProgramChange {
                channel: 3,
                program: 5,
            })
        );
        assert_eq!(MidiMessage::parse(&[0xF8]), None);
        assert_eq!(MidiMessage::parse(&[0xF0, 0x7E, 0xF7]), None);
        assert_eq!(MidiMessage::parse(&[0xB0, 1]), None);
    }

    #[test]
    fn cc_toggle_and_switch_modes_behave_as_expected() {
        let toggle = MidiBinding::Cc {
            channel: None,
            number: 20,
            mode: CcMode::Toggle,
        };
        let high = MidiMessage::ControlChange {
            channel: 0,
            controller: 20,
            value: 127,
        };
        let low = MidiMessage::ControlChange {
            channel: 0,
            controller: 20,
            value: 0,
        };
        assert_eq!(toggle.switch_action(high), Some(SwitchAction::Toggle));
        assert_eq!(toggle.switch_action(low), None);

        let switch = toggle.with_toggled_mode();
        assert_eq!(
            switch.switch_action(high),
            Some(SwitchAction::SetBypassed(false))
        );
        assert_eq!(
            switch.switch_action(low),
            Some(SwitchAction::SetBypassed(true))
        );
    }

    #[test]
    fn note_off_does_not_learn_or_trigger() {
        let off = MidiMessage::NoteOff {
            channel: 0,
            note: 48,
        };
        assert_eq!(MidiBinding::learn(off, CcMode::Toggle), None);
        let binding = MidiBinding::Note {
            channel: None,
            number: 48,
        };
        assert!(!binding.triggers(off));
        assert!(binding.triggers(MidiMessage::NoteOn {
            channel: 4,
            note: 48,
            velocity: 90,
        }));
    }
}
