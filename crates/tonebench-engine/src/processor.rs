use rtrb::{Consumer, Producer};
use tonebench_dsp::{Effect, Ramp};

use crate::{BlockId, Command, Garbage, MAX_SLOTS, Order};

const FADE_SECONDS: f32 = 0.008;

struct Slot {
    id: BlockId,
    effect: Box<dyn Effect>,
    /// Effect being replaced, audible until `swap` reaches one.
    outgoing: Option<Box<dyn Effect>>,
    /// Replacement that arrived during a swap.
    queued: Option<Box<dyn Effect>>,
    swap: Ramp,
    /// Zero passes the input through, one is fully processed.
    wet: Ramp,
    leaving: bool,
}

/// Work buffers for crossfades.
struct Scratch {
    dry: [Vec<f32>; 2],
    old: [Vec<f32>; 2],
}

/// Audio-thread half of the engine. Never allocates, locks or frees.
pub struct Processor {
    commands: Consumer<Command>,
    garbage: Producer<Garbage>,
    slots: Vec<Slot>,
    order: Order,
    /// Output level, dipped to hide changes that cannot be crossfaded.
    duck: Ramp,
    ducking: bool,
    order_pending: bool,
    scratch: Scratch,
    max_block: usize,
    fade: u32,
}

impl Processor {
    pub(crate) fn new(
        sample_rate: f32,
        max_block: usize,
        commands: Consumer<Command>,
        garbage: Producer<Garbage>,
    ) -> Self {
        let max_block = max_block.max(1);
        let buffers = || [vec![0.0; max_block], vec![0.0; max_block]];
        let fade = (sample_rate * FADE_SECONDS) as u32;
        Self {
            commands,
            garbage,
            slots: Vec::with_capacity(MAX_SLOTS),
            order: Order {
                ids: [BlockId::default(); MAX_SLOTS],
                len: 0,
            },
            duck: Ramp::new(1.0, fade),
            ducking: false,
            order_pending: false,
            scratch: Scratch {
                dry: buffers(),
                old: buffers(),
            },
            max_block,
            fade,
        }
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

    /// Applies all pending changes at once, without fades. For offline use.
    pub fn settle(&mut self) {
        self.receive();
        self.apply_structure();
        self.duck.set(1.0);
        self.duck.snap();
    }

    fn receive(&mut self) {
        while let Ok(command) = self.commands.pop() {
            match command {
                Command::Insert(id, effect) => {
                    if self.slots.len() == self.slots.capacity() {
                        retire(&mut self.garbage, Garbage::Effect(effect));
                        retire(&mut self.garbage, Garbage::Block(id));
                        continue;
                    }
                    let mut wet = Ramp::new(0.0, self.fade);
                    wet.set(1.0);
                    self.slots.push(Slot {
                        id,
                        effect,
                        outgoing: None,
                        queued: None,
                        swap: Ramp::new(1.0, self.fade),
                        wet,
                        leaving: false,
                    });
                }
                Command::Remove(id) => {
                    if let Some(slot) = self.slot(id) {
                        slot.leaving = true;
                        slot.wet.set(0.0);
                    }
                }
                Command::Replace(id, effect) => {
                    let unused = match self.slots.iter_mut().find(|slot| slot.id == id) {
                        Some(slot) => slot.queued.replace(effect),
                        None => Some(effect),
                    };
                    if let Some(effect) = unused {
                        retire(&mut self.garbage, Garbage::Effect(effect));
                    }
                }
                Command::Order(order) => {
                    self.order = order;
                    self.order_pending = true;
                }
                Command::Param(id, index, value) => {
                    if let Some(slot) = self.slot(id) {
                        slot.queued
                            .as_mut()
                            .unwrap_or(&mut slot.effect)
                            .set_param(index, value);
                    }
                }
                Command::Bypass(id, bypassed) => {
                    if let Some(slot) = self.slot(id).filter(|slot| !slot.leaving) {
                        slot.wet.set(if bypassed { 0.0 } else { 1.0 });
                    }
                }
                Command::Duck => self.ducking = true,
            }
        }
    }

    fn slot(&mut self, id: BlockId) -> Option<&mut Slot> {
        self.slots.iter_mut().find(|slot| slot.id == id)
    }

    /// Whether applying the new order would audibly rearrange blocks.
    fn order_is_audible(&self) -> bool {
        !self
            .slots
            .iter()
            .filter(|slot| slot.wet.value() > 0.0)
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
            if slot.wet.value() == 0.0 && slot.wet.target() > 0.0 {
                slot.effect.reset();
            }
            slot.wet.snap();
            slot.swap.snap();
            if let Some(old) = slot.outgoing.take() {
                retire(&mut self.garbage, Garbage::Effect(old));
            }
            if let Some(new) = slot.queued.take() {
                let old = std::mem::replace(&mut slot.effect, new);
                retire(&mut self.garbage, Garbage::Effect(old));
            }
        }
        self.remove_departed();
        self.ducking = false;
    }

    fn remove_departed(&mut self) {
        let mut index = 0;
        while index < self.slots.len() {
            let slot = &self.slots[index];
            if slot.leaving && slot.wet.value() == 0.0 {
                let slot = self.slots.remove(index);
                let effects = [Some(slot.effect), slot.outgoing, slot.queued];
                for effect in effects.into_iter().flatten() {
                    retire(&mut self.garbage, Garbage::Effect(effect));
                }
                retire(&mut self.garbage, Garbage::Block(slot.id));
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

        for slot in &mut self.slots {
            slot.process(
                left,
                right,
                self.ducking,
                &mut self.scratch,
                &mut self.garbage,
            );
        }
        self.remove_departed();

        if !self.duck.is_settled() || self.duck.value() != 1.0 {
            for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                let gain = self.duck.tick();
                *l *= gain;
                *r *= gain;
            }
        }
        // A blown-up effect must not reach the speakers or stay broken.
        if left.iter().chain(right.iter()).any(|x| !x.is_finite()) {
            left.fill(0.0);
            right.fill(0.0);
            self.slots.iter_mut().for_each(|slot| slot.effect.reset());
        }
    }
}

impl Slot {
    /// `hold` freezes fades so that the old sound continues under a duck.
    fn process(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        hold: bool,
        scratch: &mut Scratch,
        garbage: &mut Producer<Garbage>,
    ) {
        if self.wet.value() == 0.0 {
            // Inaudible, so a replacement needs no crossfade.
            if let Some(new) = self.queued.take() {
                let old = std::mem::replace(&mut self.effect, new);
                retire(garbage, Garbage::Effect(old));
            }
            if hold || self.wet.target() == 0.0 {
                return;
            }
            self.effect.reset();
        }
        if !hold
            && self.outgoing.is_none()
            && let Some(new) = self.queued.take()
        {
            self.outgoing = Some(std::mem::replace(&mut self.effect, new));
            self.swap = Ramp::new(0.0, self.swap.length());
            self.swap.set(1.0);
        }

        let len = left.len();
        let [dry_l, dry_r] = &mut scratch.dry;
        let (dry_l, dry_r) = (&mut dry_l[..len], &mut dry_r[..len]);
        let fading = !self.wet.is_settled() || self.wet.value() != 1.0;
        if fading {
            dry_l.copy_from_slice(left);
            dry_r.copy_from_slice(right);
        }
        if let Some(outgoing) = &mut self.outgoing {
            let [old_l, old_r] = &mut scratch.old;
            let (old_l, old_r) = (&mut old_l[..len], &mut old_r[..len]);
            old_l.copy_from_slice(left);
            old_r.copy_from_slice(right);
            outgoing.process(old_l, old_r);
            self.effect.process(left, right);
            mix(left, right, old_l, old_r, &mut self.swap, hold);
        } else {
            self.effect.process(left, right);
        }
        if fading {
            mix(left, right, dry_l, dry_r, &mut self.wet, hold);
        }
        if self.swap.value() == 1.0
            && let Some(old) = self.outgoing.take()
        {
            retire(garbage, Garbage::Effect(old));
        }
    }
}

/// Crossfades from `from` (zero) to the signal already in place (one).
fn mix(
    left: &mut [f32],
    right: &mut [f32],
    from_l: &[f32],
    from_r: &[f32],
    fade: &mut Ramp,
    hold: bool,
) {
    let from = from_l.iter().zip(from_r);
    for ((l, r), (fl, fr)) in left.iter_mut().zip(right).zip(from) {
        let amount = if hold { fade.value() } else { fade.tick() };
        *l = fl + (*l - fl) * amount;
        *r = fr + (*r - fr) * amount;
    }
}

/// Sends something back to be freed. The queue is sized never to fill, but if
/// it did, leaking is safer than freeing on the audio thread.
fn retire(queue: &mut Producer<Garbage>, garbage: Garbage) {
    if let Err(rtrb::PushError::Full(garbage)) = queue.push(garbage) {
        std::mem::forget(garbage);
    }
}
