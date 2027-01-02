//! Keyboard commands.

use eframe::egui::{Key, KeyboardShortcut, Modifiers};
use tonebench_engine::Side;

use super::value;

/// Something the player can do from the keyboard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// Start an empty preset.
    New,
    /// Show the presets.
    Presets,
    /// Go to a preset this many places on.
    StepPreset(isize),
    /// Save the preset.
    Save,
    /// Save the preset under another name.
    SaveAs,
    /// Undo one step.
    Undo,
    /// Redo one step.
    Redo,
    /// Show or hide the list of gear.
    Gear,
    /// Show the board larger or smaller by this many steps.
    Zoom(i8),
    /// Show the whole chain, and go on doing so.
    Fit,
    /// Show the audio settings.
    Audio,
    /// Show the MIDI settings and mappings.
    Midi,
    /// Show or hide the tuner.
    Tuner,
    /// Show or hide this list.
    Help,
    /// Select the previous block.
    Previous,
    /// Select the next block.
    Next,
    /// Turn the focused control by this much travel.
    Turn(f32),
    /// Turn the focused control to this travel.
    TurnTo(f32),
    /// Put the focused control back to its default.
    Reset,
    /// Type a value for the focused control.
    Type,
    /// Move the selected block by this many places.
    Shift(isize),
    /// Switch the selected block off or on.
    Bypass,
    /// Make the selected block stereo or mono.
    Stereo,
    /// Choose a replacement for the selected block.
    Swap,
    /// Choose another model for the selected amp or cab.
    File,
    /// Remove the selected block.
    Remove,
    /// Clear the selection.
    Deselect,
    /// Select a block in the lane on this side.
    Across(Side),
    /// Move the selected block to the lane on this side.
    ShiftAcross(Side),
    /// Add another copy of the selected block.
    Duplicate,
    /// Choose gear to play alongside the selected block.
    Parallel,
    /// Add an empty split after the selected block.
    Split,
    /// Pan the lanes of the selected split apart, or back together.
    Spread,
    /// Make the focused control follow the tempo, or stop following it.
    Follow,
    /// Tap the tempo.
    Tap,
    /// Switch to snapshot `0..4`.
    Snapshot(usize),
    /// Step to the previous (`-1`) or next (`1`) snapshot.
    StepSnapshot(isize),
}

const NONE: Modifiers = Modifiers::NONE;
const ALT: Modifiers = Modifiers::ALT;
const SHIFT: Modifiers = Modifiers::SHIFT;
const MAIN: Modifiers = Modifiers::COMMAND;
const MAIN_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::COMMAND
};

/// Every key and what it does. The help and the tooltips are made from this. If
/// several do the same, they show the first.
const KEYS: &[(Modifiers, Key, Command)] = &[
    (MAIN, Key::N, Command::New),
    (NONE, Key::P, Command::Presets),
    (MAIN, Key::O, Command::Presets),
    (NONE, Key::PageUp, Command::StepPreset(-1)),
    (NONE, Key::PageDown, Command::StepPreset(1)),
    (MAIN, Key::S, Command::Save),
    (MAIN_SHIFT, Key::S, Command::SaveAs),
    (MAIN, Key::Z, Command::Undo),
    (MAIN_SHIFT, Key::Z, Command::Redo),
    (MAIN, Key::Y, Command::Redo),
    (NONE, Key::G, Command::Gear),
    // On many keyboards, plus needs Shift.
    (MAIN, Key::Plus, Command::Zoom(1)),
    (MAIN_SHIFT, Key::Plus, Command::Zoom(1)),
    (MAIN, Key::Equals, Command::Zoom(1)),
    (MAIN_SHIFT, Key::Equals, Command::Zoom(1)),
    (MAIN, Key::Minus, Command::Zoom(-1)),
    (MAIN, Key::Num0, Command::Fit),
    (NONE, Key::A, Command::Audio),
    (NONE, Key::I, Command::Midi),
    (NONE, Key::T, Command::Tuner),
    // So does the question mark.
    (NONE, Key::Questionmark, Command::Help),
    (SHIFT, Key::Questionmark, Command::Help),
    (NONE, Key::F1, Command::Help),
    (SHIFT, Key::F1, Command::Help),
    (NONE, Key::ArrowLeft, Command::Previous),
    (NONE, Key::ArrowRight, Command::Next),
    (NONE, Key::ArrowUp, Command::Turn(value::COARSE)),
    (NONE, Key::ArrowDown, Command::Turn(-value::COARSE)),
    (SHIFT, Key::ArrowUp, Command::Turn(value::FINE)),
    (SHIFT, Key::ArrowDown, Command::Turn(-value::FINE)),
    (NONE, Key::Home, Command::TurnTo(0.0)),
    (NONE, Key::End, Command::TurnTo(1.0)),
    (NONE, Key::R, Command::Reset),
    (NONE, Key::Enter, Command::Type),
    (MAIN, Key::ArrowLeft, Command::Shift(-1)),
    (MAIN, Key::ArrowRight, Command::Shift(1)),
    (NONE, Key::Space, Command::Bypass),
    (NONE, Key::M, Command::Stereo),
    (NONE, Key::S, Command::Swap),
    (NONE, Key::F, Command::File),
    (NONE, Key::Delete, Command::Remove),
    (NONE, Key::Backspace, Command::Remove),
    (NONE, Key::Escape, Command::Deselect),
    (ALT, Key::ArrowUp, Command::Across(Side::A)),
    (ALT, Key::ArrowDown, Command::Across(Side::B)),
    (MAIN, Key::ArrowUp, Command::ShiftAcross(Side::A)),
    (MAIN, Key::ArrowDown, Command::ShiftAcross(Side::B)),
    (NONE, Key::D, Command::Duplicate),
    (NONE, Key::L, Command::Parallel),
    (NONE, Key::Y, Command::Split),
    (NONE, Key::W, Command::Spread),
    (NONE, Key::N, Command::Follow),
    (NONE, Key::B, Command::Tap),
    (ALT, Key::Num1, Command::Snapshot(0)),
    (ALT, Key::Num2, Command::Snapshot(1)),
    (ALT, Key::Num3, Command::Snapshot(2)),
    (ALT, Key::Num4, Command::Snapshot(3)),
    (NONE, Key::OpenBracket, Command::StepSnapshot(-1)),
    (NONE, Key::CloseBracket, Command::StepSnapshot(1)),
];

/// Finds the command for a key press.
#[must_use]
pub fn command(key: Key, modifiers: Modifiers) -> Option<Command> {
    // Where it is not the main modifier, Ctrl means something else.
    if modifiers.ctrl && !modifiers.command {
        return None;
    }
    let held = |m: Modifiers| (m.command, m.shift, m.alt);
    let is_it = |(wanted, other, _): &&(Modifiers, Key, Command)| {
        *other == key && held(*wanted) == held(modifiers)
    };
    KEYS.iter().find(is_it).map(|(_, _, command)| *command)
}

impl Command {
    /// Whether holding the key down repeats the command.
    #[must_use]
    pub fn repeats(self) -> bool {
        matches!(
            self,
            Self::Undo
                | Self::Redo
                | Self::Previous
                | Self::Next
                | Self::Turn(_)
                | Self::Shift(_)
                | Self::Zoom(_)
        )
    }

    /// Whether the command works on presets, so that it also applies while
    /// text is being typed.
    #[must_use]
    pub fn is_global(self) -> bool {
        matches!(self, Self::New | Self::Presets | Self::Save | Self::SaveAs)
    }

    /// Whether a focused button or list uses the same key.
    #[must_use]
    pub fn yields_to_focus(self) -> bool {
        matches!(
            self,
            Self::Previous
                | Self::Next
                | Self::Turn(_)
                | Self::TurnTo(_)
                | Self::Type
                | Self::Bypass
        )
    }

    /// Whether the command goes on with what came before it, instead of being
    /// an undo step of its own.
    #[must_use]
    pub fn continues(self) -> bool {
        matches!(self, Self::Turn(_) | Self::Tap)
    }
}

/// Something to press, as shown in the help.
#[derive(Clone, Copy, Debug)]
pub enum Press {
    /// Whatever carries out this command.
    Of(Command),
    /// Something that is not in the table of keys. `CMD` is the main modifier.
    Text(&'static str),
}

use Press::{Of, Text};

impl Press {
    /// The key caps to show.
    #[must_use]
    pub fn caps(self) -> Vec<&'static str> {
        match self {
            Of(command) => caps(command),
            Text(text) => text
                .split('+')
                .map(|cap| if cap == "CMD" { command_name() } else { cap })
                .collect(),
        }
    }
}

/// Key combinations and what they do.
pub type Shortcut = (&'static [Press], &'static str);

/// Everything in the shortcut overlay: a heading, then keys and what they do.
pub const HELP: [(&str, &[Shortcut]); 7] = [
    (
        "Select",
        &[
            (
                &[Of(Command::Previous), Of(Command::Next)],
                "Previous or next pedal",
            ),
            (
                &[Text("Tab"), Text("Shift+Tab")],
                "Next or previous control",
            ),
            (
                &[Of(Command::Across(Side::A)), Of(Command::Across(Side::B))],
                "Upper or lower lane",
            ),
            (&[Of(Command::Deselect)], "Let go, or deselect"),
        ],
    ),
    (
        "Adjust",
        &[
            (
                &[
                    Of(Command::Turn(value::COARSE)),
                    Of(Command::Turn(-value::COARSE)),
                ],
                "Turn up or down",
            ),
            (
                &[
                    Of(Command::Turn(value::FINE)),
                    Of(Command::Turn(-value::FINE)),
                ],
                "Turn finely",
            ),
            (&[Text("0\u{2013}9"), Of(Command::Type)], "Type a value"),
            (
                &[Of(Command::TurnTo(0.0)), Of(Command::TurnTo(1.0))],
                "Minimum or maximum",
            ),
            (&[Of(Command::Reset)], "Reset to default"),
        ],
    ),
    (
        "Pedals",
        &[
            (&[Of(Command::Bypass)], "Bypass"),
            (&[Of(Command::Stereo)], "Mono or stereo"),
            (
                &[Of(Command::Shift(-1)), Of(Command::Shift(1))],
                "Move along the chain",
            ),
            (&[Of(Command::Gear)], "Add gear"),
            (&[Of(Command::Swap)], "Swap"),
            (&[Of(Command::Duplicate)], "Duplicate"),
            (&[Of(Command::File)], "Choose an amp or cab model"),
            (&[Of(Command::Remove)], "Remove"),
        ],
    ),
    (
        "Splits",
        &[
            (&[Of(Command::Parallel)], "Add in parallel"),
            (&[Of(Command::Split)], "Split the path after it"),
            (
                &[
                    Of(Command::ShiftAcross(Side::A)),
                    Of(Command::ShiftAcross(Side::B)),
                ],
                "Move to the other lane",
            ),
            (&[Of(Command::Swap)], "Swap the lanes of a split"),
            (&[Of(Command::Spread)], "Pan them left and right"),
            (&[Of(Command::Remove)], "Remove split, keep pedals"),
        ],
    ),
    (
        "Preset",
        &[
            (&[Of(Command::Undo)], "Undo"),
            (&[Of(Command::Redo)], "Redo"),
            (&[Of(Command::Save)], "Save"),
            (&[Of(Command::SaveAs)], "Save as"),
            (&[Of(Command::New)], "New"),
            (&[Of(Command::Presets)], "All presets"),
            (
                &[Of(Command::StepPreset(-1)), Of(Command::StepPreset(1))],
                "Previous or next preset",
            ),
            (&[Of(Command::Audio)], "Audio settings"),
            (&[Of(Command::Midi)], "MIDI settings"),
            (&[Of(Command::Tuner)], "Tuner"),
            (&[Text("M")], "Mute the tuner"),
            (
                &[Of(Command::Snapshot(0)), Of(Command::Snapshot(1))],
                "Snapshot 1 or 2",
            ),
            (
                &[Of(Command::Snapshot(2)), Of(Command::Snapshot(3))],
                "Snapshot 3 or 4",
            ),
            (
                &[Of(Command::StepSnapshot(-1)), Of(Command::StepSnapshot(1))],
                "Previous or next snapshot",
            ),
        ],
    ),
    (
        "Tempo",
        &[
            (&[Of(Command::Tap)], "Tap the tempo"),
            (&[Of(Command::Follow)], "Note or free time"),
        ],
    ),
    (
        "Board",
        &[
            (
                &[Of(Command::Zoom(1)), Of(Command::Zoom(-1))],
                "Zoom in or out",
            ),
            (&[Text("CMD+Wheel")], "Zoom to the pointer"),
            (&[Of(Command::Fit)], "Fit the whole chain"),
        ],
    ),
];

/// Name of the platform's main shortcut modifier.
#[must_use]
pub fn command_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "\u{2318}"
    } else {
        "Ctrl"
    }
}

/// The keys to press together for a command.
fn caps(command: Command) -> Vec<&'static str> {
    let found = KEYS.iter().find(|(_, _, other)| *other == command);
    found.map_or_else(Vec::new, |(modifiers, key, _)| key_caps(*modifiers, *key))
}

fn key_caps(modifiers: Modifiers, key: Key) -> Vec<&'static str> {
    let modifiers = [
        (modifiers.command, command_name()),
        (modifiers.alt, "Alt"),
        (modifiers.shift, "Shift"),
    ];
    let held = modifiers.into_iter().filter(|(held, _)| *held);
    let key = match key {
        Key::ArrowLeft => "\u{2190}",
        Key::ArrowRight => "\u{2192}",
        Key::ArrowUp => "\u{2191}",
        Key::ArrowDown => "\u{2193}",
        Key::Escape => "Esc",
        Key::Delete => "Del",
        Key::PageUp => "PgUp",
        Key::PageDown => "PgDn",
        key => key.symbol_or_name(),
    };
    held.map(|(_, name)| name).chain([key]).collect()
}

/// Text for the keys of a command in a tooltip.
#[must_use]
pub fn label(command: Command) -> String {
    together(&caps(command))
}

/// Text for a key that only works in one place, and so is not a [`Command`].
#[must_use]
pub fn shortcut(keys: KeyboardShortcut) -> String {
    together(&key_caps(keys.modifiers, keys.logical_key))
}

fn together(caps: &[&str]) -> String {
    caps.join("+").replace("\u{2318}+", "\u{2318}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_keys_do_nothing_with_other_modifiers() {
        assert_eq!(command(Key::S, Modifiers::NONE), Some(Command::Swap));
        assert_eq!(command(Key::S, Modifiers::COMMAND), Some(Command::Save));
        let save_as = command(Key::S, Modifiers::COMMAND | Modifiers::SHIFT);
        assert_eq!(save_as, Some(Command::SaveAs));
        assert_eq!(command(Key::S, Modifiers::ALT), None);
        // As on macOS, where this is not the main modifier.
        assert_eq!(command(Key::S, Modifiers::CTRL), None);
        assert_eq!(command(Key::Delete, Modifiers::SHIFT), None);
    }

    #[test]
    fn the_help_has_every_command_and_a_key_for_all_it_has() {
        let presses =
            || (HELP.iter()).flat_map(|(_, rows)| rows.iter().flat_map(|(keys, _)| *keys));
        for press in presses() {
            assert!(!press.caps().is_empty(), "{press:?}");
        }
        let listed: Vec<_> = presses()
            .filter_map(|press| match press {
                Of(command) => Some(*command),
                Text(_) => None,
            })
            .collect();
        for (_, key, command) in KEYS {
            // Whoever sees the help has found out about this one.
            let known = *command == Command::Help || listed.contains(command);
            assert!(known, "{key:?}: {command:?}");
        }
    }

    #[test]
    fn no_key_has_two_meanings() {
        for (index, (modifiers, key, _)) in KEYS.iter().enumerate() {
            let same = |(other, others_key, _): &&(Modifiers, Key, Command)| {
                other == modifiers && others_key == key
            };
            let first = KEYS.iter().position(|entry| same(&entry));
            assert_eq!(first, Some(index), "{modifiers:?} {key:?}");
        }
    }

    #[test]
    fn plus_zooms_in_with_or_without_shift() {
        let zoom_in = Some(Command::Zoom(1));
        assert_eq!(command(Key::Equals, Modifiers::COMMAND), zoom_in);
        let shifted = Modifiers::COMMAND | Modifiers::SHIFT;
        assert_eq!(command(Key::Plus, shifted), zoom_in);
        assert_eq!(
            command(Key::Minus, Modifiers::COMMAND),
            Some(Command::Zoom(-1))
        );
        assert_eq!(command(Key::Num0, Modifiers::COMMAND), Some(Command::Fit));
        assert_eq!(command(Key::Num0, Modifiers::NONE), None);
    }

    #[test]
    fn shift_turns_finely() {
        let turn = |modifiers| match command(Key::ArrowDown, modifiers) {
            Some(Command::Turn(travel)) => travel,
            other => panic!("{other:?}"),
        };
        assert!(turn(Modifiers::NONE) < turn(Modifiers::SHIFT));
        assert!(turn(Modifiers::SHIFT) < 0.0);
    }
}
