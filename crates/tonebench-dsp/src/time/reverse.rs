//! Reverse delay: plays what was just heard backwards, piece by piece.
//!
//! An original design. A head that moves backwards through the memory falls
//! behind by two samples per sample. Each piece fades into the next at equal
//! power. A second set of pieces, half a piece later, answers on the right.

use std::f32::consts::FRAC_PI_2;

use super::{
    Mix,
    echo::{limit, one_pole},
    flush, log,
    memory::Memory,
    percent,
};
use crate::{Descriptor, Effect, Kind, ParamSpec, Ramp};

type Frame = [f32; 2];

const MAX_MS: f32 = 1500.0;
/// Shortest fade between pieces.
const LEAST_FADE_MS: f32 = 15.0;
const RUMBLE_HZ: f32 = 70.0;

const PARAMS: [ParamSpec; 6] = [
    log("time", "Time", "ms", [100.0, 500.0, MAX_MS]),
    percent("feedback", "Feedback", 95.0, 25.0),
    percent("smooth", "Smooth", 100.0, 40.0),
    log("tone", "Tone", "Hz", [1000.0, 5500.0, 16_000.0]),
    percent("spread", "Spread", 100.0, 40.0),
    percent("mix", "Mix", 100.0, 40.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "reverse",
    name: "Reverse Delay",
    kind: Kind::Delay,
    about: "Your notes come back backwards and swell into the next ones. Turn Mix all the way \
            up and it plays like a bowed instrument.",
    inspired_by: None,
    params: &PARAMS,
    create: |rate| Box::new(Reverse::new(rate)),
};

/// One stretch of sound played backwards.
#[derive(Clone, Copy, Debug, Default)]
struct Piece {
    age: usize,
    fade_in: usize,
    /// When the next piece starts and this one begins to fade.
    end: usize,
    fade_out: usize,
}

impl Piece {
    fn level(&self) -> f32 {
        let part = if self.age < self.fade_in {
            self.age as f32 / self.fade_in as f32
        } else if self.age < self.end {
            return 1.0;
        } else if self.age < self.end + self.fade_out {
            1.0 - (self.age - self.end) as f32 / self.fade_out as f32
        } else {
            return 0.0;
        };
        (FRAC_PI_2 * part * part * (3.0 - 2.0 * part)).sin()
    }
}

/// An endless row of pieces, of which two sound at a time.
#[derive(Clone, Copy, Debug, Default)]
struct Row {
    pieces: [Piece; 2],
    newest: usize,
}

impl Row {
    /// Samples until the next piece starts.
    fn left(&self) -> usize {
        let piece = &self.pieces[self.newest];
        piece.end.saturating_sub(piece.age)
    }

    fn start(&mut self, len: usize, fade: usize) {
        let fade_in = self.pieces[self.newest].fade_out;
        self.newest = 1 - self.newest;
        // Never so short that a third piece would sound.
        let end = len.max(fade_in);
        self.pieces[self.newest] = Piece {
            age: 0,
            fade_in,
            end,
            fade_out: fade.min(end / 2),
        };
    }

    /// What sounds, and the sum of the pieces' levels.
    #[inline]
    fn play(&mut self, memory: &Memory<Frame>) -> (Frame, f32) {
        let mut out = Frame::default();
        let mut sum = 0.0;
        for piece in &mut self.pieces {
            let level = piece.level();
            if level > 0.0 {
                let mut cell = [Frame::default()];
                memory.read(0, 2 * piece.age + 1, &mut cell);
                sum += level;
                out[0] += level * cell[0][0];
                out[1] += level * cell[0][1];
            }
            piece.age += 1;
        }
        (out, sum)
    }
}

struct Reverse {
    rate: f32,
    memory: Memory<Frame>,
    longest: usize,
    len: usize,
    smooth: f32,
    /// On the beat, and half a piece later.
    rows: [Row; 2],
    feedback: Ramp,
    treble: Ramp,
    spread: Ramp,
    mix: Mix,
    bass: f32,
    /// Of the filters: left, right on the beat, and right half a piece later.
    low: [f32; 3],
    rumble: [f32; 3],
}

impl Reverse {
    fn new(rate: f32) -> Self {
        let ticks = (rate * 0.03) as u32;
        let samples = |ms: f32| (ms * rate / 1000.0).round() as usize;
        let longest = samples(MAX_MS);
        let mut reverse = Self {
            rate,
            // The last sample of the longest piece is one and a half lengths old,
            // and its head has moved twice as far.
            memory: Memory::new(3 * longest + 8),
            longest,
            len: samples(PARAMS[0].default),
            smooth: PARAMS[2].default / 100.0,
            rows: [Row::default(); 2],
            feedback: Ramp::new(PARAMS[1].default / 100.0, ticks),
            treble: Ramp::new(one_pole(PARAMS[3].default, rate), ticks),
            spread: Ramp::new(PARAMS[4].default / 100.0, ticks),
            mix: Mix::new(PARAMS[5].default, ticks),
            bass: one_pole(RUMBLE_HZ, rate),
            low: [0.0; 3],
            rumble: [0.0; 3],
        };
        reverse.reset();
        reverse
    }

    fn fade(&self, len: usize) -> usize {
        let least = (LEAST_FADE_MS * self.rate / 1000.0) as usize;
        ((0.5 * self.smooth * len as f32) as usize).max(least)
    }

    fn advance_rows(&mut self) {
        if self.rows[0].left() == 0 {
            self.rows[0].start(self.len, self.fade(self.len));
        }
        if self.rows[1].left() == 0 {
            // Until the middle of the next piece of the first row, whatever has
            // happened to the time meanwhile.
            let len = (self.rows[0].left() + self.len / 2).min(self.longest);
            self.rows[1].start(len, self.fade(len));
        }
    }
}

impl Effect for Reverse {
    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            0 => self.len = (value * self.rate / 1000.0).round() as usize,
            1 => self.feedback.set(value / 100.0),
            2 => self.smooth = value / 100.0,
            3 => self.treble.set(one_pole(value, self.rate)),
            4 => self.spread.set(value / 100.0),
            5 => self.mix.set(value),
            _ => {}
        }
    }

    fn reset(&mut self) {
        self.memory.clear();
        // The first pieces fade in like all others.
        let fade_out = self.fade(self.len).min(self.len / 2);
        let before = Piece {
            fade_out,
            ..Piece::default()
        };
        self.rows = [Row {
            pieces: [before; 2],
            newest: 0,
        }; 2];
        self.rows[1].pieces[0].end = self.len / 2;
        self.feedback.snap();
        self.treble.snap();
        self.spread.snap();
        self.mix.snap();
        self.low = [0.0; 3];
        self.rumble = [0.0; 3];
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            self.advance_rows();
            let (on, sum) = self.rows[0].play(&self.memory);
            let (off, _) = self.rows[1].play(&self.memory);
            let spread = self.spread.tick();
            let (late, early) = if spread == 0.0 {
                (0.0, 1.0)
            } else {
                (FRAC_PI_2 * spread).sin_cos()
            };
            let mut wet = [on[0], on[1], off[1]];
            let treble = self.treble.tick();
            for (channel, x) in wet.iter_mut().enumerate() {
                let low = &mut self.low[channel];
                *low = flush(*low + (*x - *low) * treble);
                let rumble = &mut self.rumble[channel];
                *rumble = flush(*rumble + (*low - *rumble) * self.bass);
                *x = *low - *rumble;
            }
            // Pieces that overlap may be alike and add up to more than either. With their
            // sum taken back, no round is ever louder than the one before.
            let feedback = self.feedback.tick() / sum.max(1.0);
            // The later pieces are heard but do not go round again.
            let input = [*l + feedback * wet[0], *r + feedback * wet[1]];
            self.memory.write(0, &[input.map(|x| flush(limit(x)))]);
            self.memory.advance(1);
            let (dry, level) = self.mix.tick();
            *l = dry * *l + level * wet[0];
            *r = dry * *r + level * (early * wet[1] + late * wet[2]);
        }
    }
}
