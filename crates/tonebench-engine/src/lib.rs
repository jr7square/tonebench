//! Real-time signal chain.
//!
//! [`engine`] returns two halves. The [`Controller`] belongs to the UI and is
//! the source of truth for what the player sees. The [`Processor`] belongs to
//! the audio thread. They talk over lock-free queues, and effects removed from
//! the chain travel back to the controller to be freed.
//!
//! Effects that need a file, such as captures, are registered with
//! [`engine_with_files`] and loaded on worker threads.

mod chain;
mod controller;
mod file;
mod meter;
mod preset;
mod processor;
mod route;
mod slot;
mod split;
mod tap;
#[cfg(test)]
mod tests;
mod tree;

use std::sync::{Arc, atomic::AtomicU32};

pub use controller::{Block, Controller, Error, GAIN_RANGE_DB};
pub use file::{BlockFile, FileKind, FileStatus, LoadError, Loader};
pub use meter::{Level, Levels};
pub use preset::{Preset, PresetBlock, PresetError, PresetFile};
pub use processor::Processor;
pub use route::{Lane, MAX_DEPTH, Place, SPLIT, Side};

use tonebench_dsp::{Descriptor, Effect};

use slot::Body;
use split::Split;
use tree::Entry;

/// Most blocks a chain can hold, counting splits and the blocks in their lanes.
pub const MAX_BLOCKS: usize = 32;
/// Room for a full chain plus blocks that are still fading out.
const MAX_SLOTS: usize = MAX_BLOCKS * 3;
/// Most effect instances and splits alive at once, including replaced ones.
const MAX_EFFECTS: usize = 128;
/// Most arrangements on their way to or back from the processor.
const MAX_ORDERS: usize = 256;
const COMMANDS: usize = 1024;

/// Built-in effects whose sound carries on after their input stops.
const RINGING: [&str; 2] = ["delay", "reverb"];

/// Whether bypassing or removing this built-in effect lets its echoes finish
/// instead of cutting them off.
#[must_use]
pub fn rings_out(effect: &Descriptor) -> bool {
    RINGING.contains(&effect.id)
}

/// Identifies a block for as long as it exists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct BlockId(u32);

impl BlockId {
    /// Makes an identifier for use outside an engine. An engine makes its own.
    #[must_use]
    pub fn new(number: u32) -> Self {
        Self(number)
    }
}

/// An effect instance on its way to, in, or back from the chain.
struct Unit {
    effect: Box<dyn Effect>,
    /// Whether its tail is allowed to finish.
    rings: bool,
}

enum Command {
    Insert {
        id: BlockId,
        body: Body,
        bypassed: bool,
        stereo: bool,
        /// Where to report the block's output peak.
        peak: Arc<AtomicU32>,
    },
    /// Lets a block fade out, with everything in its lanes if it is a split.
    Remove(BlockId),
    /// Removes a split whose blocks stay. Comes with their new order.
    Dissolve(BlockId),
    Replace(BlockId, Unit),
    /// Every block, including departing ones, as a flat tree.
    Order(Vec<Entry>),
    Param(BlockId, usize, f32),
    Bypass(BlockId, bool),
    Stereo(BlockId, bool),
    /// Applies the following structural changes behind one short output dip,
    /// without tails from the old chain.
    Duck,
    InputGain(f32),
    OutputGain(f32),
    Mute(bool),
}

enum Garbage {
    Unit(Unit),
    Split(Box<Split>),
    Order(Vec<Entry>),
    /// The block has left the chain completely.
    Block(BlockId, Arc<AtomicU32>),
}

/// Creates a connected controller and processor with the built-in effects.
///
/// `max_block` is the largest slice processed at once; longer buffers are
/// split.
#[must_use]
pub fn engine(sample_rate: f32, max_block: usize) -> (Controller, Processor) {
    engine_with_files(sample_rate, max_block, &[])
}

/// Like [`engine`], and also offers effects that are loaded from files.
#[must_use]
pub fn engine_with_files(
    sample_rate: f32,
    max_block: usize,
    kinds: &'static [FileKind],
) -> (Controller, Processor) {
    let (command_tx, command_rx) = rtrb::RingBuffer::new(COMMANDS);
    // Sized so that the audio thread can always return what it was given.
    let (garbage_tx, garbage_rx) = rtrb::RingBuffer::new(MAX_EFFECTS + MAX_SLOTS + MAX_ORDERS);
    let (tap_writer, tap_reader) = tap::tap(sample_rate);
    let meters = Arc::default();
    (
        Controller::new(
            sample_rate,
            kinds,
            command_tx,
            garbage_rx,
            Arc::clone(&meters),
            tap_reader,
        ),
        Processor::new(
            sample_rate,
            max_block,
            command_rx,
            garbage_tx,
            meters,
            tap_writer,
        ),
    )
}
