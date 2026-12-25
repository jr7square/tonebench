//! Real-time signal chain.
//!
//! [`engine`] returns two halves. The [`Controller`] belongs to the UI and is
//! the source of truth for what the player sees. The [`Processor`] belongs to
//! the audio thread. They talk over lock-free queues, and effects removed from
//! the chain travel back to the controller to be freed.

mod controller;
mod preset;
mod processor;

pub use controller::{Block, Controller, Error};
pub use preset::{Preset, PresetBlock, PresetError};
pub use processor::Processor;

use tonebench_dsp::Effect;

/// Most blocks a chain can hold.
pub const MAX_BLOCKS: usize = 16;
/// Room for a full chain plus blocks that are still fading out.
const MAX_SLOTS: usize = MAX_BLOCKS * 3;
/// Most effect instances alive at once, including replaced ones.
const MAX_EFFECTS: usize = 128;
const COMMANDS: usize = 1024;

/// Identifies a block for as long as it exists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct BlockId(u32);

/// Desired chain order.
#[derive(Clone, Copy)]
struct Order {
    ids: [BlockId; MAX_SLOTS],
    len: usize,
}

impl Order {
    fn rank(&self, id: BlockId) -> usize {
        self.ids[..self.len]
            .iter()
            .position(|other| *other == id)
            .unwrap_or(usize::MAX)
    }
}

enum Command {
    /// Adds a block, silent until an `Order` places it.
    Insert(BlockId, Box<dyn Effect>),
    Remove(BlockId),
    Replace(BlockId, Box<dyn Effect>),
    Order(Order),
    Param(BlockId, usize, f32),
    Bypass(BlockId, bool),
    /// Applies the following structural changes behind one short output dip.
    Duck,
}

enum Garbage {
    Effect(Box<dyn Effect>),
    /// The block has left the chain completely.
    Block(BlockId),
}

/// Creates a connected controller and processor.
///
/// `max_block` is the largest slice processed at once; longer buffers are
/// split.
#[must_use]
pub fn engine(sample_rate: f32, max_block: usize) -> (Controller, Processor) {
    let (command_tx, command_rx) = rtrb::RingBuffer::new(COMMANDS);
    // Sized so that the audio thread can always return what it was given.
    let (garbage_tx, garbage_rx) = rtrb::RingBuffer::new(MAX_EFFECTS + MAX_SLOTS);
    (
        Controller::new(sample_rate, command_tx, garbage_rx),
        Processor::new(sample_rate, max_block, command_rx, garbage_tx),
    )
}
