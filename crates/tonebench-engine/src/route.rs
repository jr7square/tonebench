//! Parallel signal paths.
//!
//! A split is a block with two lanes. The signal is copied into both (the
//! Y-split) and mixed again after them (the reverse Y). Lanes hold any blocks,
//! including further splits.

use tonebench_dsp::{Descriptor, Effect, Kind, ParamSpec, Taper};

use crate::BlockId;

/// How deep splits can be nested: a split within a split within a split, for up
/// to eight paths side by side.
pub const MAX_DEPTH: usize = 3;

/// One of the two paths of a split.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    /// The upper path.
    A,
    /// The lower path.
    B,
}

impl Side {
    pub(crate) fn index(self) -> usize {
        self as usize
    }

    pub(crate) fn other(self) -> Self {
        match self {
            Self::A => Self::B,
            Self::B => Self::A,
        }
    }
}

/// A path that holds blocks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lane {
    /// The path from the input to the output.
    #[default]
    Main,
    /// A path of the split with this identifier.
    Branch(BlockId, Side),
}

/// A position in a chain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// The path.
    pub lane: Lane,
    /// Position among the blocks directly in that path. A split counts as one,
    /// whatever its lanes hold. Too large means the end.
    pub index: usize,
}

impl From<usize> for Place {
    /// A position in the main path.
    fn from(index: usize) -> Self {
        Self {
            lane: Lane::Main,
            index,
        }
    }
}

const fn level(id: &'static str, name: &'static str) -> ParamSpec {
    ParamSpec {
        id,
        name,
        unit: "dB",
        min: -60.0,
        max: 6.0,
        // Two equal lanes add up to the level that went in.
        default: -6.0206,
        taper: Taper::Linear,
    }
}

const fn pan(id: &'static str, name: &'static str) -> ParamSpec {
    ParamSpec {
        id,
        name,
        unit: "%",
        min: -100.0,
        max: 100.0,
        default: 0.0,
        taper: Taper::Linear,
    }
}

/// The split. Its parameters belong to the mixer that joins the lanes.
pub static SPLIT: Descriptor = Descriptor {
    id: "split",
    name: "Split",
    kind: Kind::Utility,
    about: "Sends the signal down two paths and joins them again: two amps, or a dry and a wet one.",
    inspired_by: None,
    params: &[
        level("level_a", "Level A"),
        level("level_b", "Level B"),
        pan("pan_a", "Pan A"),
        pan("pan_b", "Pan B"),
        ParamSpec {
            id: "invert_b",
            name: "Invert B",
            unit: "",
            min: 0.0,
            max: 1.0,
            default: 0.0,
            taper: Taper::Linear,
        },
    ],
    create: |_| Box::new(Nothing),
};

/// The mixing is done by the processor.
struct Nothing;

impl Effect for Nothing {
    fn set_param(&mut self, _index: usize, _value: f32) {}
    fn reset(&mut self) {}
    fn process(&mut self, _left: &mut [f32], _right: &mut [f32]) {}
}
