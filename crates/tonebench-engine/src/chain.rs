//! The audio thread's blocks as a tree of lanes.
//!
//! The list is flat: a split is followed by the blocks of its lane A and then
//! those of its lane B.

use rtrb::Producer;

use crate::{
    Garbage, Lane, Side,
    meter::peak,
    slot::{Moment, Scratch, Slot, lane_latencies, multiply},
    split::{Split, Stereo},
    tree::{Entry, lane_len},
};

/// Processes the blocks of one lane in series.
///
/// `gate` fades the lane in or out. It acts just before the first block that
/// rings, so that tails go on, or on the output if there is none. Fading what
/// goes into a distortion instead would end in a click.
pub(crate) fn process_lane(
    mut slots: &mut [Slot],
    [left, right]: Stereo,
    mut gate: Option<&[f32]>,
    scratch: &mut [Scratch],
    moment: &mut Moment,
) {
    let mut level = peak(left).max(peak(right));
    while let Some((slot, rest)) = std::mem::take(&mut slots).split_first_mut() {
        let (held, rest) = rest.split_at_mut(slot.held());
        slots = rest;
        let ringing = slot.rings() || (slot.running && rings(held));
        let gate = if ringing { gate.take() } else { None };
        if let Some(dip) = moment.dip.filter(|_| slot.running && slot.remembers()) {
            multiply([&mut *left, &mut *right], dip);
        }
        slot.process(held, [&mut *left, &mut *right], gate, scratch, moment);
        if slot.running {
            level = peak(left).max(peak(right));
        }
        slot.raise_peak(level);
    }
    if let Some(gate) = gate {
        multiply([left, right], gate);
    }
}

/// Whether any of these blocks may have a tail.
pub(crate) fn rings(slots: &[Slot]) -> bool {
    slots.iter().any(Slot::rings)
}

/// Delay of blocks in series.
pub(crate) fn latency(mut slots: &[Slot]) -> usize {
    let mut total = 0;
    while let Some((slot, rest)) = slots.split_first() {
        let (held, rest) = rest.split_at(slot.held());
        total += slot.latency(held);
        slots = rest;
    }
    total
}

/// Recounts the blocks in every lane. Needed whenever the list has changed.
pub(crate) fn measure(slots: &mut [Slot]) {
    for index in 0..slots.len() {
        let (before, after) = slots.split_at_mut(index + 1);
        let slot = &mut before[index];
        let id = slot.id;
        if let Some(split) = slot.split_mut() {
            let a = lane_len(after, Lane::Branch(id, Side::A));
            let b = lane_len(&after[a..], Lane::Branch(id, Side::B));
            split.sizes = [a, b];
        }
    }
}

/// Visits every split, outermost first, with the blocks it holds.
fn each_split(slots: &mut [Slot], mut visit: impl FnMut(&mut Slot, &mut [Slot])) {
    for index in 0..slots.len() {
        let (before, after) = slots.split_at_mut(index + 1);
        let slot = &mut before[index];
        if slot.split().is_some() {
            let held = slot.held();
            visit(slot, &mut after[..held]);
        }
    }
}

fn lane<'a>(split: &Split, held: &'a mut [Slot], side: Side) -> &'a mut [Slot] {
    let (a, b) = held.split_at_mut(split.sizes[0]);
    match side {
        Side::A => a,
        Side::B => b,
    }
}

/// Stops the blocks in lanes that cannot be heard, and starts them again just
/// before they can.
pub(crate) fn tend(slots: &mut [Slot], garbage: &mut Producer<Garbage>) {
    each_split(slots, |slot, held| {
        let running = slot.running;
        let Some(split) = slot.split_mut() else {
            return;
        };
        if !running {
            held.iter_mut().for_each(|slot| slot.sleep(garbage));
            return;
        }
        let silenced = lane(split, held, split.side.other());
        if split.asleep && split.solo.target() == 0.0 {
            split.asleep = false;
            split.tail.restart();
            silenced
                .iter_mut()
                .for_each(|slot| slot.snap(false, garbage));
            split.warming = latency(silenced);
        } else if split.is_soloed() && !rings(silenced) {
            split.asleep = true;
        }
        if split.asleep {
            silenced.iter_mut().for_each(|slot| slot.sleep(garbage));
        }
    });
}

/// Aligns all lanes at once, without a fade.
pub(crate) fn align(slots: &mut [Slot]) {
    each_split(slots, |slot, held| {
        if let Some(split) = slot.split_mut() {
            let delays = split.alignment(lane_latencies(split, held));
            split.align.jump(delays);
        }
    });
}

/// Starts removing the split at `index` while its blocks stay. If only one lane
/// has something in it, fading to that lane makes the split superfluous.
pub(crate) fn dissolve(slots: &mut [Slot], index: usize) {
    let Some((slot, after)) = slots[index..].split_first_mut() else {
        return;
    };
    slot.leaving = true;
    let Some(split) = slot.split_mut() else {
        return;
    };
    split.dissolving = true;
    let busy = [Side::A, Side::B].map(|side| lane(split, after, side).iter().any(|s| s.running));
    if !busy[1] {
        split.solo.set(1.0);
    } else if !busy[0] && split.solo.is_settled() && split.solo.value() == 0.0 {
        split.side = Side::B;
        split.solo.set(1.0);
    }
}

/// What adopting a new order would do to the sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    /// Nothing.
    Inaudible,
    /// Nothing, once the splits being removed have faded to one lane.
    Soon,
    /// It rearranges blocks that can be heard.
    Audible,
}

/// Compares the present arrangement with a new one. Blocks that are not
/// running do not matter.
pub(crate) fn compare(slots: &[Slot], order: &[Entry]) -> Change {
    let melting = |index: usize| {
        slots[index].split().filter(|split| {
            let held = &slots[index + 1..][..slots[index].held()];
            let (a, b) = held.split_at(split.sizes[0]);
            let other = match split.side {
                Side::A => b,
                Side::B => a,
            };
            split.dissolving && split.solo.target() == 1.0 && !other.iter().any(|s| s.running)
        })
    };
    let find = |id| slots.iter().position(|slot| slot.id == id);
    // The lane a block is in once the melting splits around it are gone.
    let outer = |mut lane: Lane| {
        while let Lane::Branch(id, _) = lane
            && let Some(index) = find(id).filter(|index| melting(*index).is_some())
        {
            lane = slots[index].lane;
        }
        lane
    };
    let heard = |index: &usize| slots[*index].is_heard() && melting(*index).is_none();
    let now = (0..slots.len())
        .filter(heard)
        .map(|index| (slots[index].id, outer(slots[index].lane)));
    let then = (order.iter())
        .filter(|entry| find(entry.id).as_ref().is_some_and(heard))
        .map(|entry| (entry.id, entry.lane));
    if !now.eq(then) {
        return Change::Audible;
    }
    let ready = (0..slots.len())
        .filter(|index| slots[*index].running)
        .filter_map(melting)
        .all(Split::is_transparent);
    // A split that has only just been added must finish fading in.
    let ready = ready
        && (slots.iter())
            .filter(|slot| slot.running && slot.split().is_some_and(|split| split.dissolving))
            .all(|slot| slot.wet.is_settled());
    if ready {
        Change::Inaudible
    } else {
        Change::Soon
    }
}
