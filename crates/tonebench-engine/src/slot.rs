//! One block on the audio thread, with its crossfades and tail.

use std::sync::{Arc, atomic::AtomicU32};

use rtrb::Producer;
use tonebench_dsp::Ramp;

use crate::{
    BlockId, Garbage, Unit,
    meter::{peak, raise_peak},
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

/// Work buffers for crossfades.
pub(crate) struct Scratch {
    dry: [Vec<f32>; 2],
    old: [Vec<f32>; 2],
}

impl Scratch {
    pub fn new(max_block: usize) -> Self {
        let buffers = || [vec![0.0; max_block], vec![0.0; max_block]];
        Self {
            dry: buffers(),
            old: buffers(),
        }
    }
}

pub(crate) struct Slot {
    pub id: BlockId,
    unit: Unit,
    /// Unit being replaced, audible until `swap` reaches one.
    outgoing: Option<Unit>,
    /// Replacement that arrived while another fade was running.
    queued: Option<Unit>,
    swap: Ramp,
    /// Zero passes the input through, one is fully processed.
    wet: Ramp,
    /// Whether bypassing fades the effect's input, so that its tail stays, or
    /// its output. Changes only while the two are equivalent.
    trails: bool,
    /// Whether the effect can be heard.
    pub running: bool,
    pub leaving: bool,
    /// Volume of the effect, lowered to cut off a tail.
    level: Ramp,
    /// Samples since the effect's input stopped.
    ringing: usize,
    /// Samples since the tail was last audible.
    quiet: usize,
    peak: Arc<AtomicU32>,
    times: Times,
}

impl Slot {
    pub fn new(
        id: BlockId,
        unit: Unit,
        bypassed: bool,
        peak: Arc<AtomicU32>,
        times: Times,
    ) -> Self {
        let mut wet = Ramp::new(0.0, times.fade);
        wet.set(if bypassed { 0.0 } else { 1.0 });
        Self {
            id,
            trails: unit.rings,
            unit,
            outgoing: None,
            queued: None,
            swap: Ramp::new(1.0, times.fade),
            wet,
            running: false,
            leaving: false,
            level: Ramp::new(1.0, times.fade),
            ringing: 0,
            quiet: 0,
            peak,
            times,
        }
    }

    pub fn set_bypassed(&mut self, bypassed: bool) {
        self.wet.set(if bypassed { 0.0 } else { 1.0 });
        if !bypassed && self.level.target() != 1.0 {
            self.level = Ramp::new(self.level.value(), self.times.fade);
            self.level.set(1.0);
        }
    }

    pub fn set_param(&mut self, index: usize, value: f32) {
        let newest = self.queued.as_mut().unwrap_or(&mut self.unit);
        newest.effect.set_param(index, value);
    }

    /// Returns a unit that will never be heard, if there is one.
    pub fn replace(&mut self, unit: Unit) -> Option<Unit> {
        self.queued.replace(unit)
    }

    /// Clears the effect after it produced invalid numbers.
    pub fn recover(&mut self) {
        if self.running {
            self.unit.effect.reset();
            if let Some(outgoing) = &mut self.outgoing {
                outgoing.effect.reset();
            }
        }
    }

    pub fn raise_peak(&self, peak: f32) {
        raise_peak(&self.peak, peak);
    }

    /// How long a removed block has been ringing, unless it is being cut off.
    pub fn leftover_tail(&self) -> Option<usize> {
        (self.leaving && self.running && self.trails && self.level.target() == 1.0)
            .then_some(self.ringing)
    }

    pub fn cut_tail(&mut self) {
        if self.level.target() != 0.0 {
            self.level = Ramp::new(self.level.value(), self.times.cut);
            self.level.set(0.0);
        }
    }

    /// Hands everything back to be freed.
    pub fn retire(self, garbage: &mut Producer<Garbage>) {
        for unit in [Some(self.unit), self.outgoing, self.queued] {
            unit.into_iter()
                .for_each(|unit| retire(garbage, Garbage::Unit(unit)));
        }
        retire(garbage, Garbage::Block(self.id, self.peak));
    }

    /// Finishes every fade instantly.
    pub fn snap(&mut self, cut_tails: bool, garbage: &mut Producer<Garbage>) {
        let replaced = self.queued.is_some();
        self.finish_swap(garbage);
        if (replaced || !self.running) && self.wet.target() > 0.0 {
            self.start();
        }
        self.wet.snap();
        if self.wet.value() == 0.0 && (cut_tails || !self.unit.rings) {
            self.running = false;
        }
        self.trails = self.unit.rings;
    }

    fn start(&mut self) {
        self.unit.effect.reset();
        self.running = true;
        self.trails = self.unit.rings;
        self.level = Ramp::new(1.0, self.times.fade);
    }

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

    /// `hold` freezes fades so that the old sound continues under a duck.
    pub fn process(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        hold: bool,
        scratch: &mut Scratch,
        garbage: &mut Producer<Garbage>,
    ) {
        if !self.running {
            self.finish_swap(garbage);
            if hold || self.wet.target() == 0.0 {
                return;
            }
            self.start();
        }
        if self.wet.is_settled() {
            if !hold
                && self.outgoing.is_none()
                && let Some(new) = self.queued.take()
            {
                self.outgoing = Some(std::mem::replace(&mut self.unit, new));
                self.swap = Ramp::new(0.0, self.swap.length());
                self.swap.set(1.0);
            }
            self.trails = self.unit.rings || self.outgoing.as_ref().is_some_and(|old| old.rings);
        }

        let [dry_l, dry_r] = &mut scratch.dry;
        let (dry_l, dry_r) = (&mut dry_l[..left.len()], &mut dry_r[..left.len()]);
        let fading = !is_one(&self.wet) || !is_one(&self.level);
        if fading {
            dry_l.copy_from_slice(left);
            dry_r.copy_from_slice(right);
        }
        if fading && self.trails {
            // Split the input between the effect and the direct path.
            let dry = dry_l.iter_mut().zip(dry_r.iter_mut());
            for ((l, r), (dl, dr)) in left.iter_mut().zip(right.iter_mut()).zip(dry) {
                let wet = advance(&mut self.wet, hold);
                (*l, *r) = (*l * wet, *r * wet);
                (*dl, *dr) = (*dl * (1.0 - wet), *dr * (1.0 - wet));
            }
        }

        self.run(left, right, hold, &mut scratch.old);

        let audible = peak(left).max(peak(right)) > SILENCE;
        if fading && self.trails {
            let dry = dry_l.iter().zip(dry_r.iter());
            for ((l, r), (dl, dr)) in left.iter_mut().zip(right).zip(dry) {
                let level = self.level.tick();
                (*l, *r) = (*l * level + dl, *r * level + dr);
            }
        } else if fading {
            mix(left, right, dry_l, dry_r, &mut self.wet, hold);
        }
        if self.swap.value() == 1.0
            && let Some(old) = self.outgoing.take()
        {
            retire(garbage, Garbage::Unit(old));
        }
        self.track_tail(dry_l.len(), audible);
    }

    /// Runs the effect, crossfading from the one it replaces.
    fn run(&mut self, left: &mut [f32], right: &mut [f32], hold: bool, old: &mut [Vec<f32>; 2]) {
        if let Some(outgoing) = &mut self.outgoing {
            let [old_l, old_r] = old;
            let (old_l, old_r) = (&mut old_l[..left.len()], &mut old_r[..left.len()]);
            old_l.copy_from_slice(left);
            old_r.copy_from_slice(right);
            outgoing.effect.process(old_l, old_r);
            self.unit.effect.process(left, right);
            mix(left, right, old_l, old_r, &mut self.swap, hold);
        } else {
            self.unit.effect.process(left, right);
        }
    }

    /// Stops the effect once nothing of it is left to hear.
    fn track_tail(&mut self, samples: usize, audible: bool) {
        if self.wet.value() != 0.0 || self.wet.target() != 0.0 {
            self.ringing = 0;
            self.quiet = 0;
            return;
        }
        self.ringing = self.ringing.saturating_add(samples);
        self.quiet = if audible { 0 } else { self.quiet + samples };
        if self.ringing >= self.times.tail {
            self.cut_tail();
        }
        if !self.trails || self.quiet >= self.times.quiet || self.level.value() == 0.0 {
            self.running = false;
        }
    }
}

fn is_one(ramp: &Ramp) -> bool {
    ramp.is_settled() && ramp.value() == 1.0
}

fn advance(fade: &mut Ramp, hold: bool) -> f32 {
    if hold { fade.value() } else { fade.tick() }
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
        self.wet.target() == 0.0
    }

    pub fn is_settled(&self) -> bool {
        self.wet.value() == self.wet.target() && self.outgoing.is_none() && self.queued.is_none()
    }
}
