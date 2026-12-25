use std::sync::Arc;

use rtrb::{Consumer, Producer};
use tonebench_dsp::Ramp;

use crate::{
    BlockId, Command, Garbage, MAX_SLOTS, Order,
    meter::{Follower, Meters, peak},
    slot::{Scratch, Slot, Times, retire},
};

const GAIN_SECONDS: f32 = 0.02;
/// Removed blocks that may ring out at once; the oldest is cut off beyond it.
const MAX_TAILS: usize = 4;
/// Where the safety stage starts working: -1 dBFS.
const KNEE: f32 = 0.891_250_9;

/// Audio-thread half of the engine. Never allocates, locks or frees.
pub struct Processor {
    pub(crate) commands: Consumer<Command>,
    garbage: Producer<Garbage>,
    pub(crate) slots: Vec<Slot>,
    order: Order,
    /// Level around the chain, dipped to hide changes that cannot be
    /// crossfaded. Dipping the input too keeps clicks out of delay lines.
    duck: Ramp,
    ducking: bool,
    order_pending: bool,
    /// Whether the change being ducked replaces the whole chain.
    cut_tails: bool,
    input_gain: Ramp,
    output_gain: Ramp,
    safety: bool,
    meters: Arc<Meters>,
    input_level: Follower,
    output_level: Follower,
    scratch: Scratch,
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
    ) -> Self {
        let max_block = max_block.max(1);
        let times = Times::new(sample_rate);
        let gain = Ramp::new(1.0, (sample_rate * GAIN_SECONDS) as u32);
        Self {
            commands,
            garbage,
            slots: Vec::with_capacity(MAX_SLOTS),
            order: Order {
                ids: [BlockId::default(); MAX_SLOTS],
                len: 0,
            },
            duck: Ramp::new(1.0, times.fade),
            ducking: false,
            order_pending: false,
            cut_tails: false,
            input_gain: gain,
            output_gain: gain,
            safety: true,
            meters,
            input_level: Follower::new(sample_rate),
            output_level: Follower::new(sample_rate),
            scratch: Scratch::new(max_block),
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
        for ramp in [&mut self.duck, &mut self.input_gain, &mut self.output_gain] {
            ramp.snap();
        }
    }

    fn receive(&mut self) {
        while let Ok(command) = self.commands.pop() {
            match command {
                Command::Insert {
                    id,
                    unit,
                    bypassed,
                    peak,
                } => {
                    let slot = Slot::new(id, unit, bypassed, peak, self.times);
                    if self.slots.len() == self.slots.capacity() {
                        slot.retire(&mut self.garbage);
                    } else {
                        self.slots.push(slot);
                    }
                }
                Command::Remove(id) => {
                    if let Some(slot) = self.slot(id) {
                        slot.leaving = true;
                        slot.set_bypassed(true);
                        self.limit_tails();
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
                    self.order = order;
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
                Command::Duck => {
                    self.ducking = true;
                    self.cut_tails = true;
                }
                Command::InputGain(gain) => self.input_gain.set(gain),
                Command::OutputGain(gain) => self.output_gain.set(gain),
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

    /// Whether applying the new order would audibly rearrange blocks.
    fn order_is_audible(&self) -> bool {
        !self
            .slots
            .iter()
            .filter(|slot| slot.running)
            .map(|slot| self.order.rank(slot.id))
            .is_sorted()
    }

    fn sort(&mut self) {
        let order = &self.order;
        self.slots.sort_unstable_by_key(|slot| order.rank(slot.id));
        self.order_pending = false;
    }

    /// Finishes every change instantly. Only inaudible while ducked.
    fn apply_structure(&mut self) {
        self.sort();
        for slot in &mut self.slots {
            slot.snap(self.cut_tails && slot.leaving, &mut self.garbage);
        }
        self.remove_departed();
        self.ducking = false;
        self.cut_tails = false;
    }

    fn remove_departed(&mut self) {
        let mut index = 0;
        while index < self.slots.len() {
            let slot = &self.slots[index];
            if slot.leaving && !slot.running {
                self.slots.remove(index).retire(&mut self.garbage);
            } else {
                index += 1;
            }
        }
    }

    fn process_chunk(&mut self, left: &mut [f32], right: &mut [f32]) {
        for x in left.iter_mut().chain(right.iter_mut()) {
            if !x.is_finite() {
                *x = 0.0;
            }
        }
        if self.order_pending && !self.ducking {
            if self.order_is_audible() {
                self.ducking = true;
            } else {
                self.sort();
            }
        }
        if self.ducking && self.duck.value() == 0.0 {
            self.apply_structure();
        }
        self.duck.set(if self.ducking { 0.0 } else { 1.0 });

        self.meters.input.note_clipping(left, right);
        amplify(left, right, &mut self.input_gain);
        let mut level = self.input_level.measure(&self.meters.input, left, right);

        // The same dip is applied again after the chain.
        amplify(left, right, &mut self.duck.clone());
        for slot in &mut self.slots {
            slot.process(
                left,
                right,
                self.ducking,
                &mut self.scratch,
                &mut self.garbage,
            );
            if slot.running {
                level = peak(left).max(peak(right));
            }
            slot.raise_peak(level);
        }
        self.remove_departed();
        amplify(left, right, &mut self.duck);
        amplify(left, right, &mut self.output_gain);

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
