//! Trees stored as flat lists: a split, its lane A, its lane B.

use crate::{BlockId, Lane, Place, Side};

/// Something with a place in a flat tree.
pub(crate) trait Node {
    fn id(&self) -> BlockId;
    fn lane(&self) -> Lane;
}

/// A block of the processor's chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub id: BlockId,
    pub lane: Lane,
}

impl Node for Entry {
    fn id(&self) -> BlockId {
        self.id
    }
    fn lane(&self) -> Lane {
        self.lane
    }
}

/// How many nodes, including nested ones, `lane` holds if it starts at the
/// first of `nodes`.
pub(crate) fn lane_len(nodes: &[impl Node], lane: Lane) -> usize {
    let mut end = 0;
    while nodes.get(end).is_some_and(|node| node.lane() == lane) {
        end += span(&nodes[end..]);
    }
    end
}

/// How many nodes belong to the first one, including itself.
pub(crate) fn span(nodes: &[impl Node]) -> usize {
    let Some(first) = nodes.first() else { return 0 };
    let a = lane_len(&nodes[1..], Lane::Branch(first.id(), Side::A));
    1 + a + lane_len(&nodes[1 + a..], Lane::Branch(first.id(), Side::B))
}

/// Where in the list a node must be inserted to end up at `place`. `None` if
/// there is no such lane.
pub(crate) fn position(nodes: &[impl Node], place: Place) -> Option<usize> {
    let mut at = match place.lane {
        Lane::Main => 0,
        Lane::Branch(split, side) => {
            let start = 1 + nodes.iter().position(|node| node.id() == split)?;
            match side {
                Side::A => start,
                Side::B => start + lane_len(&nodes[start..], Lane::Branch(split, Side::A)),
            }
        }
    };
    for _ in 0..place.index {
        if nodes.get(at).is_none_or(|node| node.lane() != place.lane) {
            break;
        }
        at += span(&nodes[at..]);
    }
    Some(at)
}
