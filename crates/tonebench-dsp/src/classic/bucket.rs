//! Bucket-brigade delay for the choruses and flangers, tick by tick.
//!
//! A bucket brigade is a row of capacitors that hand their charge on at every
//! tick of a clock. It takes samples, but the clock that takes them is far from
//! that of the computer and sweeps all the time. The filters before and after
//! it therefore stay in continuous time here: their response is a sum of
//! exponentials, which can be calculated exactly at the moment of every tick.
//! That is the approach of M. Holters and J. D. Parker, "A Combined Model for a
//! Bucket Brigade Device and its Input and Output Filters", DAFx-18. Aliasing
//! around the clock then happens as in the original, and none is added.
//!
//! The echoes have another model, without a clock: `medium.rs` moves the signal
//! and `compander.rs` bends it. Their clocks are so slow that they would fold the
//! chips' own distortion down between the notes, 37 dB below them, which the
//! echoes leave out on purpose. Here the clock is fast enough to be clean, and
//! where it is not, that is part of the sound.
//!
//! Left out are the clock's own whine, noise, and the slight loss of treble
//! from charge left behind in every bucket.

use std::array::from_fn;

/// Left and right.
type Pair = [f64; 2];

/// Frames between changes of the clock.
pub(super) const INTERVAL: u32 = 16;

/// Exponentials in a filter, where a complex pair counts as one.
const TERMS: usize = 4;

/// Frames that the brigade adds to the delay of its buckets: one for the three
/// taps that make up for the treble lost between the host's samples.
const LATENCY: f64 = 1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Complex {
    re: f64,
    im: f64,
}

impl Complex {
    const ONE: Self = Self { re: 1.0, im: 0.0 };

    fn plus(self, other: Self) -> Self {
        Self {
            re: self.re + other.re,
            im: self.im + other.im,
        }
    }

    fn times(self, other: Self) -> Self {
        Self {
            re: self.re * other.re - self.im * other.im,
            im: self.re * other.im + self.im * other.re,
        }
    }

    fn scaled(self, by: f64) -> Self {
        Self {
            re: self.re * by,
            im: self.im * by,
        }
    }

    fn inverse(self) -> Self {
        let size = self.re * self.re + self.im * self.im;
        Self {
            re: self.re / size,
            im: -self.im / size,
        }
    }

    fn exp(self) -> Self {
        let (sin, cos) = self.im.sin_cos();
        Self { re: cos, im: sin }.scaled(self.re.exp())
    }
}

/// One resistor-capacitor corner at the host's rate, for the slow parts of the
/// circuit around the brigade.
#[derive(Clone, Copy, Debug)]
pub(super) struct Corner {
    b: [f64; 2],
    a: f64,
    state: Pair,
}

impl Corner {
    /// (n0 + n1 s) / (d0 + d1 s), by the trapezoidal rule.
    pub(super) fn new([n0, n1]: [f64; 2], [d0, d1]: [f64; 2], rate: f32) -> Self {
        let k = 2.0 * f64::from(rate);
        let scale = 1.0 / (d0 + d1 * k);
        Self {
            b: [(n0 + n1 * k) * scale, (n0 - n1 * k) * scale],
            a: (d0 - d1 * k) * scale,
            state: [0.0; 2],
        }
    }

    /// High-pass of a capacitor into a resistor, given their product.
    pub(super) fn high_pass(seconds: f64, rate: f32) -> Self {
        Self::new([0.0, seconds], [1.0, seconds], rate)
    }

    #[inline(always)]
    pub(super) fn tick(&mut self, x: Pair) -> Pair {
        const TINY: f64 = 1e-15;
        let y = from_fn(|i| self.b[0] * x[i] + self.state[i]);
        self.state = from_fn(|i| (self.b[1] * x[i] - self.a * y[i] + TINY) - TINY);
        y
    }

    pub(super) fn reset(&mut self) {
        self.state = [0.0; 2];
    }
}

/// Triangle between -1 and 1 for a position in the cycle, rising from its
/// lowest point.
pub(super) fn triangle(position: f64) -> f64 {
    1.0 - 4.0 * (position.fract() - 0.5).abs()
}

/// Coefficients of rising powers of s.
type Polynomial = Vec<f64>;

fn add(a: &[f64], b: &[f64], times: f64) -> Polynomial {
    let at = |p: &[f64], i: usize| p.get(i).copied().unwrap_or(0.0);
    (0..a.len().max(b.len()))
        .map(|i| at(a, i) + times * at(b, i))
        .collect()
}

fn multiply(a: &[f64], b: &[f64]) -> Polynomial {
    let mut product = vec![0.0; a.len() + b.len() - 1];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            product[i + j] += x * y;
        }
    }
    product
}

fn evaluate(polynomial: &[f64], s: Complex) -> Complex {
    let mut sum = Complex::default();
    for c in polynomial.iter().rev() {
        sum = sum.times(s).plus(Complex { re: *c, im: 0.0 });
    }
    sum
}

/// All roots at once, after Durand and Kerner. They must differ.
fn roots(polynomial: &[f64]) -> Vec<Complex> {
    let order = polynomial.len() - 1;
    let lead = polynomial[order];
    // Their geometric mean, which gives the search its scale.
    let size = (polynomial[0] / lead).abs().powf(1.0 / order as f64);
    let start = Complex { re: 0.4, im: 0.9 };
    let mut found = Vec::new();
    let mut power = Complex::ONE;
    for _ in 0..order {
        found.push(power.scaled(size));
        power = power.times(start);
    }
    for _ in 0..200 {
        for i in 0..order {
            let mut others = Complex { re: lead, im: 0.0 };
            for (j, other) in found.iter().enumerate() {
                if i != j {
                    others = others.times(found[i].plus(other.scaled(-1.0)));
                }
            }
            let step = evaluate(polynomial, found[i]).times(others.inverse());
            found[i] = found[i].plus(step.scaled(-1.0));
        }
    }
    found
}

/// A filter of capacitors and resistors as numerator over denominator.
#[derive(Clone, Debug)]
pub(super) struct Response {
    numerator: Polynomial,
    denominator: Polynomial,
}

/// A part of a chain that ends in an amplifier with a gain of one.
#[derive(Clone, Copy, Debug)]
pub(super) enum Link {
    /// A resistor in the signal's way.
    Series(f64),
    /// A resistor and a capacitor side by side in the signal's way.
    Bridged(f64, f64),
    /// A capacitor in the signal's way.
    Coupling(f64),
    /// A resistor to ground.
    Load(f64),
    /// A capacitor to ground.
    Ground(f64),
    /// A capacitor to the amplifier's output.
    Output(f64),
}

impl Response {
    /// The filter made by the `links` in the order the signal meets them.
    pub(super) fn chain(links: &[Link]) -> Self {
        // Backwards from the amplifier, whose input and output are at one volt
        // times `one`.
        let (mut volts, mut current, mut one) = (vec![1.0], vec![0.0], vec![1.0]);
        for link in links.iter().rev() {
            match *link {
                Link::Series(ohms) => volts = add(&volts, &current, ohms),
                Link::Coupling(farads) => {
                    let across = [0.0, farads];
                    volts = add(&multiply(&volts, &across), &current, 1.0);
                    current = multiply(&current, &across);
                    one = multiply(&one, &across);
                }
                Link::Bridged(ohms, farads) => {
                    let lag = [1.0, ohms * farads];
                    volts = add(&multiply(&volts, &lag), &current, ohms);
                    current = multiply(&current, &lag);
                    one = multiply(&one, &lag);
                }
                Link::Load(ohms) => current = add(&current, &volts, 1.0 / ohms),
                Link::Ground(farads) => {
                    current = add(&current, &multiply(&volts, &[0.0, farads]), 1.0);
                }
                Link::Output(farads) => {
                    let across = add(&volts, &one, -1.0);
                    current = add(&current, &multiply(&across, &[0.0, farads]), 1.0);
                }
            }
        }
        Self {
            numerator: one,
            denominator: volts,
        }
    }

    /// Four-pole Butterworth low-pass, to keep the staircase's edges from
    /// folding down at the host's rate where the original lets them out.
    pub(super) fn guard(hz: f64) -> Self {
        let t = 1.0 / (std::f64::consts::TAU * hz);
        let section = |damping: f64| vec![1.0, damping * t, t * t];
        Self {
            numerator: vec![1.0],
            denominator: multiply(&section(0.765_367), &section(1.847_759)),
        }
    }

    pub(super) fn then(&self, next: &Self) -> Self {
        Self {
            numerator: multiply(&self.numerator, &next.numerator),
            denominator: multiply(&self.denominator, &next.denominator),
        }
    }

    /// Delay in seconds of what is far below a low-pass filter's corner.
    #[cfg(test)]
    fn delay(&self) -> f64 {
        let slope = |p: &[f64]| p.get(1).copied().unwrap_or(0.0) / p[0];
        slope(&self.denominator) - slope(&self.numerator)
    }

    /// Size at one frequency.
    #[cfg(test)]
    fn gain(&self, hz: f64) -> f64 {
        let at = |p: &[f64]| {
            let value = evaluate(
                p,
                Complex {
                    re: 0.0,
                    im: std::f64::consts::TAU * hz,
                },
            );
            value.re.hypot(value.im)
        };
        at(&self.numerator) / at(&self.denominator)
    }
}

/// A [`Response`] as a sum of exponentials, with time in host samples.
#[derive(Clone, Copy, Debug)]
struct Terms {
    poles: [Complex; TERMS],
    residues: [Complex; TERMS],
}

impl Terms {
    fn new(response: &Response, rate: f64) -> Self {
        let trimmed: Vec<f64> = {
            let end = response.denominator.iter().rposition(|c| *c != 0.0);
            response.denominator[..=end.unwrap_or(0)].to_vec()
        };
        let slope: Vec<f64> = trimmed
            .iter()
            .enumerate()
            .skip(1)
            .map(|(i, c)| c * i as f64)
            .collect();
        let mut poles = [Complex { re: -1.0, im: 0.0 }; TERMS];
        let mut residues = [Complex::default(); TERMS];
        let mut count = 0;
        for pole in roots(&trimmed) {
            let real = pole.im.abs() < 1e-6 * pole.re.abs();
            // Of a pair only the upper one, twice.
            if !real && pole.im < 0.0 {
                continue;
            }
            let above = evaluate(&response.numerator, pole);
            let residue = above.times(evaluate(&slope, pole).inverse());
            poles[count] = pole.scaled(1.0 / rate);
            residues[count] = residue.scaled(if real { 1.0 } else { 2.0 } / rate);
            count += 1;
        }
        Self { poles, residues }
    }

    /// Residue over pole.
    fn steps(&self) -> [Complex; TERMS] {
        from_fn(|k| self.residues[k].times(self.poles[k].inverse()))
    }

    /// Every exponential after so many samples.
    fn after(&self, time: f64) -> [Complex; TERMS] {
        self.poles.map(|p| p.scaled(time).exp())
    }
}

/// Complex numbers for each term and channel, with real and imaginary parts
/// apart so that the compiler can use SIMD.
#[derive(Clone, Copy, Debug, Default)]
struct Bank {
    re: [Pair; TERMS],
    im: [Pair; TERMS],
}

impl Bank {
    #[inline(always)]
    fn turn(&mut self, by: &[Complex; TERMS]) {
        for k in 0..TERMS {
            let (re, im) = (self.re[k], self.im[k]);
            self.re[k] = from_fn(|i| re[i] * by[k].re - im[i] * by[k].im);
            self.im[k] = from_fn(|i| re[i] * by[k].im + im[i] * by[k].re);
        }
    }

    #[inline(always)]
    fn add(&mut self, what: &[Complex; TERMS], times: Pair) {
        for k in 0..TERMS {
            self.re[k] = from_fn(|i| self.re[k][i] + what[k].re * times[i]);
            self.im[k] = from_fn(|i| self.im[k][i] + what[k].im * times[i]);
        }
    }

    /// Real part of the sum of all terms, each multiplied by `by`.
    #[inline(always)]
    fn sum(&self, by: &[Complex; TERMS]) -> Pair {
        let mut sum = [0.0; 2];
        for k in 0..TERMS {
            sum = from_fn(|i| sum[i] + self.re[k][i] * by[k].re - self.im[k][i] * by[k].im);
        }
        sum
    }
}

/// How the input filter's terms take in the host's samples, joined by straight
/// lines.
#[derive(Clone, Copy, Debug)]
struct Entry {
    terms: Terms,
    /// Residue over pole, and over its square.
    over: [Complex; TERMS],
    over_square: [Complex; TERMS],
    /// Real parts of their sums.
    level: f64,
    slope: f64,
    /// One sample's decay, and its inverse.
    decay: [Complex; TERMS],
    growth: [Complex; TERMS],
}

impl Entry {
    fn new(terms: Terms) -> Self {
        let over = terms.steps();
        let over_square: [Complex; TERMS] = from_fn(|k| over[k].times(terms.poles[k].inverse()));
        Self {
            level: over.iter().map(|c| c.re).sum(),
            slope: over_square.iter().map(|c| c.re).sum(),
            decay: terms.after(1.0),
            growth: terms.after(-1.0),
            terms,
            over,
            over_square,
        }
    }
}

/// The delay line with its filters, left and right on one clock.
#[derive(Clone, Debug)]
pub(super) struct Brigade {
    rate: f64,
    entry: Entry,
    exit: Terms,
    exit_step: [Complex; TERMS],
    exit_decay: [Complex; TERMS],
    /// The output filter's gain for a steady voltage.
    exit_level: f64,
    /// Fastest clock period in samples that the model follows.
    shortest: f64,

    /// One pair for every two stages.
    buckets: Box<[[f32; 2]]>,
    /// The next bucket to be emptied, and the next to be filled.
    first: usize,
    last: usize,
    /// Sag of the transfer at high levels.
    limit: f64,

    /// Clock period in host samples.
    period: f64,
    /// Time from the current host sample to the next tick.
    until_tick: f64,
    until_sync: u32,
    /// Decay over one clock period, forwards for the input filter and
    /// backwards for the output filter.
    entry_tick: [Complex; TERMS],
    exit_tick: [Complex; TERMS],
    /// Decay from the host sample to the next tick, and from it to the
    /// following host sample.
    to_tick: [Complex; TERMS],
    from_tick: [Complex; TERMS],

    before: [Pair; 2],
    line: Pair,
    entry_state: Bank,
    exit_state: Bank,
    held: Pair,
}

impl Brigade {
    /// `limit` is the voltage at which the transfer has lost 3 dB.
    pub(super) fn new(
        stages: usize,
        input: &Response,
        output: &Response,
        limit: f64,
        rate: f32,
    ) -> Self {
        let rate = f64::from(rate);
        let exit = Terms::new(output, rate);
        let exit_step = exit.steps();
        let mut brigade = Self {
            rate,
            entry: Entry::new(Terms::new(input, rate)),
            exit_step,
            exit_decay: exit.after(1.0),
            exit_level: -exit_step.iter().map(|c| c.re).sum::<f64>(),
            exit,
            // A 1 MHz clock, more than any of the parts can take.
            shortest: rate / 1e6,
            buckets: vec![[0.0; 2]; stages / 2].into(),
            first: 0,
            last: 0,
            limit: 1.0 / (limit * limit),
            period: 1.0,
            until_tick: 0.5,
            until_sync: 0,
            entry_tick: [Complex::default(); TERMS],
            exit_tick: [Complex::default(); TERMS],
            to_tick: [Complex::default(); TERMS],
            from_tick: [Complex::default(); TERMS],
            before: [[0.0; 2]; 2],
            line: [0.0; 2],
            entry_state: Bank::default(),
            exit_state: Bank::default(),
            held: [0.0; 2],
        };
        brigade.reset();
        brigade
    }

    pub(super) fn reset(&mut self) {
        self.buckets.fill([0.0; 2]);
        self.first = 0;
        self.last = 0;
        self.period = 1.0;
        self.until_tick = 0.5;
        self.until_sync = 0;
        self.before = [[0.0; 2]; 2];
        self.line = [0.0; 2];
        self.entry_state = Bank::default();
        self.exit_state = Bank::default();
        self.held = [0.0; 2];
    }

    /// Whether [`Self::set_delay`] is due before the next frame, which it is
    /// every [`INTERVAL`] frames.
    #[inline]
    pub(super) fn is_due(&self) -> bool {
        self.until_sync == 0
    }

    /// Sets the time the buckets take, in seconds, for the next [`INTERVAL`]
    /// frames. The delay of the filters comes on top.
    pub(super) fn set_delay(&mut self, seconds: f64) {
        let ticks = self.buckets.len() as f64;
        let new = ((seconds * self.rate - LATENCY) / ticks).max(self.shortest);
        // The part of the period that is left stretches with it.
        self.until_tick *= new / self.period;
        self.period = new;
        self.until_sync = INTERVAL;
        self.entry_tick = self.entry.terms.after(new);
        self.exit_tick = self.exit.after(-new);
        self.to_tick = self.entry.terms.after(self.until_tick);
        self.from_tick = self.exit.after(1.0 - self.until_tick);
    }

    #[inline]
    pub(super) fn tick(&mut self, input: Pair) -> Pair {
        let output = self.output();
        self.input(input);
        output
    }

    /// The filtered output of one frame. [`Self::input`] must follow, and may
    /// depend on it.
    #[inline]
    pub(super) fn output(&mut self) -> Pair {
        self.exit_state.turn(&self.exit_decay);
        let mut time = self.until_tick;
        while time < 1.0 {
            let out = self.buckets[self.first].map(f64::from);
            self.first = self.after(self.first);
            let change = from_fn(|i| out[i] - self.held[i]);
            self.held = out;
            let step = from_fn(|k| self.exit_step[k].times(self.from_tick[k]));
            self.exit_state.add(&step, change);
            for (decay, tick) in self.from_tick.iter_mut().zip(&self.exit_tick) {
                *decay = decay.times(*tick);
            }
            time += self.period;
        }
        for (decay, sample) in self.from_tick.iter_mut().zip(&self.exit_decay) {
            *decay = decay.times(*sample);
        }
        let settle = self.exit_state.sum(&[Complex::ONE; TERMS]);
        from_fn(|i| self.exit_level * self.held[i] + settle[i])
    }

    #[inline]
    pub(super) fn input(&mut self, input: Pair) {
        self.until_sync = self.until_sync.saturating_sub(1);
        // The straight lines between samples lose treble. Up to 10 kHz this
        // makes up for it.
        let [near, far] = self.before;
        let next: Pair = from_fn(|i| near[i] + (2.0 * near[i] - input[i] - far[i]) / 12.0);
        self.before = [input, near];
        let start = self.line;
        let slope: Pair = from_fn(|i| next[i] - start[i]);
        self.line = next;

        // From here on the input filter's terms only decay, and the straight
        // line is added to their sum.
        self.entry_state.add(&self.entry.over, start);
        self.entry_state.add(&self.entry.over_square, slope);
        while self.until_tick < 1.0 {
            let time = self.until_tick;
            let sum = self.entry_state.sum(&self.to_tick);
            let Entry {
                level, slope: s, ..
            } = self.entry;
            self.buckets[self.last] = from_fn(|i| {
                let x = sum[i] - level * (start[i] + slope[i] * time) - s * slope[i];
                (x / (1.0 + x * x * self.limit).sqrt()) as f32
            });
            self.last = self.after(self.last);
            for (decay, tick) in self.to_tick.iter_mut().zip(&self.entry_tick) {
                *decay = decay.times(*tick);
            }
            self.until_tick += self.period;
        }
        self.until_tick -= 1.0;
        for (decay, sample) in self.to_tick.iter_mut().zip(&self.entry.growth) {
            *decay = decay.times(*sample);
        }
        self.entry_state.turn(&self.entry.decay);
        let less = |c: &[Complex; TERMS]| c.map(|c| c.scaled(-1.0));
        self.entry_state.add(&less(&self.entry.over), next);
        self.entry_state.add(&less(&self.entry.over_square), slope);
    }

    #[inline(always)]
    fn after(&self, bucket: usize) -> usize {
        if bucket + 1 == self.buckets.len() {
            0
        } else {
            bucket + 1
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;
    use crate::measure::{alias_level, db, sine, tone_level};

    /// Three poles around 7 kHz, as in most pedals.
    fn filter() -> Response {
        Response::chain(&[
            Link::Series(10e3),
            Link::Ground(3.3e-9),
            Link::Series(10e3),
            Link::Output(8.2e-9),
            Link::Series(10e3),
            Link::Ground(470e-12),
        ])
    }

    fn brigade(rate: f32) -> Brigade {
        Brigade::new(1024, &filter(), &filter(), 1e9, rate)
    }

    fn play(brigade: &mut Brigade, input: &[f32], delay: impl Fn(usize) -> f64) -> Vec<f32> {
        input
            .iter()
            .enumerate()
            .map(|(n, x)| {
                if brigade.is_due() {
                    brigade.set_delay(delay(n));
                }
                brigade.tick([f64::from(*x); 2])[0] as f32
            })
            .collect()
    }

    #[test]
    fn a_ladder_has_the_response_of_its_parts() {
        let simple = Response::chain(&[Link::Series(10e3), Link::Ground(10e-9)]);
        assert!((db(simple.gain(1591.55) as f32) + 3.01).abs() < 0.01);
        let halved = Response::chain(&[Link::Bridged(10e3, 10e-9), Link::Load(10e3)]);
        assert!((halved.gain(1.0) - 0.5).abs() < 1e-4);
        assert!((halved.gain(1e6) - 1.0).abs() < 1e-4);
        // The analysis of the CE-2 puts these filters' poles at 6.6 and 6.9 kHz.
        let corners: Vec<f64> = roots(&filter().denominator)
            .iter()
            .map(|p| p.re.hypot(p.im) / TAU)
            .collect();
        let guard = Response::guard(20e3);
        assert!((db(guard.gain(20e3) as f32) + 3.01).abs() < 0.01);
        assert!(
            corners.iter().all(|c| (6.3e3..7.2e3).contains(c)),
            "{corners:?}"
        );
    }

    #[test]
    fn has_the_response_of_its_filters_at_every_rate() {
        for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            for hz in [100.0, 1_000.0, 3_000.0, 6_000.0, 9_000.0] {
                let input = sine(hz, 0.1, rate, (rate * 0.2) as usize);
                let output = play(&mut brigade(rate), &input, |_| 0.003);
                let ours = db(tone_level(&output, hz, rate) / 0.1);
                // The staircase loses a little treble too.
                let step = std::f64::consts::PI * f64::from(hz) * 0.003 / 512.0;
                let real = db((filter().gain(f64::from(hz)).powi(2) * step.sin() / step) as f32);
                assert!(
                    (ours - real).abs() < 0.25,
                    "{hz} at {rate}: {ours} for {real}"
                );
            }
        }
    }

    #[test]
    fn delays_by_the_set_time_and_that_of_the_filters() {
        for rate in [44_100.0_f32, 192_000.0] {
            for delay in [0.0008, 0.003, 0.012] {
                let hz = 100.0;
                let len = (rate * 0.2) as usize;
                let input = sine(hz, 0.1, rate, len);
                let output = play(&mut brigade(rate), &input, |_| delay);
                let start = len / 2;
                let (mut re, mut im) = (0.0, 0.0);
                for (n, y) in output.iter().enumerate().skip(start) {
                    let (s, c) = (TAU * f64::from(hz) * n as f64 / f64::from(rate)).sin_cos();
                    re += f64::from(*y) * s;
                    im -= f64::from(*y) * c;
                }
                let late = im.atan2(re).rem_euclid(TAU) / (TAU * f64::from(hz));
                let late = late.rem_euclid(0.01);
                let expected = (delay * (1.0 + 0.5 / 512.0) + 2.0 * filter().delay()) % 0.01;
                assert!(
                    (late - expected).abs() < 3e-6,
                    "{late} for {expected} at {rate}"
                );
            }
        }
    }

    /// A clock far above the notes folds nothing down that can be heard.
    #[test]
    fn a_fast_clock_is_clean() {
        let input = sine(1318.5, 0.5, 48_000.0, 60_000);
        let output = play(&mut brigade(48_000.0), &input, |_| 0.003_1);
        let level = alias_level(&output, 1318.5, 48_000.0);
        assert!(level < -80.0, "{level} dB");
    }

    #[test]
    fn a_moving_clock_bends_the_pitch_and_nothing_else() {
        // Shrinking by a hundredth of a second each second raises it by 1 %.
        let rate = 48_000.0;
        let input = sine(1_000.0, 0.5, rate, 48_000);
        let output = play(&mut brigade(rate), &input, |n| {
            0.015 - 0.01 * n as f64 / 48e3
        });
        let output = &output[12_000..];
        let bent = db(tone_level(output, 1_010.0, rate) / 0.5);
        assert!(bent > -0.4, "{bent}");
        for hz in [700.0, 1_250.0, 2_020.0, 5_000.0] {
            let level = db(tone_level(output, hz, rate));
            assert!(level < -66.0, "{hz}: {level}");
        }
    }
}
