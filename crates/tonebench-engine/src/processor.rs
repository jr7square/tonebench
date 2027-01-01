//! The audio thread's half of the engine.
//!
//! It receives edits, crossfades them or hides them behind a short dip, and
//! runs the chain between the meters, the gains and the safety stage.

use std::sync::Arc;

use rtrb::{Consumer, Producer};
use tonebench_dsp::Ramp;

use crate::{
    BlockId, Command, Entry, Garbage, Lane, MAX_DEPTH, MAX_SLOTS,
    chain::{self, Change},
    meter::{Follower, Meters},
    slot::{Moment, Scratch, Slot, Times, multiply, retire},
    tap::TapWriter,
};

const GAIN_SECONDS: f32 = 0.02;
/// Removed blocks that may ring out at once; the oldest is cut off beyond it.
const MAX_TAILS: usize = 4;
/// Nested paths there can be. Moving a split deeper takes along removed splits
/// that are still ringing out in it, which the controller no longer counts.
const PATHS: usize = 2 * MAX_DEPTH;
/// Where the safety stage starts working: -1 dBFS.
const KNEE: f32 = 0.891_250_9;
/// Input beyond this, 60 dB over full scale, is not sound. Left in, it would
/// ring for long and overflow once squared.
const ABSURD: f32 = 1000.0;

/// Audio-thread half of the engine. Never allocates, locks or frees.
pub struct Processor {
    pub(crate) commands: Consumer<Command>,
    garbage: Producer<Garbage>,
    pub(crate) slots: Vec<Slot>,
    order: Vec<Entry>,
    /// Level around the chain, dipped to hide changes that cannot be
    /// crossfaded. Dipping the input too, and that of every block that stores
    /// sound, keeps clicks out of delay lines.
    duck: Ramp,
    /// Values of `duck` for the present buffer.
    dip: Vec<f32>,
    ducking: bool,
    /// Samples for which nothing has entered the chain. A change waits until
    /// the silence has passed every delay on the way through.
    silent: usize,
    order_pending: bool,
    /// Whether the change being ducked replaces the whole chain.
    cut_tails: bool,
    input_gain: Ramp,
    output_gain: Ramp,
    mute: Ramp,
    safety: bool,
    meters: Arc<Meters>,
    input_level: Follower,
    output_level: Follower,
    scratch: [Scratch; PATHS],
    tap: TapWriter,
    max_block: usize,
    times: Times,
}

impl Processor {
    pub(crate) fn new(
        sample_rate: f32,
        max_block: usize,
        commands: Consumer<Command>,
        garbage: Producer<Garbage>,
        meters: Arc<Meters>,
        tap: TapWriter,
    ) -> Self {
        let max_block = max_block.max(1);
        let times = Times::new(sample_rate);
        let gain = Ramp::new(1.0, (sample_rate * GAIN_SECONDS) as u32);
        Self {
            commands,
            garbage,
            slots: Vec::with_capacity(MAX_SLOTS),
            order: Vec::new(),
            duck: Ramp::new(1.0, times.fade),
            dip: vec![0.0; max_block],
            ducking: false,
            silent: 0,
            order_pending: false,
            cut_tails: false,
            input_gain: gain,
            output_gain: gain,
            mute: gain,
            safety: true,
            meters,
            input_level: Follower::new(sample_rate),
            output_level: Follower::new(sample_rate),
            scratch: std::array::from_fn(|_| Scratch::new(max_block)),
            tap,
            max_block,
            times,
        }
    }

    /// Switches the safety stage, which is on by default. It rounds off
    /// anything above -1 dBFS so that the output never exceeds full scale, and
    /// leaves quieter samples untouched. Turn it off to render without it.
    pub fn set_safety(&mut self, on: bool) {
        self.safety = on;
    }

    /// Samples by which the chain delays what goes through it.
    #[must_use]
    pub fn latency(&self) -> usize {
        chain::latency(&self.slots)
    }

    /// Processes two channels in place. Extra samples in the longer channel
    /// are left untouched.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.receive();
        for (l, r) in left
            .chunks_mut(self.max_block)
            .zip(right.chunks_mut(self.max_block))
        {
            let len = l.len().min(r.len());
            self.process_chunk(&mut l[..len], &mut r[..len]);
        }
    }

    /// Applies all pending changes at once, without fades or tails of removed
    /// blocks. For offline use.
    pub fn settle(&mut self) {
        self.receive();
        self.cut_tails = true;
        self.apply_structure();
        self.duck.set(1.0);
        for ramp in [
            &mut self.duck,
            &mut self.input_gain,
            &mut self.output_gain,
            &mut self.mute,
        ] {
            ramp.snap();
        }
    }

    fn receive(&mut self) {
        while let Ok(command) = self.commands.pop() {
            match command {
                Command::Insert {
                    id,
                    body,
                    bypassed,
                    stereo,
                } => {
                    let slot = Slot::new(id, body, [bypassed, stereo], self.times);
                    if self.slots.len() == self.slots.capacity() {
                        slot.retire(&mut self.garbage);
                    } else {
                        self.slots.push(slot);
                    }
                }
                Command::Remove(id) => {
                    if let Some(slot) = self.slot(id) {
                        slot.leave();
                        self.limit_tails();
                    }
                }
                Command::Dissolve(id) => {
                    if let Some(index) = self.slots.iter().position(|slot| slot.id == id) {
                        chain::dissolve(&mut self.slots, index);
                    }
                }
                Command::Replace(id, unit) => {
                    let unused = match self.slot(id) {
                        Some(slot) => slot.replace(unit),
                        None => Some(unit),
                    };
                    if let Some(unit) = unused {
                        retire(&mut self.garbage, Garbage::Unit(unit));
                    }
                }
                Command::Order(order) => {
                    let old = std::mem::replace(&mut self.order, order);
                    retire(&mut self.garbage, Garbage::Order(old));
                    self.order_pending = true;
                }
                Command::Param(id, index, value) => {
                    if let Some(slot) = self.slot(id) {
                        slot.set_param(index, value);
                    }
                }
                Command::Bypass(id, bypassed) => {
                    if let Some(slot) = self.slot(id).filter(|slot| !slot.leaving) {
                        slot.set_bypassed(bypassed);
                    }
                }
                Command::Stereo(id, stereo) => {
                    if let Some(slot) = self.slot(id).filter(|slot| !slot.leaving) {
                        slot.set_stereo(stereo);
                    }
                }
                Command::Duck => {
                    self.ducking = true;
                    self.cut_tails = true;
                }
                Command::InputGain(gain) => self.input_gain.set(gain),
                Command::OutputGain(gain) => self.output_gain.set(gain),
                Command::Mute(muted) => self.mute.set(if muted { 0.0 } else { 1.0 }),
            }
        }
    }

    fn slot(&mut self, id: BlockId) -> Option<&mut Slot> {
        self.slots.iter_mut().find(|slot| slot.id == id)
    }

    fn limit_tails(&mut self) {
        let tails = self.slots.iter().filter_map(Slot::leftover_tail);
        if tails.count() > MAX_TAILS
            && let Some(oldest) = self
                .slots
                .iter_mut()
                .filter(|slot| slot.leftover_tail().is_some())
                .max_by_key(|slot| slot.leftover_tail())
        {
            oldest.cut_tail();
        }
    }

    /// Brings blocks into the latest order. Splits being dissolved are empty
    /// then, and go.
    fn adopt_order(&mut self) {
        for slot in &mut self.slots {
            let place = self.order.iter().position(|entry| entry.id == slot.id);
            slot.rank = place.unwrap_or(usize::MAX);
            if let Some(entry) = place.and_then(|place| self.order.get(place)) {
                slot.lane = entry.lane;
            }
            if slot.split().is_some_and(|split| split.dissolving) {
                slot.running = false;
            }
        }
        self.slots.sort_unstable_by_key(|slot| slot.rank);
        self.order_pending = false;
        chain::measure(&mut self.slots);
    }

    /// Finishes every change instantly. Only inaudible while ducked.
    fn apply_structure(&mut self) {
        self.adopt_order();
        for slot in &mut self.slots {
            let gone = slot.split().is_some_and(|split| split.dissolving);
            if !gone {
                slot.snap(self.cut_tails && slot.leaving, &mut self.garbage);
            }
        }
        chain::tend(&mut self.slots, &mut self.garbage);
        self.remove_departed();
        chain::align(&mut self.slots);
        self.ducking = false;
        self.cut_tails = false;
    }

    fn remove_departed(&mut self) {
        let before = self.slots.len();
        // Backwards, so that a split goes after the blocks in its lanes.
        for index in (0..before).rev() {
            let slot = &self.slots[index];
            let holds = |next: &Slot| matches!(next.lane, Lane::Branch(id, _) if id == slot.id);
            let empty = slot.is_placed() && !self.slots.get(index + 1).is_some_and(holds);
            if slot.leaving && !slot.is_heard() && empty {
                self.slots.remove(index).retire(&mut self.garbage);
            }
        }
        if self.slots.len() != before {
            chain::measure(&mut self.slots);
        }
    }

    /// Adopts a new order as soon as that cannot be heard, behind a dip if
    /// there is no other way.
    fn update_structure(&mut self) {
        chain::tend(&mut self.slots, &mut self.garbage);
        if self.order_pending && !self.ducking {
            match chain::compare(&self.slots, &self.order) {
                Change::Inaudible => {
                    self.adopt_order();
                    self.remove_departed();
                    chain::tend(&mut self.slots, &mut self.garbage);
                }
                Change::Soon => {}
                Change::Audible => self.ducking = true,
            }
        }
        let silenced = self.ducking && self.duck.value() == 0.0;
        if silenced && self.silent >= chain::latency(&self.slots) {
            self.apply_structure();
        }
        self.duck.set(if self.ducking { 0.0 } else { 1.0 });
    }

    fn process_chunk(&mut self, left: &mut [f32], right: &mut [f32]) {
        for x in left.iter_mut().chain(right.iter_mut()) {
            if !x.is_finite() || x.abs() > ABSURD {
                *x = 0.0;
            }
        }
        self.tap.write(left, right);
        self.update_structure();

        self.meters.input.note_clipping(left, right);
        amplify(left, right, &mut self.input_gain);
        self.input_level.measure(&self.meters.input, left, right);

        let ducked = !self.duck.is_settled() || self.duck.value() != 1.0;
        let dip = ducked.then(|| {
            let dip = &mut self.dip[..left.len()];
            dip.fill_with(|| self.duck.tick());
            &*dip
        });
        if let Some(dip) = dip {
            multiply([&mut *left, &mut *right], dip);
        }
        let running = self.slots.iter().filter(|slot| slot.running);
        let mut splits = running.filter_map(Slot::split);
        let mut moment = Moment {
            hold: self.ducking,
            still: ducked
                || self.ducking
                || self.order_pending
                || splits.any(|split| !split.solo.is_settled()),
            dip,
            garbage: &mut self.garbage,
        };
        let path = [&mut *left, &mut *right];
        chain::process_lane(&mut self.slots, path, None, &mut self.scratch, &mut moment);
        self.silent = if self.duck.value() == 0.0 && self.duck.is_settled() {
            self.silent + left.len()
        } else {
            0
        };
        if let Some(dip) = dip {
            multiply([&mut *left, &mut *right], dip);
        }
        amplify(left, right, &mut self.output_gain);
        amplify(left, right, &mut self.mute);

        // A blown-up effect must not reach the speakers or stay broken.
        if left.iter().chain(right.iter()).any(|x| !x.is_finite()) {
            left.fill(0.0);
            right.fill(0.0);
            self.slots.iter_mut().for_each(Slot::recover);
        }
        self.meters.output.note_clipping(left, right);
        if self.safety {
            for x in left.iter_mut().chain(right.iter_mut()) {
                *x = limit(*x);
            }
        }
        self.output_level.measure(&self.meters.output, left, right);
        self.remove_departed();
    }
}

fn amplify(left: &mut [f32], right: &mut [f32], gain: &mut Ramp) {
    if gain.is_settled() && gain.value() == 1.0 {
        return;
    }
    for (l, r) in left.iter_mut().zip(right) {
        let gain = gain.tick();
        *l *= gain;
        *r *= gain;
    }
}

/// Follows the input up to the knee, then bends smoothly towards full scale.
/// It has no memory, so a peak never turns down the sound around it.
fn limit(x: f32) -> f32 {
    let over = x.abs() - KNEE;
    if over <= 0.0 {
        return x;
    }
    let room = 1.0 - KNEE;
    (KNEE + room * (over / room).tanh()).min(1.0).copysign(x)
}
