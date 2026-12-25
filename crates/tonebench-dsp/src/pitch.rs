//! Pitch detection for tuning one string at a time.
//!
//! The period is found with the normalised square difference function of
//! P. McLeod and G. Wyvill, "A smarter way to find pitch" (ICMC 2005), a relative
//! of YIN (A. de Cheveigné and H. Kawahara, "YIN, a fundamental frequency
//! estimator for speech and music", JASA 111, 2002). It rarely mistakes the
//! octave, but on a stiff string, whose overtones are sharp, it reads sharp too.
//!
//! So the period only says where to look. The exact frequency of each partial is
//! then measured by frequency reassignment (F. Auger and P. Flandrin, IEEE Trans.
//! Signal Processing 43(5), 1995), which has no error for a decaying sine, and
//! the string model `f(n) = n * f0 * sqrt(1 + B * n^2)` (H. Fletcher, JASA 36,
//! 1964) is fitted to them. The result is the frequency of the first partial,
//! which is what a strobe tuner shows, even if the pickup hardly hears it.

/// Lowest and highest pitch detected, in Hz.
pub const PITCH_RANGE: (f32, f32) = (25.0, 1400.0);

/// Sample rate to work at, at least; enough for the third overtone of the
/// highest note.
const WORKING_RATE: f32 = 11_000.0;
/// Time between measurements.
const HOP_SECONDS: f32 = 0.008;
/// Most sound looked at. Five periods of the low B of a bass.
const LONGEST_SECONDS: f32 = 0.165;
/// Least sound looked at.
const SHORTEST_SECONDS: f32 = 0.024;
/// Time over which the level is measured, a period of the lowest pitch.
const LEVEL_SECONDS: f32 = 0.04;
/// Periods needed to tell a note from its overtones, unless there is as much
/// sound as is ever looked at.
const PERIODS: f32 = 5.5;
/// Louder than this starts a note and quieter than this ends it, in decibels
/// relative to full scale.
const START_LEVEL: f32 = -56.0;
const END_LEVEL: f32 = -68.0;
/// Share of the highest peak that a peak must reach to be the period.
const AS_HIGH: f32 = 0.97;
/// How periodic a note must be to start and to go on.
const START_CLARITY: f32 = 0.88;
const HOLD_CLARITY: f32 = 0.75;
/// How long a note outlasts measurements that fail.
const PATIENCE_SECONDS: f32 = 0.08;
/// How long a different octave must be measured without a new attack. A decaying
/// string can briefly favour an overtone.
const DOUBT_SECONDS: f32 = 0.12;
/// Rise in power that means the string was struck again.
const ATTACK: f32 = 4.0;
/// Partials measured.
const PARTIALS: usize = 10;
/// Periods in a first, rough measurement.
const ROUGH_PERIODS: f64 = 8.0;
/// Partials weaker than this, relative to the strongest, are ignored.
const WEAKEST_PARTIAL: f64 = 0.02;
/// Stiffer than any string.
const STIFFEST: f64 = 2e-3;
/// Largest step between measurements that is the same note, as a ratio.
const SAME_NOTE: f32 = 0.03;

/// A note being played.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pitch {
    /// Frequency of the string's first partial in Hz.
    pub frequency: f32,
    /// How periodic the sound is, up to one.
    pub clarity: f32,
}

/// Finds the pitch of a single string in a stream of sound.
///
/// Meant for the interface, not the audio thread: the time a call takes grows
/// with the sound passed to it.
#[derive(Debug)]
pub struct PitchDetector {
    decimator: Decimator,
    /// Sample rate after the decimator.
    rate: f32,
    /// The latest sound, oldest first.
    sound: Vec<f32>,
    /// Samples since the last measurement and since the last attack.
    since_measurement: usize,
    since_attack: usize,
    /// Power of recent hops, newest last.
    powers: [f32; POWERS],
    level: f32,
    pitch: Option<Pitch>,
    /// Measurements since one agreed with `pitch`.
    misses: usize,
    /// A pitch that disagrees, and how often it has been measured in a row.
    rival: Option<(Pitch, usize)>,
    similarity: Vec<f32>,
}

/// Hops an attack is compared with, longer than a period of the lowest pitch.
const POWERS: usize = 7;

impl PitchDetector {
    /// Creates a detector for sound at `sample_rate`.
    #[must_use]
    pub fn new(sample_rate: f32) -> Self {
        let factor = (sample_rate / WORKING_RATE).floor().max(1.0);
        Self {
            decimator: Decimator::new(factor as usize),
            rate: sample_rate / factor,
            sound: Vec::new(),
            since_measurement: 0,
            since_attack: 0,
            powers: [0.0; POWERS],
            level: f32::NEG_INFINITY,
            pitch: None,
            misses: 0,
            rival: None,
            similarity: Vec::new(),
        }
    }

    /// Listens to more sound. The result does not depend on how it is sliced.
    pub fn push(&mut self, samples: &[f32]) {
        let hop = self.samples(HOP_SECONDS);
        for sample in samples {
            let sample = if sample.is_finite() { *sample } else { 0.0 };
            let Some(sample) = self.decimator.push(sample) else {
                continue;
            };
            self.sound.push(sample);
            self.since_measurement += 1;
            self.since_attack += 1;
            if self.since_measurement == hop {
                self.since_measurement = 0;
                self.forget_old_sound();
                self.watch_power(hop);
                self.update();
            }
        }
    }

    /// The note being played, if there is one.
    #[must_use]
    pub fn pitch(&self) -> Option<Pitch> {
        self.pitch
    }

    /// Loudness in decibels relative to full scale, whether or not it is a note.
    #[must_use]
    pub fn level(&self) -> f32 {
        self.level
    }

    fn samples(&self, seconds: f32) -> usize {
        (seconds * self.rate) as usize
    }

    fn hops(seconds: f32) -> usize {
        (seconds / HOP_SECONDS).round() as usize
    }

    fn forget_old_sound(&mut self) {
        let longest = self.samples(LONGEST_SECONDS);
        if self.sound.len() > 4 * longest {
            self.sound.drain(..self.sound.len() - longest);
        }
    }

    fn watch_power(&mut self, hop: usize) {
        let power = mean_square(tail(&self.sound, hop));
        let before = self.powers.iter().copied().fold(0.0, f32::max);
        if power > ATTACK * before && decibels(power) > END_LEVEL {
            self.since_attack = hop;
        }
        self.powers.rotate_left(1);
        self.powers[POWERS - 1] = power;
        self.level = decibels(mean_square(tail(&self.sound, self.samples(LEVEL_SECONDS))));
    }

    fn update(&mut self) {
        let threshold = if self.pitch.is_some() {
            END_LEVEL
        } else {
            START_LEVEL
        };
        if self.level < threshold {
            self.pitch = None;
            self.rival = None;
            return;
        }
        let Some(new) = self.measure() else {
            self.rival = None;
            self.miss();
            return;
        };
        match self.pitch {
            Some(old) if is_same(old, new) => {
                self.pitch = Some(new);
                self.rival = None;
                self.misses = 0;
            }
            old => {
                let count = match self.rival {
                    Some((rival, count)) if is_same(rival, new) => count + 1,
                    _ => 1,
                };
                self.rival = Some((new, count));
                let recent = self.samples(LONGEST_SECONDS + DOUBT_SECONDS);
                let needed = match old {
                    Some(old) if is_overtone(old, new) && self.since_attack > recent => {
                        Self::hops(DOUBT_SECONDS)
                    }
                    _ => 2,
                };
                if new.clarity >= START_CLARITY && count >= needed {
                    self.pitch = Some(new);
                    self.rival = None;
                    self.misses = 0;
                } else {
                    self.miss();
                }
            }
        }
    }

    fn miss(&mut self) {
        self.misses += 1;
        if self.misses > Self::hops(PATIENCE_SECONDS) && self.rival.is_none() {
            self.pitch = None;
        }
    }

    fn measure(&mut self) -> Option<Pitch> {
        let longest = self.samples(LONGEST_SECONDS);
        let span = self.since_attack.min(longest).min(self.sound.len());
        if span < self.samples(SHORTEST_SECONDS) {
            return None;
        }
        let sound = tail(&self.sound, span);
        let (period, clarity) = find_period(sound, &mut self.similarity, self.rate)?;
        if clarity < HOLD_CLARITY || span < longest && (span as f32) < PERIODS * period {
            return None;
        }
        let frequency = measure_string(sound, f64::from(period))? * f64::from(self.rate);
        let frequency = frequency as f32;
        let (low, high) = PITCH_RANGE;
        // The ends of the range belong to it, however slightly out of tune.
        let range = low * (1.0 - SAME_NOTE)..=high * (1.0 + SAME_NOTE);
        range
            .contains(&frequency)
            .then_some(Pitch { frequency, clarity })
    }
}

fn is_same(a: Pitch, b: Pitch) -> bool {
    (a.frequency / b.frequency - 1.0).abs() < SAME_NOTE
}

/// Whether one is about a whole multiple of the other.
fn is_overtone(a: Pitch, b: Pitch) -> bool {
    let ratio = (a.frequency / b.frequency).max(b.frequency / a.frequency);
    (ratio / ratio.round() - 1.0).abs() < SAME_NOTE
}

fn tail(sound: &[f32], count: usize) -> &[f32] {
    &sound[sound.len().saturating_sub(count)..]
}

fn mean_square(sound: &[f32]) -> f32 {
    dot(sound, sound) / sound.len().max(1) as f32
}

fn decibels(power: f32) -> f32 {
    10.0 * power.log10()
}

/// Sum of products, in lanes so that the compiler can use vector instructions.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    const LANES: usize = 16;
    let (a_lanes, a_rest) = a.as_chunks::<LANES>();
    let (b_lanes, b_rest) = b.as_chunks::<LANES>();
    let mut sums = [0.0; LANES];
    for (a, b) in a_lanes.iter().zip(b_lanes) {
        for (sum, (a, b)) in sums.iter_mut().zip(a.iter().zip(b)) {
            *sum += a * b;
        }
    }
    let rest: f32 = a_rest.iter().zip(b_rest).map(|(a, b)| a * b).sum();
    sums.iter().sum::<f32>() + rest
}

/// Finds the period in samples and how well the sound repeats with it.
fn find_period(sound: &[f32], similarity: &mut Vec<f32>, rate: f32) -> Option<(f32, f32)> {
    let longest = ((rate / PITCH_RANGE.0 * 1.1) as usize).min(sound.len() * 3 / 5);
    similarity.clear();
    let mut energy = 2.0 * dot(sound, sound);
    for lag in 0..=longest {
        let overlap = sound.len() - lag;
        let product = dot(&sound[..overlap], &sound[lag..]);
        similarity.push(if energy > 0.0 {
            2.0 * product / energy
        } else {
            0.0
        });
        energy -= sound[lag].powi(2) + sound[overlap - 1].powi(2);
    }
    let similarity = &similarity[..];
    // The highest point of each stretch above zero, after the first dip.
    let peaks = || {
        let start = similarity.iter().position(|s| *s < 0.0);
        let mut lag = start.unwrap_or(similarity.len());
        std::iter::from_fn(move || {
            lag += similarity[lag..].iter().position(|s| *s > 0.0)?;
            let length = similarity[lag..].iter().position(|s| *s <= 0.0);
            let stretch = lag..length.map_or(similarity.len(), |length| lag + length);
            lag = stretch.end;
            stretch.max_by(|a, b| similarity[*a].total_cmp(&similarity[*b]))
        })
        // At the end of the range it may still be rising.
        .filter(|lag| lag + 1 < similarity.len())
        .map(|lag| summit(similarity, lag))
    };
    let best = peaks().map(|(_, height)| height).fold(0.0, f32::max);
    // The first peak that is about as high as the highest is the period; later
    // ones are multiples.
    peaks().find(|(_, height)| *height >= best * AS_HIGH)
}

/// Position and height of the peak near `index`, between the samples. That
/// matters for high notes, whose peaks are only a few samples wide.
fn summit(similarity: &[f32], index: usize) -> (f32, f32) {
    const STEP: f32 = 0.125;
    let height = |step: i32| between(similarity, index as f32 + step as f32 * STEP);
    let mut top = (0, similarity[index]);
    for step in -8..=8 {
        let height = height(step);
        if height > top.1 {
            top = (step, height);
        }
    }
    // The top of the parabola through the best point and its neighbours.
    let (before, after) = (height(top.0 - 1), height(top.0 + 1));
    let bend = before - 2.0 * top.1 + after;
    let offset = if bend < 0.0 {
        (0.5 * (before - after) / bend).clamp(-0.5, 0.5)
    } else {
        0.0
    };
    (index as f32 + (top.0 as f32 + offset) * STEP, top.1)
}

/// Value between samples, by a windowed sinc. Similarity is the same for a
/// negative lag.
fn between(similarity: &[f32], position: f32) -> f32 {
    use std::f32::consts::PI;
    const REACH: i32 = 8;
    let start = position.floor();
    let share = position - start;
    if share == 0.0 {
        return similarity.get(start as usize).copied().unwrap_or(0.0);
    }
    // The sine is the same for every sample but for its sign.
    let sine = (PI * share).sin() / PI;
    let mut sum = 0.0;
    for offset in 1 - REACH..=REACH {
        let distance = share - offset as f32;
        let sign = if offset % 2 == 0 { 1.0 } else { -1.0 };
        let window = (PI * distance / (2.0 * REACH as f32)).cos().powi(2);
        let index = (start as i32 + offset).unsigned_abs() as usize;
        let value = similarity.get(index).or(similarity.last());
        sum += value.copied().unwrap_or(0.0) * sign * window * sine / distance;
    }
    sum
}

/// Measures the first partial of a string, in cycles per sample, given its
/// approximate period.
fn measure_string(sound: &[f32], period: f64) -> Option<f64> {
    // Longer sound is more exact, but a high note has so many periods in it
    // that `period` would point beside the partials.
    let rough = measure_partials(sound, period, ROUGH_PERIODS)?;
    measure_partials(sound, 1.0 / rough, f64::INFINITY)
}

/// Does the same with at most so many of the latest periods.
fn measure_partials(sound: &[f32], period: f64, periods: f64) -> Option<f64> {
    // With a whole number of periods, the window hides every other partial.
    let periods = (sound.len() as f64 / period).floor().min(periods);
    let sound = tail(sound, (periods * period).round() as usize);
    let mut partials = [(0.0, 0.0); PARTIALS];
    // Overtones are sharp, so each is looked for where the one before it says.
    let mut ratio = 1.0 / period;
    for (index, partial) in partials.iter_mut().enumerate() {
        let number = (index + 1) as f64;
        let expected = ratio * number;
        if expected > 0.45 {
            break;
        }
        let (frequency, strength) = measure_partial(sound, expected)?;
        // Anything further away is not this partial.
        if (frequency - expected).abs() * sound.len() as f64 <= 1.0 {
            *partial = (frequency / number, strength);
            ratio = frequency / number;
        }
    }
    fit_string(&partials)
}

/// Weighted least squares fit of `(f(n) / n)^2 = f0^2 + f0^2 * B * n^2`.
fn fit_string(partials: &[(f64, f64)]) -> Option<f64> {
    let strongest = partials.iter().map(|partial| partial.1).fold(0.0, f64::max);
    let mut sums = [0.0; 5];
    for (index, (ratio, strength)) in partials.iter().enumerate() {
        if *strength <= strongest * WEAKEST_PARTIAL {
            continue;
        }
        let x = ((index + 1) as f64).powi(2);
        let y = ratio * ratio;
        // Noise disturbs the ratio of a partial less if it is strong or high.
        let weight = strength * strength * x;
        for (sum, term) in sums.iter_mut().zip([1.0, x, y, x * x, x * y]) {
            *sum += weight * term;
        }
    }
    let [weight, x, y, xx, xy] = sums;
    if weight <= 0.0 {
        return None;
    }
    let spread = weight * xx - x * x;
    let mean = y / weight;
    let slope = if spread > 1e-9 * weight * xx {
        ((weight * xy - x * y) / spread).clamp(0.0, STIFFEST * mean)
    } else {
        0.0
    };
    Some((mean + slope * (1.0 - x / weight)).max(0.0).sqrt())
}

/// Measures the frequency, in cycles per sample, and amplitude of the partial
/// near `expected`.
fn measure_partial(sound: &[f32], expected: f64) -> Option<(f64, f64)> {
    use std::f64::consts::TAU;
    /// Multiplies complex numbers.
    fn times(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
        [a[0] * b[0] - a[1] * b[1], a[0] * b[1] + a[1] * b[0]]
    }
    let turn = |cycles: f64| {
        let (sin, cos) = (TAU * cycles).sin_cos();
        [cos, sin]
    };
    let step = 1.0 / sound.len() as f64;
    // The window is (1 - cos) / 2 and its derivative sin, over one turn.
    let (mut window, window_step) = (turn(step / 2.0), turn(step));
    let (mut carrier, carrier_step) = ([1.0, 0.0], turn(-expected));
    let mut through = [0.0; 2];
    let mut slope = [0.0; 2];
    for sample in sound {
        let sample = f64::from(*sample);
        for axis in 0..2 {
            through[axis] += sample * carrier[axis] * (0.5 - 0.5 * window[0]);
            slope[axis] += sample * carrier[axis] * window[1];
        }
        window = times(window, window_step);
        carrier = times(carrier, carrier_step);
    }
    let power = through[0].powi(2) + through[1].powi(2);
    if power <= 0.0 {
        return None;
    }
    let [_, turned] = times(slope, [through[0], -through[1]]);
    // The derivative of the window is half its turn rate times the sine.
    let correction = -turned / power * step / 2.0;
    Some((expected + correction, power.sqrt() * step))
}

/// Lowers the sample rate by a whole factor.
#[derive(Debug)]
struct Decimator {
    factor: usize,
    taps: Vec<f32>,
    /// Twice the filter's length, written twice so that the latest input is
    /// always in one piece.
    recent: Vec<f32>,
    position: usize,
    phase: usize,
}

impl Decimator {
    fn new(factor: usize) -> Self {
        // A windowed sinc (Blackman) with its corner at 0.4 of the new rate.
        let count = if factor == 1 { 1 } else { 16 * factor };
        let mut taps: Vec<f32> = (0..count)
            .map(|i| {
                use std::f64::consts::PI;
                let turn = (i as f64 + 0.5) / count as f64 * 2.0 * PI;
                let window = 0.42 - 0.5 * turn.cos() + 0.08 * (2.0 * turn).cos();
                let x = PI * 0.8 * (i as f64 + 0.5 - count as f64 / 2.0) / factor as f64;
                let sinc = if x == 0.0 { 1.0 } else { x.sin() / x };
                (window * sinc) as f32
            })
            .collect();
        let sum: f32 = taps.iter().sum();
        taps.iter_mut().for_each(|tap| *tap /= sum);
        Self {
            factor,
            recent: vec![0.0; 2 * count],
            taps,
            position: 0,
            phase: 0,
        }
    }

    fn push(&mut self, sample: f32) -> Option<f32> {
        let count = self.taps.len();
        self.recent[self.position] = sample;
        self.recent[self.position + count] = sample;
        self.position = (self.position + 1) % count;
        self.phase = (self.phase + 1) % self.factor;
        (self.phase == 0).then(|| dot(&self.taps, &self.recent[self.position..][..count]))
    }
}

#[cfg(test)]
mod tests;
