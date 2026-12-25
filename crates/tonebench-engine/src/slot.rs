//! One block on the audio thread, with its crossfades and tail.

use std::sync::{Arc, atomic::AtomicU32};

use rtrb::Producer;
use tonebench_dsp::Ramp;

use crate::{
    BlockId, Garbage, Lane, Side, Unit,
    chain::{latency, process_lane, rings},
    meter::{peak, raise_peak},
    split::{Split, Stereo},
    tree::Node,
};

const FADE_SECONDS: f32 = 0.008;
/// Fade for a tail that is not allowed to finish.
const CUT_SECONDS: f32 = 0.5;
/// A tail has ended after this long below `SILENCE`. Must be longer than the
/// longest gap between two echoes.
const QUIET_SECONDS: f32 = 3.0;
const SILENCE: f32 = 1e-5;
/// Limit for tails that would never end, such as a self-oscillating delay.
const TAIL_SECONDS: f32 = 20.0;

/// Durations in samples.
#[derive(Clone, Copy)]
pub(crate) struct Times {
    pub fade: u32,
    cut: u32,
    quiet: usize,
    tail: usize,
}

impl Times {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            fade: (sample_rate * FADE_SECONDS) as u32,
            cut: (sample_rate * CUT_SECONDS) as u32,
            quiet: (sample_rate * QUIET_SECONDS) as usize,
            tail: (sample_rate * TAIL_SECONDS) as usize,
        }
    }
}

/// Work buffers for the blocks directly in one path. Lanes use another set.
pub(crate) struct Scratch {
    dry: [Vec<f32>; 2],
    /// The outgoing effect of a swap, or lane B of a split.
    other: [Vec<f32>; 2],
    gate: Vec<f32>,
}

impl Scratch {
    pub fn new(max_block: usize) -> Self {
        let buffer = || vec![0.0; max_block];
        Self {
            dry: [buffer(), buffer()],
            other: [buffer(), buffer()],
            gate: buffer(),
        }
    }
}

/// What every block needs to know about the moment.
pub(crate) struct Moment<'a> {
    /// Freezes fades so that the old sound continues under a duck.
    pub hold: bool,
    /// Keeps blocks from starting, stopping or taking a replacement: their
    /// place is not final, or a lane is fading around them.
    pub still: bool,
    /// Gain of the duck, if there is one.
    pub dip: Option<&'a [f32]>,
    pub garbage: &'a mut Producer<Garbage>,
}

/// Sound that carries on after its input has stopped.
pub(crate) struct Tail {
    /// Volume, lowered to cut the tail off.
    pub level: Ramp,
    /// Samples since the input stopped.
    ringing: usize,
    /// Samples since the tail was last audible.
    quiet: usize,
    times: Times,
}

impl Tail {
    pub fn new(times: Times) -> Self {
        Self {
            level: Ramp::new(1.0, times.fade),
            ringing: 0,
            quiet: 0,
            times,
        }
    }

    pub fn restart(&mut self) {
        *self = Self::new(self.times);
    }

    /// Notes that there is input.
    fn feed(&mut self) {
        self.ringing = 0;
        self.quiet = 0;
    }

    /// Returns to full volume after a cut.
    pub fn revive(&mut self) {
        if self.level.target() != 1.0 {
            self.level = Ramp::new(self.level.value(), self.times.fade);
            self.level.set(1.0);
        }
    }

    pub fn cut(&mut self) {
        if self.level.target() != 0.0 {
            self.level = Ramp::new(self.level.value(), self.times.cut);
            self.level.set(0.0);
        }
    }

    /// Counts time without input and returns whether the tail has ended.
    fn ring(&mut self, samples: usize, audible: bool) -> bool {
        self.ringing = self.ringing.saturating_add(samples);
        self.quiet = if audible { 0 } else { self.quiet + samples };
        if self.ringing >= self.times.tail {
            self.cut();
        }
        self.quiet >= self.times.quiet || self.level.value() == 0.0
    }
}

/// An effect and the ones it replaces or is replaced by.
pub(crate) struct Voice {
    unit: Unit,
    /// Unit being replaced, audible until `swap` reaches one.
    outgoing: Option<Unit>,
    /// Replacement that arrived while another fade was running.
    queued: Option<Unit>,
    swap: Ramp,
    /// Samples until the effect's latency has passed since it started. Fading
    /// to it earlier would let the late onset of its output be heard.
    warming: usize,
    tail: Tail,
}

impl Voice {
    fn finish_swap(&mut self, garbage: &mut Producer<Garbage>) {
        self.swap.snap();
        if let Some(old) = self.outgoing.take() {
            retire(garbage, Garbage::Unit(old));
        }
        if let Some(new) = self.queued.take() {
            let old = std::mem::replace(&mut self.unit, new);
            retire(garbage, Garbage::Unit(old));
        }
    }

    /// Runs the effect, crossfading from the one it replaces.
    fn run(&mut self, [left, right]: Stereo, old: &mut [Vec<f32>; 2], moment: &mut Moment) {
        if let Some(outgoing) = &mut self.outgoing {
            let [old_l, old_r] = old;
            let (old_l, old_r) = (&mut old_l[..left.len()], &mut old_r[..left.len()]);
            old_l.copy_from_slice(left);
            old_r.copy_from_slice(right);
            outgoing.effect.process(old_l, old_r);
            if self.unit.rings {
                // Faded at its input, or its echoes would repeat the abrupt start.
                let old = old_l.iter_mut().zip(old_r.iter_mut());
                for ((l, r), (ol, or)) in left.iter_mut().zip(right.iter_mut()).zip(old) {
                    let new = advance(&mut self.swap, moment.hold);
                    (*l, *r) = (*l * new, *r * new);
                    (*ol, *or) = (*ol * (1.0 - new), *or * (1.0 - new));
                }
                self.unit.effect.process(left, right);
                add(left, old_l);
                add(right, old_r);
            } else {
                self.unit.effect.process(left, right);
                let hold = moment.hold || self.warming > 0;
                mix(left, right, old_l, old_r, &mut self.swap, hold);
            }
        } else {
            self.unit.effect.process(left, right);
        }
        if self.swap.value() == 1.0
            && let Some(old) = self.outgoing.take()
        {
            retire(moment.garbage, Garbage::Unit(old));
        }
    }
}

pub(crate) enum Body {
    Effect(Voice),
    Split(Box<Split>),
}

impl Body {
    pub fn effect(unit: Unit, sample_rate: f32) -> Self {
        let times = Times::new(sample_rate);
        Self::Effect(Voice {
            unit,
            outgoing: None,
            queued: None,
            swap: Ramp::new(1.0, times.fade),
            warming: 0,
            tail: Tail::new(times),
        })
    }
}

pub(crate) struct Slot {
    pub id: BlockId,
    /// Present path; a new order is adopted only when that is inaudible.
    pub lane: Lane,
    /// Position in the present order, `usize::MAX` before the first one.
    pub rank: usize,
    pub body: Body,
    /// Zero passes the input through, one is fully processed. A bypassed split
    /// is still fully processed.
    pub wet: Ramp,
    /// One keeps left and right apart, zero joins them where the signal enters
    /// and leaves an effect, also while it is bypassed.
    width: Ramp,
    /// Whether going away fades the block's input, so that its tail stays, or
    /// its output. Changes only while the two are equivalent.
    trails: bool,
    /// Whether the block can be heard.
    pub running: bool,
    pub leaving: bool,
    peak: Arc<AtomicU32>,
}

impl Node for Slot {
    fn id(&self) -> BlockId {
        self.id
    }
    fn lane(&self) -> Lane {
        self.lane
    }
}

impl Slot {
    pub fn new(
        id: BlockId,
        body: Body,
        [bypassed, stereo]: [bool; 2],
        peak: Arc<AtomicU32>,
        times: Times,
    ) -> Self {
        let mut slot = Self {
            id,
            lane: Lane::Main,
            rank: usize::MAX,
            body,
            wet: Ramp::new(0.0, times.fade),
            width: Ramp::new(1.0, times.fade),
            trails: false,
            running: false,
            leaving: false,
            peak,
        };
        slot.wet.set(1.0);
        slot.set_bypassed(bypassed);
        slot.set_stereo(stereo);
        slot
    }

    pub fn set_bypassed(&mut self, bypassed: bool) {
        match &mut self.body {
            Body::Effect(voice) => {
                self.wet.set(if bypassed { 0.0 } else { 1.0 });
                if !bypassed {
                    voice.tail.revive();
                }
            }
            Body::Split(split) => split.set_bypassed(bypassed),
        }
    }

    /// Keeps left and right apart, or joins them. A split always keeps them.
    pub fn set_stereo(&mut self, stereo: bool) {
        let stereo = stereo || self.split().is_some();
        self.width.set(if stereo { 1.0 } else { 0.0 });
    }

    /// Lets the block fade out, and whatever tail it has ring out.
    pub fn leave(&mut self) {
        self.leaving = true;
        self.wet.set(0.0);
        self.width.set(1.0);
    }

    pub fn set_param(&mut self, index: usize, value: f32) {
        match &mut self.body {
            Body::Effect(voice) => {
                let newest = voice.queued.as_mut().unwrap_or(&mut voice.unit);
                newest.effect.set_param(index, value);
            }
            Body::Split(split) => split.set_param(index, value),
        }
    }

    /// Returns a unit that will never be heard, if there is one.
    pub fn replace(&mut self, unit: Unit) -> Option<Unit> {
        match &mut self.body {
            Body::Effect(voice) => voice.queued.replace(unit),
            Body::Split(_) => Some(unit),
        }
    }

    /// Clears the block after something produced invalid numbers.
    pub fn recover(&mut self) {
        if !self.running {
            return;
        }
        match &mut self.body {
            Body::Effect(voice) => {
                voice.unit.effect.reset();
                if let Some(outgoing) = &mut voice.outgoing {
                    outgoing.effect.reset();
                }
            }
            Body::Split(split) => split.align.clear(),
        }
    }

    pub fn raise_peak(&self, peak: f32) {
        raise_peak(&self.peak, peak);
    }

    pub fn split(&self) -> Option<&Split> {
        match &self.body {
            Body::Effect(_) => None,
            Body::Split(split) => Some(split),
        }
    }

    pub fn split_mut(&mut self) -> Option<&mut Split> {
        match &mut self.body {
            Body::Effect(_) => None,
            Body::Split(split) => Some(split),
        }
    }

    /// Whether its place is known, and with it what is in its lanes.
    pub fn is_placed(&self) -> bool {
        self.rank != usize::MAX
    }

    /// Whether it changes the sound. A mono block does so even while bypassed.
    pub fn is_heard(&self) -> bool {
        self.running || self.width.value() != 1.0
    }

    /// Blocks in its lanes, which follow it directly.
    pub fn held(&self) -> usize {
        self.split()
            .map_or(0, |split| split.sizes[0] + split.sizes[1])
    }

    /// Whether this effect may have a tail. For a split, ask its blocks.
    pub fn rings(&self) -> bool {
        self.running && self.trails && self.split().is_none()
    }

    /// Whether what goes in can come out again much later.
    pub fn remembers(&self) -> bool {
        match &self.body {
            Body::Effect(voice) => self.rings() || voice.unit.effect.latency() > 0,
            Body::Split(_) => false,
        }
    }

    /// Delay of this block, given the blocks in its lanes.
    pub fn latency(&self, held: &[Slot]) -> usize {
        if !self.running || self.wet.target() == 0.0 {
            return 0;
        }
        match &self.body {
            Body::Effect(voice) => voice.unit.effect.latency(),
            Body::Split(split) => split.latency(lane_latencies(split, held)),
        }
    }

    /// How long a removed block has been ringing, unless it is being cut off.
    pub fn leftover_tail(&self) -> Option<usize> {
        match &self.body {
            Body::Effect(voice) if self.leaving && self.rings() => {
                (voice.tail.level.target() == 1.0).then_some(voice.tail.ringing)
            }
            _ => None,
        }
    }

    pub fn cut_tail(&mut self) {
        if let Body::Effect(voice) = &mut self.body {
            voice.tail.cut();
        }
    }

    /// Hands everything back to be freed.
    pub fn retire(self, garbage: &mut Producer<Garbage>) {
        match self.body {
            Body::Effect(voice) => {
                for unit in [Some(voice.unit), voice.outgoing, voice.queued] {
                    unit.into_iter()
                        .for_each(|unit| retire(garbage, Garbage::Unit(unit)));
                }
            }
            Body::Split(split) => retire(garbage, Garbage::Split(split)),
        }
        retire(garbage, Garbage::Block(self.id, self.peak));
    }

    /// Finishes every fade instantly.
    pub fn snap(&mut self, cut_tails: bool, garbage: &mut Producer<Garbage>) {
        let mut replaced = false;
        if let Body::Effect(voice) = &mut self.body {
            replaced = voice.queued.is_some();
            voice.finish_swap(garbage);
        }
        if (replaced || !self.running) && self.wet.target() > 0.0 {
            self.start();
        }
        self.wet.snap();
        self.width.snap();
        match &mut self.body {
            Body::Effect(voice) => self.trails = voice.unit.rings,
            Body::Split(split) => split.snap(),
        }
        if self.wet.value() == 0.0 && (cut_tails || !self.trails) {
            self.running = false;
        }
    }

    /// Stops the block where it cannot be heard. It starts afresh later.
    pub fn sleep(&mut self, garbage: &mut Producer<Garbage>) {
        if let Body::Effect(voice) = &mut self.body {
            voice.finish_swap(garbage);
        }
        let stereo = self.width.target();
        self.width = Ramp::new(1.0, self.width.length());
        self.width.set(stereo);
        if self.running {
            self.running = false;
            let target = self.wet.target();
            self.wet = Ramp::new(0.0, self.wet.length());
            self.wet.set(target);
        }
    }

    fn start(&mut self) {
        self.running = true;
        match &mut self.body {
            Body::Effect(voice) => {
                voice.unit.effect.reset();
                voice.warming = voice.unit.effect.latency();
                voice.tail.restart();
                self.trails = voice.unit.rings;
            }
            Body::Split(split) => {
                split.reset();
                self.trails = false;
            }
        }
    }

    /// Processes the block and `held`, the blocks in its lanes. The last of
    /// `scratch` belong to the lanes. `gate` fades the input of whatever rings.
    pub fn process(
        &mut self,
        held: &mut [Slot],
        [left, right]: Stereo,
        gate: Option<&[f32]>,
        scratch: &mut [Scratch],
        moment: &mut Moment,
    ) {
        // Until it has its place in the chain, it must not be heard.
        let hold = moment.hold || (moment.still && !self.running);
        let mut width = self.width;
        narrow([&mut *left, &mut *right], &mut width, hold);
        self.play(held, [&mut *left, &mut *right], gate, scratch, moment);
        narrow([left, right], &mut self.width, hold);
    }

    fn play(
        &mut self,
        held: &mut [Slot],
        [left, right]: Stereo,
        gate: Option<&[f32]>,
        scratch: &mut [Scratch],
        moment: &mut Moment,
    ) {
        let samples = left.len();
        if !self.running {
            if let Body::Effect(voice) = &mut self.body {
                voice.finish_swap(moment.garbage);
            }
            if moment.still || self.wet.target() == 0.0 {
                return;
            }
            self.start();
        }
        if self.wet.is_settled() && !moment.still {
            self.trails = match &mut self.body {
                Body::Effect(voice) => {
                    if voice.outgoing.is_none()
                        && let Some(new) = voice.queued.take()
                    {
                        voice.outgoing = Some(std::mem::replace(&mut voice.unit, new));
                        voice.warming = voice.unit.effect.latency();
                        voice.swap = Ramp::new(0.0, voice.swap.length());
                        voice.swap.set(1.0);
                    }
                    voice.unit.rings || voice.outgoing.as_ref().is_some_and(|old| old.rings)
                }
                Body::Split(_) if self.wet.value() == 1.0 => rings(held),
                Body::Split(_) => self.trails,
            };
        }
        let Some((own, deeper)) = scratch.split_first_mut() else {
            return;
        };

        let [dry_l, dry_r] = &mut own.dry;
        let (dry_l, dry_r) = (&mut dry_l[..samples], &mut dry_r[..samples]);
        let whole = match &self.body {
            Body::Effect(voice) => is_one(&voice.tail.level),
            Body::Split(_) => true,
        };
        let fading = !is_one(&self.wet) || !whole;
        // A split passes the gate on to its lanes.
        let gate_here = gate.filter(|_| self.split().is_none());
        if let Some(gate) = gate_here {
            multiply([&mut *left, &mut *right], gate);
        }
        if fading {
            dry_l.copy_from_slice(left);
            dry_r.copy_from_slice(right);
            if let Some(gate) = gate.filter(|_| gate_here.is_none()) {
                multiply([&mut *dry_l, &mut *dry_r], gate);
            }
        }
        if fading && self.trails {
            // Split the input between the block and the direct path.
            let dry = dry_l.iter_mut().zip(dry_r.iter_mut());
            for ((l, r), (dl, dr)) in left.iter_mut().zip(right.iter_mut()).zip(dry) {
                let wet = advance(&mut self.wet, moment.hold);
                (*l, *r) = (*l * wet, *r * wet);
                (*dl, *dr) = (*dl * (1.0 - wet), *dr * (1.0 - wet));
            }
        }

        match &mut self.body {
            Body::Effect(voice) => {
                voice.run([&mut *left, &mut *right], &mut own.other, moment);
            }
            Body::Split(split) => {
                let buffers = (&mut own.other, &mut own.gate[..samples], deeper);
                run_lanes(
                    split,
                    held,
                    [&mut *left, &mut *right],
                    gate,
                    buffers,
                    moment,
                );
            }
        }

        let audible = is_audible(left, right);
        if fading && self.trails {
            let dry = dry_l.iter().zip(dry_r.iter());
            for ((l, r), (dl, dr)) in left.iter_mut().zip(right).zip(dry) {
                let level = match &mut self.body {
                    Body::Effect(voice) => voice.tail.level.tick(),
                    Body::Split(_) => 1.0,
                };
                (*l, *r) = (*l * level + dl, *r * level + dr);
            }
        } else if fading {
            let warming = matches!(&self.body, Body::Effect(voice) if voice.warming > 0);
            let hold = moment.hold || warming;
            mix(left, right, dry_l, dry_r, &mut self.wet, hold);
        }
        if let Body::Effect(voice) = &mut self.body {
            voice.warming = voice.warming.saturating_sub(samples);
        }

        // Stop once nothing of the block is left to hear.
        let gone = self.wet.value() == 0.0 && self.wet.target() == 0.0;
        let ended = match &mut self.body {
            Body::Effect(voice) if gone => voice.tail.ring(samples, audible),
            Body::Effect(voice) => {
                voice.tail.feed();
                false
            }
            // The tails in the lanes take themselves away.
            Body::Split(_) => held.is_empty(),
        };
        if gone && (ended || !self.trails) && !moment.still {
            self.running = false;
        }
    }
}

/// Copies the signal into both lanes and mixes them again.
fn run_lanes(
    split: &mut Split,
    held: &mut [Slot],
    [left, right]: Stereo,
    gate: Option<&[f32]>,
    (other, own_gate, scratch): (&mut [Vec<f32>; 2], &mut [f32], &mut [Scratch]),
    moment: &mut Moment,
) {
    let samples = left.len();
    let [b_left, b_right] = other;
    let (b_left, b_right) = (&mut b_left[..samples], &mut b_right[..samples]);
    b_left.copy_from_slice(left);
    b_right.copy_from_slice(right);

    let hold = moment.hold || split.warming > 0;
    split.warming = split.warming.saturating_sub(samples);
    if !moment.hold {
        split
            .align
            .aim(split.alignment(lane_latencies(split, held)));
    }
    let soloing = !split.solo.is_settled() || split.solo.value() != 0.0;
    if soloing {
        let mut solo = split.solo;
        for (n, x) in own_gate.iter_mut().enumerate() {
            *x = (1.0 - advance(&mut solo, hold)) * gate.map_or(1.0, |gate| gate[n]);
        }
    }

    let (a, b) = held.split_at_mut(split.sizes[0]);
    let lanes = [
        (Side::A, a, [&mut *left, &mut *right]),
        (Side::B, b, [&mut *b_left, &mut *b_right]),
    ];
    for (side, slots, [l, r]) in lanes {
        let silenced = soloing && side != split.side;
        if silenced && split.asleep {
            l.fill(0.0);
            r.fill(0.0);
            continue;
        }
        let gate = if silenced { Some(&*own_gate) } else { gate };
        process_lane(slots, [&mut *l, &mut *r], gate, scratch, moment);
        if let Some(dip) = moment.dip {
            multiply([&mut *l, &mut *r], dip);
        }
        if silenced && split.is_soloed() {
            split.asleep = split.tail.ring(samples, is_audible(l, r));
        } else if silenced {
            split.tail.feed();
        }
    }
    split.mix([left, right], [b_left, b_right], hold);
}

pub(crate) fn lane_latencies(split: &Split, held: &[Slot]) -> [usize; 2] {
    let (a, b) = held.split_at(split.sizes[0]);
    [latency(a), latency(b)]
}

fn is_audible(left: &[f32], right: &[f32]) -> bool {
    peak(left).max(peak(right)) > SILENCE
}

fn is_one(ramp: &Ramp) -> bool {
    ramp.is_settled() && ramp.value() == 1.0
}

pub(crate) fn advance(fade: &mut Ramp, hold: bool) -> f32 {
    if hold { fade.value() } else { fade.tick() }
}

pub(crate) fn multiply([left, right]: Stereo, gains: &[f32]) {
    for ((l, r), gain) in left.iter_mut().zip(right).zip(gains) {
        (*l, *r) = (*l * gain, *r * gain);
    }
}

/// Averages both sides as far as `width` is below one.
fn narrow([left, right]: Stereo, width: &mut Ramp, hold: bool) {
    if is_one(width) {
        return;
    }
    for (l, r) in left.iter_mut().zip(right) {
        let (mid, side) = (0.5 * (*l + *r), 0.5 * (*l - *r) * advance(width, hold));
        (*l, *r) = (mid + side, mid - side);
    }
}

fn add(to: &mut [f32], from: &[f32]) {
    for (to, from) in to.iter_mut().zip(from) {
        *to += from;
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
        let amount = advance(fade, hold);
        *l = fl + (*l - fl) * amount;
        *r = fr + (*r - fr) * amount;
    }
}

/// Sends something back to be freed. The queue is sized never to fill, but if
/// it did, leaking is safer than freeing on the audio thread.
pub(crate) fn retire(queue: &mut Producer<Garbage>, garbage: Garbage) {
    if let Err(rtrb::PushError::Full(garbage)) = queue.push(garbage) {
        std::mem::forget(garbage);
    }
}

#[cfg(test)]
impl Slot {
    pub fn is_bypassed(&self) -> bool {
        match &self.body {
            Body::Effect(_) => self.wet.target() == 0.0,
            Body::Split(split) => split.solo.target() == 1.0,
        }
    }

    pub fn is_stereo(&self) -> bool {
        self.width.target() == 1.0
    }

    /// Blocks that cannot be heard have yet to fade in.
    pub fn is_settled(&self) -> bool {
        !self.running
            || self.width.is_settled()
                && self.wet.value() == self.wet.target()
                && match &self.body {
                    Body::Effect(voice) => voice.outgoing.is_none() && voice.queued.is_none(),
                    Body::Split(split) => split.solo.is_settled(),
                }
    }
}
