//! Finding one's way in a chain with parallel lanes.
//!
//! A chain is a flat list: a split, then everything in its lane A, then
//! everything in its lane B. These functions work on any such list, so that the
//! session and the engine are read in the same way.

use std::ops::Range;

use tonebench_engine::{BlockId, Lane, MAX_DEPTH, Place, SPLIT, Side};

/// Something in a chain.
pub trait Routed {
    /// Identifies it within the list.
    fn id(&self) -> BlockId;
    /// The path it is directly in.
    fn lane(&self) -> Lane;
    /// Whether it has lanes of its own.
    fn is_split(&self) -> bool;
}

impl Routed for tonebench_engine::Block {
    fn id(&self) -> BlockId {
        self.id()
    }

    fn lane(&self) -> Lane {
        self.lane()
    }

    fn is_split(&self) -> bool {
        self.effect().id == SPLIT.id
    }
}

/// The other lane.
#[must_use]
pub fn other(side: Side) -> Side {
    match side {
        Side::A => Side::B,
        Side::B => Side::A,
    }
}

/// Position in the list.
#[must_use]
pub fn find(chain: &[impl Routed], id: BlockId) -> Option<usize> {
    chain.iter().position(|block| block.id() == id)
}

/// Positions of the blocks directly in a lane.
pub fn children<T: Routed>(chain: &[T], lane: Lane) -> impl DoubleEndedIterator<Item = usize> {
    (0..chain.len()).filter(move |index| chain[*index].lane() == lane)
}

/// The block at `index` and everything in its lanes.
#[must_use]
pub fn span(chain: &[impl Routed], index: usize) -> Range<usize> {
    let mut inside = vec![chain[index].id()];
    let mut end = index + 1;
    while let Some(block) = chain.get(end) {
        match block.lane() {
            Lane::Branch(split, _) if inside.contains(&split) => inside.push(block.id()),
            _ => break,
        }
        end += 1;
    }
    index..end
}

/// How many splits a lane is within.
#[must_use]
pub fn depth(chain: &[impl Routed], lane: Lane) -> usize {
    let outer = |lane: &Lane| match lane {
        Lane::Main => None,
        Lane::Branch(split, _) => find(chain, *split).map(|split| chain[split].lane()),
    };
    std::iter::successors(Some(lane), outer).count() - 1
}

/// How many splits are nested in the block at `index`, counting itself.
#[must_use]
pub fn height(chain: &[impl Routed], index: usize) -> usize {
    let outside = depth(chain, chain[index].lane());
    let splits = span(chain, index).filter(|inside| chain[*inside].is_split());
    let depths = splits.map(|split| depth(chain, chain[split].lane()) + 1 - outside);
    depths.max().unwrap_or(0)
}

/// Where a block is, seen from its lane.
#[must_use]
pub fn place(chain: &[impl Routed], id: BlockId) -> Option<Place> {
    let at = find(chain, id)?;
    let lane = chain[at].lane();
    let index = children(chain, lane).position(|child| child == at)?;
    Some(Place { lane, index })
}

/// Where in the list something has to go to end up at `place`. `None` if there
/// is no such lane.
#[must_use]
pub fn position(chain: &[impl Routed], place: Place) -> Option<usize> {
    if let Lane::Branch(split, _) = place.lane
        && !chain[find(chain, split)?].is_split()
    {
        return None;
    }
    if let Some(at) = children(chain, place.lane).nth(place.index) {
        return Some(at);
    }
    if let Some(last) = children(chain, place.lane).next_back() {
        return Some(span(chain, last).end);
    }
    match place.lane {
        Lane::Main => Some(0),
        Lane::Branch(split, Side::A) => Some(find(chain, split)? + 1),
        Lane::Branch(split, Side::B) => Some(span(chain, find(chain, split)?).end),
    }
}

/// The nearest block when stepping along the signal's path. Lanes are walked
/// through one at a time: past the end of either comes what follows the split.
#[must_use]
pub fn along(chain: &[impl Routed], id: BlockId, forward: bool) -> Option<BlockId> {
    let at = find(chain, id)?;
    let id_at = |index: usize| chain[index].id();
    let in_lane = |side| children(chain, Lane::Branch(id, side));
    if forward {
        let first = in_lane(Side::A).next().or(in_lane(Side::B).next());
        if let Some(first) = first {
            return Some(id_at(first));
        }
        let mut at = at;
        loop {
            let lane = chain[at].lane();
            if let Some(next) = children(chain, lane).find(|index| *index > at) {
                return Some(id_at(next));
            }
            let Lane::Branch(split, _) = lane else {
                return None;
            };
            at = find(chain, split)?;
        }
    }
    let lane = chain[at].lane();
    let Some(mut before) = children(chain, lane).rfind(|index| *index < at) else {
        return match lane {
            Lane::Main => None,
            Lane::Branch(split, _) => Some(split),
        };
    };
    loop {
        let last = |side| children(chain, Lane::Branch(id_at(before), side)).next_back();
        match last(Side::A).or(last(Side::B)) {
            Some(last) => before = last,
            None => return Some(id_at(before)),
        }
    }
}

/// The block to go to from `id` for the lane on this side: into a split, or
/// across from the other lane.
#[must_use]
pub fn across(chain: &[impl Routed], id: BlockId, side: Side) -> Option<BlockId> {
    let first = children(chain, Lane::Branch(id, side)).next();
    if let Some(first) = first {
        return Some(chain[first].id());
    }
    let mut from = place(chain, id)?;
    while let Lane::Branch(split, current) = from.lane {
        if current != side {
            let lane = Lane::Branch(split, side);
            let nearest = children(chain, lane).take(from.index + 1).last();
            if let Some(nearest) = nearest {
                return Some(chain[nearest].id());
            }
        }
        from = place(chain, split)?;
    }
    None
}

/// Where a block goes when moved one step along the signal's path. At the end
/// of a lane it leaves the split.
#[must_use]
pub fn step(chain: &[impl Routed], id: BlockId, forward: bool) -> Option<Place> {
    let from = place(chain, id)?;
    let count = children(chain, from.lane).count();
    let index = if forward {
        Some(from.index + 1).filter(|index| *index < count)
    } else {
        from.index.checked_sub(1)
    };
    if let Some(index) = index {
        return Some(Place { index, ..from });
    }
    let Lane::Branch(split, _) = from.lane else {
        return None;
    };
    let outside = place(chain, split)?;
    Some(Place {
        index: outside.index + usize::from(forward),
        ..outside
    })
}

/// Where a block goes when moved to the lane on this side: across from the
/// other lane, or into the split after or else before it.
#[must_use]
pub fn step_across(chain: &[impl Routed], id: BlockId, side: Side) -> Option<Place> {
    let mut from = place(chain, id)?;
    let split = |index: Option<usize>| {
        let neighbour = &chain[children(chain, from.lane).nth(index?)?];
        neighbour.is_split().then(|| neighbour.id())
    };
    let into = |split, index| Place {
        lane: Lane::Branch(split, side),
        index,
    };
    let beside = split(Some(from.index + 1))
        .map(|split| into(split, 0))
        .or_else(|| split(from.index.checked_sub(1)).map(|split| into(split, usize::MAX)));
    let mut own_lane = true;
    while let Lane::Branch(split, current) = from.lane {
        if current != side {
            return Some(into(split, from.index));
        }
        if own_lane && beside.is_some() {
            break;
        }
        own_lane = false;
        from = place(chain, split)?;
    }
    beside
}

/// A change that puts one block of the engine where it belongs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix {
    /// The block is missing here.
    Insert(Place),
    /// Move this engine block here.
    Move(BlockId, Place),
}

/// The next step to get the block at `index` in place in `engine`, if every
/// block before it is, or `None` if it is there. `link` translates our
/// identifiers. No step nests splits deeper than the engine allows, as long as
/// `chain` does not.
pub fn fix(
    chain: &[impl Routed],
    engine: &[impl Routed],
    index: usize,
    link: impl Fn(BlockId) -> Option<BlockId>,
) -> Option<Fix> {
    let translate = |place: Place| {
        let lane = match place.lane {
            Lane::Main => Lane::Main,
            Lane::Branch(split, side) => Lane::Branch(link(split)?, side),
        };
        Some(Place { lane, ..place })
    };
    let id = chain[index].id();
    let wanted = translate(place(chain, id)?)?;
    let Some(linked) = link(id) else {
        return Some(Fix::Insert(wanted));
    };
    if place(engine, linked) == Some(wanted) {
        return None;
    }
    // Moving the block that is in the way is a single change when one block was
    // dragged towards the end.
    let mut here = children(engine, wanted.lane).skip(wanted.index);
    if let (Some(first), Some(second)) = (here.next(), here.next())
        && engine[second].id() == linked
    {
        let in_the_way = engine[first].id();
        let target = (chain.iter())
            .find(|block| link(block.id()) == Some(in_the_way))
            .and_then(|block| translate(place(chain, block.id())?));
        let inside = |lane| {
            let split = match lane {
                Lane::Main => None,
                Lane::Branch(split, _) => find(engine, split),
            };
            split.is_some_and(|split| span(engine, first).contains(&split))
        };
        let fits = |lane| depth(engine, lane) + height(engine, first) <= MAX_DEPTH;
        let target = target.filter(|target| !inside(target.lane) && fits(target.lane));
        if let Some(target) = target {
            return Some(Fix::Move(in_the_way, target));
        }
    }
    let at = find(engine, linked)?;
    if depth(engine, wanted.lane) + height(engine, at) > MAX_DEPTH {
        // It still holds splits that belong elsewhere. They come later in the
        // chain, so they can wait at the end.
        let mut inside = span(engine, at).skip(1);
        let split = inside.find(|index| engine[*index].is_split())?;
        return Some(Fix::Move(engine[split].id(), Place::from(usize::MAX)));
    }
    Some(Fix::Move(linked, wanted))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A block of a chain without sound.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Dummy {
        pub id: BlockId,
        pub lane: Lane,
        pub split: bool,
    }

    impl Routed for Dummy {
        fn id(&self) -> BlockId {
            self.id
        }

        fn lane(&self) -> Lane {
            self.lane
        }

        fn is_split(&self) -> bool {
            self.split
        }
    }

    /// Checks everything the rest of the application relies on.
    pub fn assert_well_formed(chain: &[impl Routed]) {
        for (index, block) in chain.iter().enumerate() {
            assert_eq!(find(chain, block.id()), Some(index), "a duplicate");
            if let Lane::Branch(split, side) = block.lane() {
                let split = find(chain, split).expect("a lane without its split");
                assert!(chain[split].is_split() && split < index);
                let span = span(chain, split);
                assert!(span.contains(&index), "a lane in pieces");
                let is_b = |at: usize| chain[at].lane() == Lane::Branch(chain[split].id(), Side::B);
                let first_b = span.clone().find(|at| is_b(*at)).unwrap_or(span.end);
                assert!(side == Side::B || index < first_b, "lane A after lane B");
            }
            let place = place(chain, block.id()).unwrap();
            assert_eq!(position(chain, place), Some(index));
        }
    }

    fn id(number: u32) -> BlockId {
        BlockId::new(number)
    }

    /// `1 [2: 3 [4: 5 | 6] | 7 8] 9 [10: | ] 11`
    fn chain() -> Vec<Dummy> {
        let (a, b) = (Side::A, Side::B);
        let block = |number, lane, split| Dummy {
            id: id(number),
            lane,
            split,
        };
        let in_2 = |side| Lane::Branch(id(2), side);
        let in_4 = |side| Lane::Branch(id(4), side);
        vec![
            block(1, Lane::Main, false),
            block(2, Lane::Main, true),
            block(3, in_2(a), false),
            block(4, in_2(a), true),
            block(5, in_4(a), false),
            block(6, in_4(b), false),
            block(7, in_2(b), false),
            block(8, in_2(b), false),
            block(9, Lane::Main, false),
            block(10, Lane::Main, true),
            block(11, Lane::Main, false),
        ]
    }

    #[test]
    fn places_and_positions_agree() {
        let chain = chain();
        assert_well_formed(&chain);
        assert_eq!(span(&chain, 1), 1..8);
        assert_eq!(span(&chain, 3), 3..6);
        let end = |split, side| {
            let lane = Lane::Branch(id(split), side);
            position(&chain, Place { lane, index: 99 })
        };
        assert_eq!(end(2, Side::A), Some(6));
        assert_eq!(end(2, Side::B), Some(8));
        assert_eq!(end(10, Side::A), Some(10));
        assert_eq!(end(10, Side::B), Some(10));
        assert_eq!(end(99, Side::B), None);
        assert_eq!(position(&chain, Place::from(2)), Some(8));
    }

    #[test]
    fn walking_follows_the_signal() {
        let chain = chain();
        let walk = |start: u32, forward| {
            let next = |at: &BlockId| along(&chain, *at, forward);
            std::iter::successors(Some(id(start)), next).collect::<Vec<_>>()
        };
        assert_eq!(walk(1, true), [1, 2, 3, 4, 5, 9, 10, 11].map(id));
        assert_eq!(walk(7, true), [7, 8, 9, 10, 11].map(id));
        assert_eq!(walk(11, false), [11, 10, 9, 5, 4, 3, 2, 1].map(id));
        let over = |from, side| across(&chain, id(from), side);
        assert_eq!(over(2, Side::B), Some(id(7)));
        assert_eq!(over(3, Side::B), Some(id(7)));
        assert_eq!(over(5, Side::B), Some(id(6)));
        assert_eq!(over(6, Side::B), Some(id(8)));
        assert_eq!(over(8, Side::A), Some(id(4)));
        assert_eq!(over(8, Side::B), None);
        assert_eq!(over(1, Side::A), None);
    }

    #[test]
    fn stepping_leaves_and_enters_lanes() {
        let chain = chain();
        let place = |lane, index| Some(Place { lane, index });
        let branch = |split, side| Lane::Branch(id(split), side);
        assert_eq!(step(&chain, id(1), true), place(Lane::Main, 1));
        assert_eq!(step(&chain, id(1), false), None);
        assert_eq!(step(&chain, id(8), true), place(Lane::Main, 2));
        assert_eq!(step(&chain, id(7), false), place(Lane::Main, 1));
        assert_eq!(step(&chain, id(6), true), place(branch(2, Side::A), 2));
        let over = |from, side| step_across(&chain, id(from), side);
        assert_eq!(over(1, Side::B), place(branch(2, Side::B), 0));
        assert_eq!(over(11, Side::A), place(branch(10, Side::A), usize::MAX));
        assert_eq!(over(8, Side::A), place(branch(2, Side::A), 1));
        assert_eq!(over(3, Side::A), place(branch(4, Side::A), 0));
        assert_eq!(over(6, Side::B), place(branch(2, Side::B), 1));
        assert_eq!(over(8, Side::B), None);
    }
}
