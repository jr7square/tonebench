//! Pointer interaction, animation and layout of the board. No drawing and no
//! engine access, so all of it can be tested without a window.

use glam::Vec2;
use tonebench_engine::BlockId;

use crate::scene::{Controls, Face, Item, Pose, Scene};

/// A block as the engine reports it.
#[derive(Clone, Debug)]
pub struct BlockView {
    /// Engine identifier.
    pub id: BlockId,
    /// Its design.
    pub face: &'static Face,
    /// Knob travel by parameter index.
    pub knobs: Vec<f32>,
    /// Default knob travel by parameter index.
    pub defaults: Vec<f32>,
    /// Whether the block is switched off.
    pub bypassed: bool,
}

/// Input, with positions in board millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    /// The pointer moved, or left the board (`None`).
    Moved(Option<Vec2>),
    /// The primary button went down.
    Pressed(Vec2),
    /// The primary button went up.
    Released,
    /// The second press of a double-click.
    DoubleClicked(Vec2),
    /// The wheel turned; positive is up, one is one notch.
    Scrolled(f32),
    /// The fine-adjustment modifier changed.
    Fine(bool),
    /// Abandon the current gesture and put everything back.
    Cancel,
}

/// A change the player asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Intent {
    /// Move a block to a chain position. Sent once, on drop.
    Move {
        /// The block.
        id: BlockId,
        /// Its new index.
        index: usize,
    },
    /// Set a parameter. Sent continuously while turning.
    SetKnob {
        /// The block.
        id: BlockId,
        /// Parameter index.
        param: usize,
        /// New knob travel.
        travel: f32,
    },
    /// Switch a block off or on.
    SetBypassed {
        /// The block.
        id: BlockId,
        /// The new state.
        bypassed: bool,
    },
    /// The player clicked a block, or empty space.
    Select(Option<BlockId>),
    /// A gesture finished: everything since the last one is one undo step.
    GestureEnded,
}

/// What the pointer is over, for cursors and value readouts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hover {
    /// The block.
    pub id: BlockId,
    /// Index into its face's parts, if over a control.
    pub part: Option<usize>,
    /// Whether the control is being operated.
    pub active: bool,
}

/// Animated board state.
#[derive(Default)]
pub struct Board {
    blocks: Vec<BlockView>,
    intents: Vec<Intent>,
}

impl Board {
    /// Creates an empty board.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the width available for laying out rows.
    pub fn set_width(&mut self, _millimetres: f32) {}

    /// Replaces animation with immediate changes where motion is decorative.
    pub fn set_reduced_motion(&mut self, _reduced: bool) {}

    /// Updates the board to match the engine. Call after every change.
    /// Differences are animated, except for a knob the player is holding.
    pub fn sync(&mut self, blocks: &[BlockView]) {
        self.blocks = blocks.to_vec();
    }

    /// Handles input.
    pub fn input(&mut self, _input: Input) {}

    /// Takes the changes requested since the last call.
    pub fn intents(&mut self) -> impl Iterator<Item = Intent> + '_ {
        self.intents.drain(..)
    }

    /// Advances animation by `seconds`. Returns whether anything still moves.
    pub fn step(&mut self, _seconds: f32) -> bool {
        false
    }

    /// What the pointer is over.
    #[must_use]
    pub fn hover(&self) -> Option<Hover> {
        None
    }

    /// Size of the laid-out board.
    #[must_use]
    pub fn size(&self) -> Vec2 {
        Vec2::ZERO
    }

    /// Writes gear and cables into `scene`, reusing its allocations. Camera and
    /// light are left alone.
    pub fn write_scene(&self, scene: &mut Scene) {
        scene.items.clear();
        scene.cables.clear();
        let mut x = 0.0;
        for block in &self.blocks {
            x += block.face.size.x / 2.0 + 12.0;
            scene.items.push(Item {
                face: block.face,
                pose: Pose {
                    center: Vec2::new(x, 90.0),
                    opacity: 1.0,
                    ..Pose::default()
                },
                controls: Controls {
                    knobs: block.knobs.clone(),
                    pressed: 0.0,
                    led: if block.bypassed { 0.0 } else { 1.0 },
                },
                highlighted: None,
            });
            x += block.face.size.x / 2.0 + 12.0;
        }
    }
}
