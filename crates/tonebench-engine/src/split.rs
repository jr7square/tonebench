//! The part of a split that joins its lanes: levels, pan, bypass and delay
//! alignment.
//!
//! Pan is a balance control. At the centre both channels keep their level;
//! turning it lowers only the channel it turns away from, down to silence. A
//! stereo lane therefore stays stereo, and a mono one keeps its level on the
//! side it is turned to.
//!
//! A bypassed split plays lane A alone, at unity and centred, like an A/B box
//! that adds or drops a second amp. Passing the dry signal instead would send
//! an instrument without any amp to the speakers.

use tonebench_dsp::{Ramp, db_to_gain};

use crate::{
    Side,
    slot::{Tail, Times, advance},
};

const LEVEL: [usize; 2] = [0, 1];
const PAN: [usize; 2] = [2, 3];
const INVERT_B: usize = 4;

const SMOOTH_SECONDS: f32 = 0.02;
/// Largest difference between lanes that can be aligned.
const ALIGN_SECONDS: f32 = 0.1;

/// Two channels.
pub(crate) type Stereo<'a> = [&'a mut [f32]; 2];

pub(crate) struct Split {
    values: [f32; 5],
    /// Gain by lane and channel.
    gains: [[Ramp; 2]; 2],
    /// One plays `side` alone, exactly as if its blocks were not in a lane.
    pub solo: Ramp,
    pub side: Side,
    /// Whether the lane silenced by `solo` has nothing left to say, so that it
    /// is not processed.
    pub asleep: bool,
    /// Samples until a lane that has just been woken has got past its latency.
    pub warming: usize,
    /// What is left of the lane silenced by `solo`.
    pub tail: Tail,
    pub align: Align,
    /// Samples since the other lane fell silent, apart from what is still being
    /// delayed.
    alone: usize,
    /// Blocks in each lane, including nested ones.
    pub sizes: [usize; 2],
    /// Whether the split is being removed while its blocks stay.
    pub dissolving: bool,
}

impl Split {
    pub fn new(values: &[f32], bypassed: bool, sample_rate: f32) -> Self {
        let times = Times::new(sample_rate);
        let gain = Ramp::new(1.0, (sample_rate * SMOOTH_SECONDS) as u32);
        let mut split = Self {
            values: [0.0; 5],
            gains: [[gain; 2]; 2],
            solo: Ramp::new(f32::from(bypassed), times.fade),
            side: Side::A,
            asleep: bypassed,
            warming: 0,
            tail: Tail::new(times),
            align: Align::new(sample_rate, times.fade),
            alone: 0,
            sizes: [0; 2],
            dissolving: false,
        };
        for (index, value) in values.iter().enumerate() {
            split.set_param(index, *value);
        }
        split.snap();
        split
    }

    pub fn set_param(&mut self, index: usize, value: f32) {
        let Some(stored) = self.values.get_mut(index) else {
            return;
        };
        *stored = value;
        for (lane, gains) in self.gains.iter_mut().enumerate() {
            let inverted = lane == 1 && self.values[INVERT_B] >= 0.5;
            let level = db_to_gain(self.values[LEVEL[lane]]) * if inverted { -1.0 } else { 1.0 };
            let pan = self.values[PAN[lane]] / 100.0;
            gains[0].set(level * (1.0 - pan).min(1.0));
            gains[1].set(level * (1.0 + pan).min(1.0));
        }
    }

    pub fn set_bypassed(&mut self, bypassed: bool) {
        self.solo.set(f32::from(bypassed));
        if !bypassed {
            self.tail.revive();
        }
    }

    /// Finishes every fade.
    pub fn snap(&mut self) {
        self.solo.snap();
        self.gains.iter_mut().flatten().for_each(Ramp::snap);
    }

    /// Forgets the past, to be heard from now on.
    pub fn reset(&mut self) {
        self.snap();
        self.asleep = self.solo.value() == 1.0;
        self.warming = 0;
        self.tail.restart();
        self.align.reset();
    }

    pub fn is_soloed(&self) -> bool {
        self.solo.is_settled() && self.solo.value() == 1.0
    }

    /// Whether the output is exactly that of lane `side`, provided that the
    /// other one is silent.
    pub fn is_transparent(&self) -> bool {
        let [own, other] = [self.side, self.side.other()].map(|side| self.align.to[side.index()]);
        self.is_soloed() && self.align.is_settled() && own == 0 && self.alone >= other
    }

    /// Delay of the whole split, given that of its lanes.
    pub fn latency(&self, lanes: [usize; 2]) -> usize {
        if self.solo.target() == 1.0 {
            lanes[self.side.index()]
        } else {
            lanes[0].max(lanes[1])
        }
    }

    /// Delays that line the lanes up.
    pub fn alignment(&self, lanes: [usize; 2]) -> [usize; 2] {
        lanes.map(|lane| self.latency(lanes).saturating_sub(lane))
    }

    /// Mixes lane B into lane A.
    pub fn mix(&mut self, [al, ar]: Stereo, [bl, br]: Stereo, hold: bool) {
        self.align
            .process([[&mut *al, &mut *ar], [&mut *bl, &mut *br]]);
        self.alone = if self.is_soloed() {
            self.alone.saturating_add(al.len())
        } else {
            0
        };
        let (solo_lane, other) = (self.side.index(), self.side.other().index());
        let b = bl.iter().zip(br.iter());
        for ((l, r), (bl, br)) in al.iter_mut().zip(ar.iter_mut()).zip(b) {
            let solo = advance(&mut self.solo, hold);
            let tail = self.tail.level.tick();
            let mut gains = [[0.0; 2]; 2];
            for (gain, ramp) in gains
                .iter_mut()
                .flatten()
                .zip(self.gains.iter_mut().flatten())
            {
                *gain = ramp.tick();
            }
            for gain in &mut gains[solo_lane] {
                *gain += (1.0 - *gain) * solo;
            }
            for gain in &mut gains[other] {
                *gain *= tail;
            }
            *l = *l * gains[0][0] + bl * gains[1][0];
            *r = *r * gains[0][1] + br * gains[1][1];
        }
    }
}

/// Delays either lane by whole samples, crossfading when the delay changes.
pub(crate) struct Align {
    /// Past samples by lane and channel.
    memory: [[Box<[f32]>; 2]; 2],
    position: usize,
    /// Samples in memory since it was last cleared.
    filled: usize,
    from: [usize; 2],
    to: [usize; 2],
    fade: Ramp,
}

impl Align {
    fn new(sample_rate: f32, fade: u32) -> Self {
        let size = ((sample_rate * ALIGN_SECONDS) as usize + 1).next_power_of_two();
        let line = || vec![0.0; size].into_boxed_slice();
        Self {
            memory: [[line(), line()], [line(), line()]],
            position: 0,
            filled: 0,
            from: [0; 2],
            to: [0; 2],
            fade: Ramp::new(1.0, fade),
        }
    }

    fn reset(&mut self) {
        self.clear();
        self.jump([0; 2]);
    }

    pub fn clear(&mut self) {
        self.filled = 0;
        self.memory
            .iter_mut()
            .flatten()
            .for_each(|line| line.fill(0.0));
    }

    fn is_settled(&self) -> bool {
        self.fade.is_settled()
    }

    fn limit(&self, delays: [usize; 2]) -> [usize; 2] {
        delays.map(|delay| delay.min(self.memory[0][0].len() - 1))
    }

    /// Fades to new delays, once any fade that is under way has ended and there
    /// is enough in memory.
    pub fn aim(&mut self, delays: [usize; 2]) {
        let delays = self.limit(delays);
        let ready = self.is_settled() && delays.iter().all(|delay| *delay <= self.filled);
        if ready && delays != self.to {
            self.from = self.to;
            self.to = delays;
            self.fade = Ramp::new(0.0, self.fade.length());
            self.fade.set(1.0);
        }
    }

    /// Changes the delays at once.
    pub fn jump(&mut self, delays: [usize; 2]) {
        self.to = self.limit(delays);
        self.fade.set(1.0);
        self.fade.snap();
    }

    fn process(&mut self, lanes: [Stereo; 2]) {
        let samples = lanes[0][0].len();
        let start = self.fade;
        let fading = !start.is_settled();
        for (lane, (channels, memory)) in lanes.into_iter().zip(&mut self.memory).enumerate() {
            let (from, to) = (self.from[lane], self.to[lane]);
            for (channel, memory) in channels.into_iter().zip(memory) {
                let mask = memory.len() - 1;
                let mut fade = start;
                let mut at = self.position;
                for x in channel {
                    memory[at & mask] = *x;
                    *x = memory[at.wrapping_sub(to) & mask];
                    if fading {
                        let old = memory[at.wrapping_sub(from) & mask];
                        *x = old + (*x - old) * fade.tick();
                    }
                    at = at.wrapping_add(1);
                }
                self.fade = fade;
            }
        }
        self.position = self.position.wrapping_add(samples);
        self.filled = self.filled.saturating_add(samples);
    }
}
