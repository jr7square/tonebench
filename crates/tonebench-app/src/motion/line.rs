//! The chain as a flat line of gear.
//!
//! A split takes three places: the box where its lanes begin, a divider between
//! lane A and lane B, and the box where they join. Between any two places is
//! exactly one position to drop gear at, so moving gear anywhere, lanes and
//! nested splits included, is moving a run of places along the line.

use std::ops::Range;

use glam::Vec2;
use tonebench_engine::{BlockId, Lane, Place, Side};

use super::BlockView;
use super::pedal::{face_of, jack_line};

/// One of the boxes on the board. A split has two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Key {
    pub id: BlockId,
    /// Whether it is the box that joins the lanes of a split.
    pub merge: bool,
}

impl From<BlockId> for Key {
    fn from(id: BlockId) -> Self {
        Self { id, merge: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Pedal,
    /// Where the lanes of a split begin.
    Open,
    /// Between the lanes. Takes no space.
    Divider,
    /// Where they join.
    Close,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Token {
    pub kind: Kind,
    pub id: BlockId,
    pub size: Vec2,
    /// Height of its sockets relative to its centre.
    pub jacks: f32,
    /// Which pedal it is, unless it is a divider.
    pub pedal: usize,
}

impl Token {
    pub fn key(&self) -> Key {
        Key {
            id: self.id,
            merge: self.kind == Kind::Close,
        }
    }
}

/// Lines up blocks. Next to each token is the index of the view it stands for.
/// Blocks in lanes that do not exist go to
/// the main path.
pub(super) fn line_up(blocks: &[BlockView]) -> Vec<(Token, usize)> {
    let mut line: Vec<(Token, usize)> = Vec::with_capacity(blocks.len() * 2);
    // Splits whose lanes are being filled: index of the view, and the lane.
    let mut open: Vec<(usize, Side)> = Vec::new();
    let mut pedals = 0..;
    let mut add = |line: &mut Vec<_>, kind, view: usize| {
        let block: &BlockView = &blocks[view];
        let (size, jacks, pedal) = if kind == Kind::Divider {
            (Vec2::ZERO, 0.0, usize::MAX)
        } else {
            let face = face_of(block, kind == Kind::Close);
            (
                face.size,
                jack_line(face),
                pedals.next().unwrap_or_default(),
            )
        };
        let id = block.id;
        let token = Token {
            kind,
            id,
            size,
            jacks,
            pedal,
        };
        line.push((token, view));
    };
    for (view, block) in blocks.iter().enumerate() {
        if blocks[..view].iter().any(|other| other.id == block.id) {
            continue;
        }
        while let Some((split, side)) = open.last_mut() {
            let id = blocks[*split].id;
            if block.lane == Lane::Branch(id, *side) {
                break;
            }
            if *side == Side::A {
                add(&mut line, Kind::Divider, *split);
                *side = Side::B;
            } else {
                add(&mut line, Kind::Close, *split);
                open.pop();
            }
        }
        if block.merge.is_some() {
            add(&mut line, Kind::Open, view);
            open.push((view, Side::A));
        } else {
            add(&mut line, Kind::Pedal, view);
        }
    }
    while let Some((split, side)) = open.pop() {
        if side == Side::A {
            add(&mut line, Kind::Divider, split);
        }
        add(&mut line, Kind::Close, split);
    }
    line
}

/// The run of places that starts at `start`: a pedal, or a split with all it
/// holds.
pub(super) fn unit_from(line: &[Token], start: usize) -> Range<usize> {
    let mut depth = 0;
    for (index, token) in line.iter().enumerate().skip(start) {
        match token.kind {
            Kind::Open => depth += 1,
            Kind::Close => depth -= 1,
            Kind::Pedal | Kind::Divider => {}
        }
        if depth == 0 {
            return start..index + 1;
        }
    }
    start..line.len()
}

/// The pedal or split that ends just before `end`, if any does.
pub(super) fn unit_before(line: &[Token], end: usize) -> Option<Range<usize>> {
    let last = end.checked_sub(1)?;
    match line[last].kind {
        Kind::Pedal => Some(last..end),
        Kind::Close => {
            let id = line[last].id;
            let is_start = |token: &Token| token.kind == Kind::Open && token.id == id;
            Some(line[..last].iter().rposition(is_start)?..end)
        }
        Kind::Open | Kind::Divider => None,
    }
}

/// The pedal or split that starts at `start`, if any does.
pub(super) fn unit_after(line: &[Token], start: usize) -> Option<Range<usize>> {
    match line.get(start)?.kind {
        Kind::Pedal | Kind::Open => Some(unit_from(line, start)),
        Kind::Divider | Kind::Close => None,
    }
}

/// The position in the chain just before `gap`.
pub(super) fn place(line: &[Token], gap: usize) -> Place {
    let mut start = gap;
    let mut index = 0;
    while let Some(unit) = unit_before(line, start) {
        start = unit.start;
        index += 1;
    }
    let lane = match start.checked_sub(1).map(|before| line[before]) {
        None => Lane::Main,
        Some(token) if token.kind == Kind::Divider => Lane::Branch(token.id, Side::B),
        Some(token) => Lane::Branch(token.id, Side::A),
    };
    Place { lane, index }
}
