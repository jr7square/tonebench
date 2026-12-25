//! The core of every algorithmic reverb. See `rooms.rs` for their voices.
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
//! - The octave in the loop of a shimmer is a pair of overlapping grains, as in
//!   U. Zölzer (ed.), "DAFX", 2nd ed., 2011, section 6.4. The reverb smears
//!   what is left of their edges.
//!
//! Slow, independent modulation of every line keeps the few modes of small
//! sizes and long decays from ringing.

use std::f32::consts::{FRAC_1_SQRT_2, PI, TAU};

use super::{
    Duck, Mix, Swap, flush,
    memory::{Memory, lagrange, split},
};
use crate::{Coefficients, Effect, ParamSpec, Ramp, Svf};

const LINES: usize = 16;
const STAGES: usize = 3;
/// Samples between coefficient and modulation updates, interpolated between.
/// Also the longest block processed at once, so it must stay well below the
/// shortest loop delay.
const CONTROL_INTERVAL: usize = 32;

pub(super) type Lanes = [f32; LINES];
type Block = [f32; CONTROL_INTERVAL];

/// Spreads the two inputs over sixteen lines without changing their energy.
const INPUT_GAIN: f32 = 0.25 * FRAC_1_SQRT_2;
const SMALLEST: f32 = 0.28;
pub(super) const MAX_PRE_DELAY_MS: f32 = 250.0;
/// Share of the modulation that always remains. Too slight to hear as
/// movement, it keeps static modes from ringing.
const LEAST_MODULATION: f32 = 0.12;
/// Input rolled off below this, to keep long tails from turning to mud, unless
/// there is a control for it.
const LOW_CUT_HZ: f32 = 110.0;
/// Length of a grain of the pitch shifter.
const GRAIN_MS: f32 = 85.0;
/// What the pitch shifter hears is rolled off above this.
const SHIFTED_HZ: f32 = 5000.0;
/// Share of the reverb that returns an octave or a fifth higher at full level.
/// The power of both together stays below one, so the loop always dies away.
const SHIFTED: f32 = 0.66;
/// Early reflections for each ear.
pub(super) const REFLECTIONS: usize = 9;

/// What sets one reverb apart from another.
///
/// A parameter that a reverb doesn't have keeps the value that is right for the
/// plain one: no reflections, shimmer or ducking, and moderate modulation.
pub(super) struct Voice {
    pub(super) params: &'static [ParamSpec],
    /// Loop delays at full size.
    pub(super) line_ms: Lanes,
    /// Longest delay of each diffusion stage at full size.
    pub(super) stage_ms: [f32; STAGES],
    /// Level of the diffused input relative to the loop, set so that the onset
    /// joins the tail without a bump.
    pub(super) onset: f32,
    pub(super) modulation_ms: f32,
    /// Time at full size and level of the first reflections at each ear. Odd
    /// ones come from the opposite side.
    pub(super) early: [[(f32, f32); REFLECTIONS]; 2],
    /// Overall level of the wet signal.
    pub(super) gain: f32,
}

/// For reverbs without separate reflections.
pub(super) const NO_REFLECTIONS: [[(f32, f32); REFLECTIONS]; 2] = [[(0.0, 0.0); REFLECTIONS]; 2];

impl Voice {
    fn default(&self, id: &str, otherwise: f32) -> f32 {
        let spec = self.params.iter().find(|spec| spec.id == id);
        spec.map_or(otherwise, |spec| spec.default)
    }

    fn has(&self, id: &str) -> bool {
        self.params.iter().any(|spec| spec.id == id)
    }
}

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

/// A delay in samples for everything held in the memory.
#[derive(Clone, Copy, Debug)]
struct Delays {
    pre: usize,
    stages: [[usize; LINES]; STAGES],
    lines: [usize; LINES],
    /// From the input of the pre-delay.
    early: [[usize; REFLECTIONS]; 2],
}

impl Delays {
    fn new(voice: &Voice, size: f32, pre_ms: f32, rate: f32) -> Self {
        let scale = (SMALLEST + (1.0 - SMALLEST) * size / 100.0) * rate / 1000.0;
        let pre = (pre_ms * rate / 1000.0).round() as usize;
        Self {
            pre,
            stages: std::array::from_fn(|stage| {
                std::array::from_fn(|i| {
                    // One delay in each sixteenth of the range, in shuffled
                    // order and at an irregular place within it.
                    let slot = (i * 5 + stage * 7) % LINES;
                    let place = ((i + stage * LINES + 1) as f32 * 0.618_034).fract();
                    let share = (slot as f32 + place) / LINES as f32;
                    (voice.stage_ms[stage] * share * scale).round() as usize
                })
            }),
            lines: voice.line_ms.map(|ms| (ms * scale).round() as usize),
            early: (voice.early).map(|ear| ear.map(|(ms, _)| pre + (ms * scale).round() as usize)),
        }
    }
}

/// Where each delay line starts in the memory.
#[derive(Debug)]
struct Layout {
    pre: [usize; 2],
    stages: [[usize; LINES]; STAGES],
    lines: [usize; LINES],
    /// What the pitch shifter hears.
    shifted: [usize; 2],
    len: usize,
}

impl Layout {
    fn new(voice: &Voice, rate: f32) -> Self {
        let longest = Delays::new(voice, 100.0, MAX_PRE_DELAY_MS, rate);
        let last = longest.early.as_flattened().iter().max();
        let pre = longest.pre.max(last.copied().unwrap_or(0));
        let grain = if voice.has("octave") { grain(rate) } else { 0 };
        let margin = (voice.modulation_ms * rate / 1000.0) as usize + 4 + CONTROL_INTERVAL;
        let mut len = 0;
        let mut place = |delay: usize| {
            let start = len;
            len += delay + margin;
            start
        };
        Self {
            pre: [pre; 2].map(&mut place),
            stages: longest.stages.map(|stage| stage.map(&mut place)),
            lines: longest.lines.map(&mut place),
            // Up to two samples of delay pass per sample.
            shifted: [grain + CONTROL_INTERVAL; 2].map(&mut place),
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

pub(super) struct Reverb {
    voice: &'static Voice,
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
    early: Ramp,
    /// Of the octave and the fifth.
    shimmer: [Ramp; 2],
    /// Brings the wet signal to the level of the input for the pitch shifter.
    even: Ramp,
    /// Samples into the current grain.
    grain: usize,
    shifted: Coefficients,
    shifted_filters: [Svf; 2],
    duck: Duck,
    /// Natural logarithm, like `decay`.
    low_hz: Ramp,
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
    pub(super) fn new(voice: &'static Voice, rate: f32) -> Self {
        let ticks = (rate * 0.05) as u32;
        let control_ticks = ticks / CONTROL_INTERVAL as u32;
        let layout = Layout::new(voice, rate);
        let size = voice.default("size", 60.0);
        let pre_ms = voice.default("pre_delay", 0.0);
        let part = |id: &str| voice.default(id, 0.0) / 100.0;
        let mut reverb = Self {
            voice,
            rate,
            memory: Memory::new(layout.len),
            layout,
            size,
            pre_ms,
            // Whole intervals, so that a block is either all fade or none.
            delays: Swap::new(
                Delays::new(voice, size, pre_ms, rate),
                ((rate * 0.08) as u32).next_multiple_of(CONTROL_INTERVAL as u32),
            ),
            share: 1.0,
            decay: Ramp::new(voice.default("decay", 2.0).ln(), control_ticks),
            tone: Ramp::new(voice.default("tone", 4500.0).ln(), control_ticks),
            depth: Ramp::new(voice.default("modulation", 35.0) / 100.0, control_ticks),
            width: Ramp::new(voice.default("width", 100.0) / 100.0, ticks),
            mix: Mix::new(voice.default("mix", 25.0), ticks),
            level: Ramp::new(1.0, ticks),
            early: Ramp::new(voice.default("early", 100.0) / 100.0, ticks),
            shimmer: ["octave", "fifth"].map(|id| Ramp::new(SHIFTED * part(id), ticks)),
            even: Ramp::new(1.0, ticks),
            grain: 0,
            shifted: Coefficients::low_pass(SHIFTED_HZ, 0.707, rate),
            shifted_filters: Default::default(),
            duck: Duck::new(voice.default("duck", 0.0), rate),
            low_hz: Ramp::new(voice.default("low_cut", LOW_CUT_HZ).ln(), control_ticks),
            low_cut: Coefficients::default(),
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
        self.level
            .set(self.voice.gain * (1.0 - mean).powf(0.35) as f32);
        self.even.set((1.0 - mean).sqrt() as f32);
    }

    fn modulate(&mut self) {
        let depth = LEAST_MODULATION + (1.0 - LEAST_MODULATION) * self.depth.value();
        let depth = depth * self.voice.modulation_ms * self.rate / 1000.0;
        let seconds = CONTROL_INTERVAL as f32 / self.rate;
        for (i, phase) in self.phase.iter_mut().enumerate() {
            let hz = 0.31 + 0.053 * ((i * 7) % LINES) as f32;
            *phase = (*phase + hz * seconds).fract();
            self.targets.offset[i] = depth * (*phase * TAU).sin();
        }
    }

    fn cut_lows(&mut self) {
        let hz = self.low_hz.value().exp();
        self.low_cut = Coefficients::high_pass(hz, 0.707, self.rate);
    }

    fn control(&mut self) {
        let last = self.targets;
        if !self.low_hz.is_settled() {
            self.low_hz.tick();
            self.cut_lows();
        }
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

    /// Adds the first reflections, which the ear takes for the walls.
    fn reflect(&mut self, fade: Option<&Block>, out: [&mut [f32]; 2]) {
        let len = out[0].len();
        let mut level = [0.0; CONTROL_INTERVAL];
        level[..len].fill_with(|| self.early.tick());
        for (ear, out) in out.into_iter().enumerate() {
            for (i, (_, gain)) in self.voice.early[ear].iter().enumerate() {
                if *gain == 0.0 {
                    continue;
                }
                let mut block = [0.0; CONTROL_INTERVAL];
                let line = self.layout.pre[(ear + i) % 2];
                self.fetch(line, |d| d.early[ear][i], fade, &mut block[..len]);
                for ((y, x), level) in out.iter_mut().zip(&block).zip(&level) {
                    *y += level * gain * x;
                }
            }
        }
    }

    /// Adds what the reverb sounded like a moment ago, an octave and a fifth
    /// higher, to its input.
    fn shimmer(&mut self, input: [&mut [f32]; 2]) {
        let [left, right] = input;
        let len = grain(self.rate);
        for (n, (l, r)) in left.iter_mut().zip(right).enumerate() {
            let gains = [self.shimmer[0].tick(), self.shimmer[1].tick()];
            self.grain = (self.grain + 1) % len;
            for half in 0..2 {
                let age = (self.grain + half * len / 2) % len;
                let window = (PI * age as f32 / len as f32).sin().powi(2);
                // A head that is this much faster than the sound catches up.
                for (gain, faster) in gains.into_iter().zip([1.0, 0.5]) {
                    if gain == 0.0 {
                        continue;
                    }
                    let behind = (len - age) as f32 * faster;
                    let (whole, fraction) = split(behind);
                    let oldest = whole as usize + 2 + 2 * CONTROL_INTERVAL - n;
                    let weights = lagrange(fraction);
                    for (channel, x) in [&mut *l, &mut *r].into_iter().enumerate() {
                        let mut cells = [0.0; 4];
                        self.memory
                            .read(self.layout.shifted[channel], oldest, &mut cells);
                        let y: f32 = cells.iter().zip(weights).map(|(x, w)| x * w).sum();
                        *x += gain * window * y;
                    }
                }
            }
        }
    }

    /// Lets the pitch shifter hear the wet signal.
    fn listen(&mut self, wet: [&[f32]; 2]) {
        let len = wet[0].len();
        let mut even = [0.0; CONTROL_INTERVAL];
        even[..len].fill_with(|| self.even.tick());
        for (channel, wet) in wet.into_iter().enumerate() {
            let mut block = [0.0; CONTROL_INTERVAL];
            for ((y, x), even) in block.iter_mut().zip(wet).zip(&even) {
                *y = flush(self.shifted_filters[channel].tick(&self.shifted, x * even));
            }
            self.memory
                .write(self.layout.shifted[channel], &block[..len]);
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

        let shimmers = self.voice.has("octave");
        if shimmers {
            self.shimmer([&mut *left, &mut *right]);
        }
        let mut onset = [[0.0; CONTROL_INTERVAL]; LINES];
        self.diffuse([left, right], fade, &mut onset);
        left.fill(0.0);
        right.fill(0.0);
        for (i, (block, onset)) in lines.iter_mut().zip(&onset).enumerate() {
            for (n, (x, onset)) in block[..len].iter_mut().zip(onset).enumerate() {
                let wet = *x + self.voice.onset * onset;
                left[n] += SIGNS[0][i] * wet;
                right[n] += SIGNS[1][i] * wet;
                *x = flush(*x + onset);
            }
            self.memory.write(self.layout.lines[i], &block[..len]);
        }
        if shimmers {
            self.listen([&*left, &*right]);
        }
        self.reflect(fade, [left, right]);
        self.memory.advance(len);
    }
}

impl Effect for Reverb {
    fn set_param(&mut self, index: usize, value: f32) {
        let Some(spec) = self.voice.params.get(index) else {
            return;
        };
        match spec.id {
            "decay" => self.decay.set(value.ln()),
            "size" | "pre_delay" => {
                let setting = if spec.id == "size" {
                    &mut self.size
                } else {
                    &mut self.pre_ms
                };
                if *setting != value {
                    *setting = value;
                    self.delays
                        .set(Delays::new(self.voice, self.size, self.pre_ms, self.rate));
                }
            }
            "tone" => self.tone.set(value.ln()),
            "low_cut" => self.low_hz.set(value.ln()),
            "modulation" => self.depth.set(value / 100.0),
            "width" => self.width.set(value / 100.0),
            "early" => self.early.set(value / 100.0),
            "octave" => self.shimmer[0].set(SHIFTED * value / 100.0),
            "fifth" => self.shimmer[1].set(SHIFTED * value / 100.0),
            "duck" => self.duck.set(value),
            "mix" => self.mix.set(value),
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
        self.even.snap();
        self.early.snap();
        self.shimmer.iter_mut().for_each(Ramp::snap);
        self.grain = 0;
        self.shifted_filters = Default::default();
        self.duck.reset();
        self.low_hz.snap();
        self.cut_lows();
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
                let wet = wet * self.level.tick() * self.duck.tick(*l, *r);
                let wider = 0.5 * (wet_l - *wet_r) * (self.width.tick() - 1.0);
                *l = dry * *l + wet * (wet_l + wider);
                *r = dry * *r + wet * (*wet_r - wider);
            }
        }
    }
}

/// Samples in a grain of the pitch shifter. Even, so that halves overlap exactly.
fn grain(rate: f32) -> usize {
    (GRAIN_MS * rate / 2000.0) as usize * 2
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
