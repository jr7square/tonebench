//! Keyboard commands.

use eframe::egui::{Key, KeyboardShortcut, ModifierNames, Modifiers};
use tonebench_engine::Side;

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
}

/// Travel per press.
const COARSE: f32 = 0.05;
const FINE: f32 = 0.005;

/// Finds the command for a key press.
#[must_use]
pub fn command(key: Key, modifiers: Modifiers) -> Option<Command> {
    let Modifiers { shift, alt, .. } = modifiers;
    if modifiers.command {
        return match (key, shift, alt) {
            (Key::N, false, false) => Some(Command::New),
            (Key::O, false, false) => Some(Command::Presets),
            (Key::S, false, false) => Some(Command::Save),
            (Key::S, true, false) => Some(Command::SaveAs),
            (Key::Z, false, false) => Some(Command::Undo),
            (Key::Z, true, false) | (Key::Y, false, false) => Some(Command::Redo),
            (Key::ArrowLeft, false, false) => Some(Command::Shift(-1)),
            (Key::ArrowRight, false, false) => Some(Command::Shift(1)),
            (Key::ArrowUp, false, false) => Some(Command::ShiftAcross(Side::A)),
            (Key::ArrowDown, false, false) => Some(Command::ShiftAcross(Side::B)),
            // On many keyboards, plus needs Shift.
            (Key::Plus | Key::Equals, _, false) => Some(Command::Zoom(1)),
            (Key::Minus, false, false) => Some(Command::Zoom(-1)),
            (Key::Num0, false, false) => Some(Command::Fit),
            _ => None,
        };
    }
    if alt && !shift && !modifiers.ctrl {
        return match key {
            Key::ArrowUp => Some(Command::Across(Side::A)),
            Key::ArrowDown => Some(Command::Across(Side::B)),
            _ => None,
        };
    }
    if alt || modifiers.ctrl {
        return None;
    }
    let step = if shift { FINE } else { COARSE };
    match key {
        Key::Questionmark | Key::F1 => Some(Command::Help),
        Key::ArrowUp => Some(Command::Turn(step)),
        Key::ArrowDown => Some(Command::Turn(-step)),
        _ if shift => None,
        Key::ArrowLeft => Some(Command::Previous),
        Key::ArrowRight => Some(Command::Next),
        Key::Home => Some(Command::TurnTo(0.0)),
        Key::End => Some(Command::TurnTo(1.0)),
        Key::R => Some(Command::Reset),
        Key::Enter => Some(Command::Type),
        Key::G => Some(Command::Gear),
        Key::A => Some(Command::Audio),
        Key::P => Some(Command::Presets),
        Key::PageUp => Some(Command::StepPreset(-1)),
        Key::PageDown => Some(Command::StepPreset(1)),
        Key::T => Some(Command::Tuner),
        Key::Space => Some(Command::Bypass),
        Key::S => Some(Command::Swap),
        Key::M => Some(Command::Stereo),
        Key::F => Some(Command::File),
        Key::D => Some(Command::Duplicate),
        Key::L => Some(Command::Parallel),
        Key::Y => Some(Command::Split),
        Key::W => Some(Command::Spread),
        Key::N => Some(Command::Follow),
        Key::B => Some(Command::Tap),
        Key::Delete | Key::Backspace => Some(Command::Remove),
        Key::Escape => Some(Command::Deselect),
        _ => None,
    }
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

/// Key combinations and what they do.
pub type Shortcut = (&'static [&'static str], &'static str);

/// Everything in the shortcut overlay: a heading, then keys and what they do.
pub const HELP: [(&str, &[Shortcut]); 7] = [
    (
        "Select",
        &[
            (&["\u{2190}", "\u{2192}"], "Previous or next pedal"),
            (&["Tab", "Shift+Tab"], "Next or previous control"),
            (&["Alt+\u{2191}", "Alt+\u{2193}"], "Upper or lower lane"),
            (&["Esc"], "Let go, or deselect"),
        ],
    ),
    (
        "Adjust",
        &[
            (&["\u{2191}", "\u{2193}"], "Turn up or down"),
            (&["Shift+\u{2191}", "Shift+\u{2193}"], "Turn finely"),
            (&["0\u{2013}9", "Enter"], "Type a value"),
            (&["Home", "End"], "Minimum or maximum"),
            (&["R"], "Reset to default"),
        ],
    ),
    (
        "Pedals",
        &[
            (&["Space"], "Bypass"),
            (&["M"], "Mono or stereo"),
            (&["CMD+\u{2190}", "CMD+\u{2192}"], "Move along the chain"),
            (&["G"], "Add gear"),
            (&["S"], "Swap"),
            (&["D"], "Duplicate"),
            (&["F"], "Choose an amp or cab model"),
            (&["Del"], "Remove"),
        ],
    ),
    (
        "Splits",
        &[
            (&["L"], "Add in parallel"),
            (&["Y"], "Split the path after it"),
            (&["CMD+\u{2191}", "CMD+\u{2193}"], "Move to the other lane"),
            (&["S"], "Swap the lanes of a split"),
            (&["W"], "Pan them left and right"),
            (&["Del"], "Remove split, keep pedals"),
        ],
    ),
    (
        "Preset",
        &[
            (&["CMD+Z"], "Undo"),
            (&["CMD+Shift+Z"], "Redo"),
            (&["CMD+S"], "Save"),
            (&["CMD+Shift+S"], "Save as"),
            (&["CMD+N"], "New"),
            (&["P"], "All presets"),
            (&["PgUp", "PgDn"], "Previous or next preset"),
            (&["A"], "Audio settings"),
            (&["T"], "Tuner"),
        ],
    ),
    (
        "Tempo",
        &[
            (&["B"], "Tap the tempo"),
            (&["N"], "Control follows the tempo"),
        ],
    ),
    (
        "Board",
        &[
            (&["CMD+PLUS", "CMD+\u{2212}"], "Zoom in or out"),
            (&["CMD+Wheel"], "Zoom to the pointer"),
            (&["CMD+0"], "Fit the whole chain"),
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

/// Text for a shortcut in a tooltip.
#[must_use]
pub fn shortcut(modifiers: Modifiers, key: Key) -> String {
    KeyboardShortcut::new(modifiers, key)
        .format(&ModifierNames::NAMES, cfg!(target_os = "macos"))
        .replace("Cmd+", "\u{2318}")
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
        assert_eq!(command(Key::Delete, Modifiers::SHIFT), None);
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
