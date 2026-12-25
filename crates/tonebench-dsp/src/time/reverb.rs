//! Smooth algorithmic reverb.
//!
//! An original sixteen-line feedback delay network. Sources:
//! - J.-M. Jot and A. Chaigne, "Digital delay networks for designing
//!   artificial reverberators", AES 90th Convention, 1991: lossless mixing
//!   with per-line absorption, so that every line decays at the same rate.
//! - G. Luff, "Let's Write a Reverb", ADC 2021: diffusion by short
//!   multichannel delays followed by a Hadamard mix.
//! - M. R. Schroeder, "Natural sounding artificial reverberation", JAES 10(3),
//!   1962: the modal density that long line lengths provide.
//!
//! Slow, independent modulation of every line keeps the few modes of small
//! sizes and long decays from ringing.

use std::f32::consts::{FRAC_1_SQRT_2, TAU};

use super::{
    Mix, Swap, flush, log,
    memory::{Memory, lagrange, split},
    percent,
};
use crate::{Coefficients, Descriptor, Effect, Kind, ParamSpec, Ramp, Svf, Taper};

const LINES: usize = 16;
const STAGES: usize = 3;
/// Samples between coefficient and modulation updates, interpolated between.
/// Also the longest block processed at once, so it must stay well below the
/// shortest loop delay.
const CONTROL_INTERVAL: usize = 32;

type Lanes = [f32; LINES];
type Block = [f32; CONTROL_INTERVAL];

/// Loop delays at full size.
const LINE_MS: Lanes = [
    38.9, 44.3, 51.1, 58.7, 66.1, 74.9, 82.7, 91.3, 100.9, 110.3, 121.1, 132.7, 144.1, 157.3,
    171.1, 187.3,
];
/// Longest delay of each diffusion stage at full size.
const STAGE_MS: [f32; STAGES] = [13.0, 29.0, 53.0];
/// Spreads the two inputs over sixteen lines without changing their energy.
const INPUT_GAIN: f32 = 0.25 * FRAC_1_SQRT_2;
const SMALLEST: f32 = 0.28;
const MAX_PRE_DELAY_MS: f32 = 250.0;
const MODULATION_MS: f32 = 0.6;
/// Share of the modulation that always remains. Too slight to hear as
/// movement, it keeps static modes from ringing.
const LEAST_MODULATION: f32 = 0.12;
/// Level of the diffused input relative to the loop, set so that the onset
/// joins the tail without a bump.
const ONSET: f32 = 0.5;
/// Input rolled off below this, to keep long tails from turning to mud.
const LOW_CUT_HZ: f32 = 110.0;

/// Orthogonal sign patterns for the two channels' inputs and outputs. Both are
/// bent sequences, which correlate equally with every row of the Hadamard
/// matrix, so each channel hears all lines at the same level.
const SIGNS: [Lanes; 2] = [signs(0), signs(1)];

const fn signs(flip: usize) -> Lanes {
    let mut signs = [1.0; LINES];
    let mut i = 0;
    while i < LINES {
        if ((i & (i >> 1)) ^ ((i >> 2) & (i >> 3)) ^ (i & flip)) & 1 == 1 {
            signs[i] = -1.0;
        }
        i += 1;
    }
    signs
}

const PARAMS: [ParamSpec; 7] = [
    log("decay", "Decay", "s", [0.3, 2.8, 30.0]),
    percent("size", "Size", 100.0, 60.0),
    ParamSpec {
        id: "pre_delay",
        name: "Pre-Delay",
        unit: "ms",
        min: 0.0,
        max: MAX_PRE_DELAY_MS,
        default: 20.0,
        taper: Taper::Linear,
    },
    log("tone", "Tone", "Hz", [1000.0, 4500.0, 16_000.0]),
    percent("modulation", "Modulation", 100.0, 35.0),
    // Of the reverb alone: 0 is mono, and above 100 the sides are raised.
    percent("width", "Width", 150.0, 100.0),
    percent("mix", "Mix", 100.0, 25.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "reverb",
    name: "Reverb",
    kind: Kind::Reverb,
    about: "A room around the guitar, from a small chamber to a cathedral.",
    inspired_by: None,
    params: &PARAMS,
    create: |rate| Box::new(Reverb::new(rate)),
};

/// A delay in samples for everything held in the memory.
#[derive(Clone, Copy, Debug)]
struct Delays {
    pre: usize,
    stages: [[usize; LINES]; STAGES],
    lines: [usize; LINES],
}

impl Delays {
    fn new(size: f32, pre_ms: f32, rate: f32) -> Self {
        let scale = (SMALLEST + (1.0 - SMALLEST) * size / 100.0) * rate / 1000.0;
        Self {
            pre: (pre_ms * rate / 1000.0).round() as usize,
            stages: std::array::from_fn(|stage| {
                std::array::from_fn(|i| {
                    // One delay in each sixteenth of the range, in shuffled
                    // order and at an irregular place within it.
                    let slot = (i * 5 + stage * 7) % LINES;
                    let place = ((i + stage * LINES + 1) as f32 * 0.618_034).fract();
                    let share = (slot as f32 + place) / LINES as f32;
                    (STAGE_MS[stage] * share * scale).round() as usize
                })
            }),
            lines: LINE_MS.map(|ms| (ms * scale).round() as usize),
        }
    }
}

/// Where each delay line starts in the memory.
#[derive(Debug)]
struct Layout {
    pre: [usize; 2],
    stages: [[usize; LINES]; STAGES],
    lines: [usize; LINES],
    len: usize,
}

impl Layout {
    fn new(rate: f32) -> Self {
        let longest = Delays::new(100.0, MAX_PRE_DELAY_MS, rate);
        let margin = (MODULATION_MS * rate / 1000.0) as usize + 4 + CONTROL_INTERVAL;
        let mut len = 0;
        let mut place = |delay: usize| {
            let start = len;
            len += delay + margin;
            start
        };
        Self {
            pre: [longest.pre; 2].map(&mut place),
            stages: longest.stages.map(|stage| stage.map(&mut place)),
            lines: longest.lines.map(&mut place),
            len,
        }
    }
}

/// Values that move in a straight line between control updates.
#[derive(Debug, Default)]
struct Glide {
    value: Lanes,
    step: Lanes,
}

impl Glide {
    /// Lands on the last target and heads for the next.
    fn aim(&mut self, last: &Lanes, next: &Lanes) {
        self.value = *last;
        for i in 0..LINES {
            self.step[i] = (next[i] - last[i]) / CONTROL_INTERVAL as f32;
        }
    }

    /// Returns line `i`'s value and moves it on by one sample.
    #[inline]
    fn next(&mut self, i: usize) -> f32 {
        let value = self.value[i];
        self.value[i] += self.step[i];
        value
    }
}

/// What the control updates produce for each line.
#[derive(Clone, Copy, Debug, Default)]
struct Targets {
    gain: Lanes,
    pole: Lanes,
    offset: Lanes,
}

struct Reverb {
    rate: f32,
    memory: Memory<f32>,
    layout: Layout,
    size: f32,
    pre_ms: f32,
    delays: Swap<Delays>,
    /// Progress of the delays' crossfade that absorption was computed for.
    share: f32,
    /// Natural logarithms, ticking at the control rate like `depth`.
    decay: Ramp,
    tone: Ramp,
    depth: Ramp,
    width: Ramp,
    mix: Mix,
    level: Ramp,
    low_cut: Coefficients,
    high_cut: Coefficients,
    input: [[Svf; 2]; 2],
    phase: Lanes,
    targets: Targets,
    gain: Glide,
    pole: Glide,
    offset: Glide,
    absorption: Lanes,
    until_update: usize,
}

impl Reverb {
    fn new(rate: f32) -> Self {
        let ticks = (rate * 0.05) as u32;
        let control_ticks = ticks / CONTROL_INTERVAL as u32;
        let layout = Layout::new(rate);
        let (size, pre_ms) = (PARAMS[1].default, PARAMS[2].default);
        let mut reverb = Self {
            rate,
            memory: Memory::new(layout.len),
            layout,
            size,
            pre_ms,
            // Whole intervals, so that a block is either all fade or none.
            delays: Swap::new(
                Delays::new(size, pre_ms, rate),
                ((rate * 0.08) as u32).next_multiple_of(CONTROL_INTERVAL as u32),
            ),
            share: 1.0,
            decay: Ramp::new(PARAMS[0].default.ln(), control_ticks),
            tone: Ramp::new(PARAMS[3].default.ln(), control_ticks),
            depth: Ramp::new(PARAMS[4].default / 100.0, control_ticks),
            width: Ramp::new(PARAMS[5].default / 100.0, ticks),
            mix: Mix::new(PARAMS[6].default, ticks),
            level: Ramp::new(1.0, ticks),
            low_cut: Coefficients::high_pass(LOW_CUT_HZ, 0.707, rate),
            high_cut: Coefficients::default(),
            input: Default::default(),
            phase: Lanes::default(),
            targets: Targets::default(),
            gain: Glide::default(),
            pole: Glide::default(),
            offset: Glide::default(),
            absorption: Lanes::default(),
            until_update: 0,
        };
        reverb.reset();
        reverb
    }

    /// Computes each line's absorption filter: a one-pole low-pass that gives
    /// the decay time at low frequencies and half of it at the tone frequency.
    fn absorb(&mut self) {
        let decay = f64::from(self.decay.value()).exp();
        let tone = self.tone.value().exp();
        self.high_cut = Coefficients::low_pass(2.0 * tone, 0.707, self.rate);
        let cos = f64::from(TAU * (tone / self.rate).min(0.45)).cos();
        let mut mean = 0.0;
        self.share = self.delays.share();
        for i in 0..LINES {
            // While the size changes, absorption follows the crossfade.
            let [from, to] = [&self.delays.from, &self.delays.to].map(|d| d.lines[i] as f64);
            let delay = from + (to - from) * f64::from(self.share);
            let seconds = delay / f64::from(self.rate);
            let gain = (-1000.0_f64.ln() * seconds / decay).exp();
            // The filter's own loss at `tone` must equal the broadband loss:
            // solve |1 - p|^2 / |1 - p e^-jw|^2 = gain^2 for the pole p.
            let power = gain * gain;
            let half = (1.0 - power * cos) / (1.0 - power);
            let pole = half - (half * half - 1.0).sqrt();
            self.targets.gain[i] = (gain * (1.0 - pole)) as f32;
            self.targets.pole[i] = pole as f32;
            mean += power / LINES as f64;
        }
        // Sustained input builds up by 1 / (1 - mean) in power. Undoing most of
        // that makes the wet signal about as loud as the dry one by default,
        // and lets long tails bloom by a few decibels.
        self.level.set((1.0 - mean).powf(0.35) as f32);
    }

    fn modulate(&mut self) {
        let depth = LEAST_MODULATION + (1.0 - LEAST_MODULATION) * self.depth.value();
        let depth = depth * MODULATION_MS * self.rate / 1000.0;
        let seconds = CONTROL_INTERVAL as f32 / self.rate;
        for (i, phase) in self.phase.iter_mut().enumerate() {
            let hz = 0.31 + 0.053 * ((i * 7) % LINES) as f32;
            *phase = (*phase + hz * seconds).fract();
            self.targets.offset[i] = depth * (*phase * TAU).sin();
        }
    }

    fn control(&mut self) {
        let last = self.targets;
        let moving = !self.decay.is_settled() || !self.tone.is_settled();
        self.decay.tick();
        self.tone.tick();
        self.depth.tick();
        self.delays.begin();
        if moving || self.delays.share() != self.share {
            self.absorb();
        }
        self.modulate();
        self.gain.aim(&last.gain, &self.targets.gain);
        self.pole.aim(&last.pole, &self.targets.pole);
        self.offset.aim(&last.offset, &self.targets.offset);
    }

    /// Reads a block of one line, crossfading if its delay is changing.
    #[inline]
    fn fetch(
        &self,
        line: usize,
        delay: impl Fn(&Delays) -> usize,
        fade: Option<&Block>,
        out: &mut [f32],
    ) {
        self.memory.read(line, delay(&self.delays.to), out);
        if let Some(fade) = fade {
            let mut old = [0.0; CONTROL_INTERVAL];
            let old = &mut old[..out.len()];
            self.memory.read(line, delay(&self.delays.from), old);
            crossfade(old, out, fade);
        }
    }

    /// Filters and pre-delays the input, then spreads it over the lines and
    /// smears it into a dense burst.
    fn diffuse(&mut self, input: [&[f32]; 2], fade: Option<&Block>, out: &mut [Block; LINES]) {
        let len = input[0].len();
        for (channel, input) in input.into_iter().enumerate() {
            let mut block = [0.0; CONTROL_INTERVAL];
            let block = &mut block[..len];
            let [low_cut, high_cut] = &mut self.input[channel];
            for (y, x) in block.iter_mut().zip(input) {
                *y = high_cut.tick(&self.high_cut, low_cut.tick(&self.low_cut, *x));
            }
            let line = self.layout.pre[channel];
            self.memory.write(line, block);
            self.fetch(line, |delays| delays.pre, fade, block);
            for (out, sign) in out.iter_mut().zip(&SIGNS[channel]) {
                for (y, x) in out.iter_mut().zip(&*block) {
                    *y += sign * INPUT_GAIN * x;
                }
            }
        }
        for stage in 0..STAGES {
            for (i, block) in out.iter_mut().enumerate() {
                let line = self.layout.stages[stage][i];
                self.memory.write(line, &block[..len]);
                self.fetch(
                    line,
                    |delays| delays.stages[stage][i],
                    fade,
                    &mut block[..len],
                );
            }
            hadamard(out, len);
        }
    }

    /// Reads a block from the modulated end of a loop line.
    #[inline]
    fn tail(&self, line: usize, delay: usize, offsets: &[f32], out: &mut [f32]) {
        let mut start = 0;
        while start < out.len() {
            // Offsets move slowly in one direction, so nearly always all of
            // them share their whole part.
            let whole = split(offsets[start]).0;
            let rest = &offsets[start..];
            let len = if split(rest[rest.len() - 1]).0 == whole {
                rest.len()
            } else {
                rest.iter()
                    .position(|offset| split(*offset).0 != whole)
                    .unwrap_or(rest.len())
            };
            let mut cells = [0.0; CONTROL_INTERVAL + 3];
            let cells = &mut cells[..len + 3];
            let oldest = delay.saturating_add_signed(whole + 2);
            self.memory.read(line, oldest.saturating_sub(start), cells);
            let points = cells.windows(4).zip(&rest[..len]);
            for (y, (cells, offset)) in out[start..start + len].iter_mut().zip(points) {
                let w = lagrange(offset - whole as f32);
                *y = w[0] * cells[0] + w[1] * cells[1] + w[2] * cells[2] + w[3] * cells[3];
            }
            start += len;
        }
    }

    /// Advances the loop by one block, replacing the input with the wet
    /// signal.
    fn advance(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = left.len();
        let mut fade = [1.0; CONTROL_INTERVAL];
        let fade = if self.delays.is_fading() {
            fade[..len].fill_with(|| self.delays.tick());
            Some(&fade)
        } else {
            None
        };

        let mut lines = [[0.0; CONTROL_INTERVAL]; LINES];
        for (i, block) in lines.iter_mut().enumerate() {
            let mut offsets = [0.0; CONTROL_INTERVAL];
            offsets[..len].fill_with(|| self.offset.next(i));
            let (offsets, block) = (&offsets[..len], &mut block[..len]);
            let line = self.layout.lines[i];
            self.tail(line, self.delays.to.lines[i], offsets, block);
            if let Some(fade) = fade {
                let mut old = [0.0; CONTROL_INTERVAL];
                let old = &mut old[..len];
                self.tail(line, self.delays.from.lines[i], offsets, old);
                crossfade(old, block, fade);
            }
        }
        for n in 0..len {
            for (i, block) in lines.iter_mut().enumerate() {
                let y = self.gain.next(i) * block[n] + self.pole.next(i) * self.absorption[i];
                self.absorption[i] = flush(y);
                block[n] = self.absorption[i];
            }
        }
        hadamard(&mut lines, len);

        let mut onset = [[0.0; CONTROL_INTERVAL]; LINES];
        self.diffuse([left, right], fade, &mut onset);
        left.fill(0.0);
        right.fill(0.0);
        for (i, (block, onset)) in lines.iter_mut().zip(&onset).enumerate() {
            for (n, (x, onset)) in block[..len].iter_mut().zip(onset).enumerate() {
                let wet = *x + ONSET * onset;
                left[n] += SIGNS[0][i] * wet;
                right[n] += SIGNS[1][i] * wet;
                *x = flush(*x + onset);
            }
            self.memory.write(self.layout.lines[i], &block[..len]);
        }
        self.memory.advance(len);
    }
}

impl Effect for Reverb {
    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            0 => self.decay.set(value.ln()),
            1 | 2 => {
                let setting = if index == 1 {
                    &mut self.size
                } else {
                    &mut self.pre_ms
                };
                if *setting != value {
                    *setting = value;
                    self.delays
                        .set(Delays::new(self.size, self.pre_ms, self.rate));
                }
            }
            3 => self.tone.set(value.ln()),
            4 => self.depth.set(value / 100.0),
            5 => self.width.set(value / 100.0),
            6 => self.mix.set(value),
            _ => {}
        }
    }

    fn reset(&mut self) {
        self.memory.clear();
        self.delays.snap();
        self.decay.snap();
        self.tone.snap();
        self.depth.snap();
        self.width.snap();
        self.mix.snap();
        self.absorb();
        self.level.snap();
        self.input = Default::default();
        self.absorption = Lanes::default();
        self.phase = std::array::from_fn(|i| (i as f32 * 0.618_034).fract());
        self.modulate();
        self.until_update = 0;
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = left.len().min(right.len());
        let (mut left, mut right) = (&mut left[..len], &mut right[..len]);
        while !left.is_empty() {
            if self.until_update == 0 {
                self.until_update = CONTROL_INTERVAL;
                self.control();
            }
            let len = left.len().min(self.until_update);
            self.until_update -= len;
            let (l, r);
            (l, left) = left.split_at_mut(len);
            (r, right) = right.split_at_mut(len);

            let mut wet = [[0.0; CONTROL_INTERVAL]; 2];
            let [wet_l, wet_r] = &mut wet;
            let (wet_l, wet_r) = (&mut wet_l[..len], &mut wet_r[..len]);
            wet_l.copy_from_slice(l);
            wet_r.copy_from_slice(r);
            self.advance(wet_l, wet_r);
            for ((l, r), (wet_l, wet_r)) in l.iter_mut().zip(r).zip(wet_l.iter().zip(wet_r)) {
                let (dry, wet) = self.mix.tick();
                let wet = wet * self.level.tick();
                let wider = 0.5 * (wet_l - *wet_r) * (self.width.tick() - 1.0);
                *l = dry * *l + wet * (wet_l + wider);
                *r = dry * *r + wet * (*wet_r - wider);
            }
        }
    }
}

/// Moves `new` towards `old` where `fade` is below one.
fn crossfade(old: &[f32], new: &mut [f32], fade: &Block) {
    for ((new, old), fade) in new.iter_mut().zip(old).zip(fade) {
        *new = old + (*new - old) * fade;
    }
}

/// Energy-preserving mix of all lines: a fast Walsh-Hadamard transform.
fn hadamard(lines: &mut [Block; LINES], len: usize) {
    let mut half = LINES / 2;
    while half > 0 {
        for group in lines.chunks_exact_mut(2 * half) {
            let (upper, lower) = group.split_at_mut(half);
            for (a, b) in upper.iter_mut().zip(lower) {
                for (a, b) in a[..len].iter_mut().zip(&mut b[..len]) {
                    (*a, *b) = (FRAC_1_SQRT_2 * (*a + *b), FRAC_1_SQRT_2 * (*a - *b));
                }
            }
        }
        half /= 2;
    }
}
