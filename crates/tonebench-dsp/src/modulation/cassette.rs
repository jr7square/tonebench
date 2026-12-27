//! Retro Tape: the guitar as an old cassette would play it back.
//!
//! Wow is what a bent reel does, once or twice a second; flutter is the quick
//! tremble of the capstan. Both wander, because worn machines do. The tape itself
//! rounds peaks off, lifts the bass where the head ends, and loses treble and,
//! for moments, contact as it wears (H. N. Bertram, "Theory of Magnetic
//! Recording", 1994).

use std::f32::consts::{FRAC_1_SQRT_2, TAU};

use super::delay::DelayLine;
use super::{Controls, crossfade, linear};
use crate::lfo::Lfo;
use crate::shaper::{Shaper, ShaperState};
use crate::{Coefficients, Descriptor, Effect, Kind, ParamSpec, Svf};

const PARAMS: [ParamSpec; 6] = [
    linear("wow", "Wow", "%", [0.0, 50.0, 100.0]),
    linear("flutter", "Flutter", "%", [0.0, 35.0, 100.0]),
    linear("warmth", "Warmth", "%", [0.0, 40.0, 100.0]),
    linear("wear", "Wear", "%", [0.0, 25.0, 100.0]),
    linear("spread", "Spread", "%", [0.0, 40.0, 100.0]),
    linear("mix", "Mix", "%", [0.0, 100.0, 100.0]),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "cassette",
    name: "Retro Tape",
    kind: Kind::Tremolo,
    about: "An old cassette: pitch that wanders, soft highs and warm peaks. A little makes \
            clean parts nostalgic, a lot makes them fall apart beautifully.",
    inspired_by: None,
    params: &PARAMS,
    create: |rate| Box::new(Cassette::new(rate)),
};

/// Rate and largest excursion in seconds.
const WOW: (f32, f32) = (0.62, 0.0045);
const FLUTTER: (f32, f32) = (7.1, 0.000_11);
/// Excursion of the random drift, relative to the wow.
const WANDER: f32 = 0.8;
const NEAREST: f32 = 0.0005;

/// Slow noise with a spread of about one.
#[derive(Clone, Copy, Debug)]
struct Wander {
    seed: u32,
    state: [f32; 2],
    share: f32,
    scale: f32,
}

impl Wander {
    fn new(seed: u32, hz: f32, sample_rate: f32) -> Self {
        let share = 1.0 - (-TAU * hz / sample_rate).exp();
        Self {
            seed,
            state: [0.0; 2],
            share,
            // Of even noise through two equal filters.
            scale: (48.0 / share).sqrt(),
        }
    }

    #[inline]
    fn tick(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        let noise = self.seed as f32 / u32::MAX as f32 - 0.5;
        self.state[0] += self.share * (noise - self.state[0]);
        self.state[1] += self.share * (self.state[0] - self.state[1]);
        (self.scale * self.state[1]).clamp(-2.0, 2.0)
    }
}

#[derive(Debug)]
struct Cassette {
    sample_rate: f32,
    controls: Controls<{ PARAMS.len() }>,
    wow: Lfo,
    flutter: Lfo,
    /// Drift of both sides together, of the right one alone, and contact.
    wander: [Wander; 3],
    lines: [DelayLine; 2],
    curve: Shaper,
    magnet: ShaperState,
    head: Coefficients,
    treble: Coefficients,
    filters: [[Svf; 2]; 2],
    /// Excursions in samples.
    swing: f32,
    tremble: f32,
    drive: f32,
    wear: f32,
    spread: f32,
    dry: f32,
    wet: f32,
}

impl Cassette {
    fn new(sample_rate: f32) -> Self {
        let longest = NEAREST + 2.0 * (WOW.1 * (1.0 + 2.0 * WANDER) + FLUTTER.1);
        let line = || DelayLine::new(longest * sample_rate + 2.0);
        let curve = Shaper::new(12.0, f64::tanh);
        Self {
            sample_rate,
            controls: Controls::new(&PARAMS, sample_rate),
            wow: Lfo::default(),
            flutter: Lfo::default(),
            wander: Self::wanders(sample_rate),
            lines: [line(), line()],
            magnet: curve.state(0.0),
            curve,
            head: Coefficients::default(),
            treble: Coefficients::default(),
            filters: Default::default(),
            swing: 0.0,
            tremble: 0.0,
            drive: 1.0,
            wear: 0.0,
            spread: 0.0,
            dry: 0.0,
            wet: 1.0,
        }
    }

    fn wanders(sample_rate: f32) -> [Wander; 3] {
        [(1, 0.35), (77, 0.35), (4711, 2.2)].map(|(seed, hz)| Wander::new(seed, hz, sample_rate))
    }

    fn update(&mut self, [wow, flutter, warmth, wear, spread, mix]: [f32; PARAMS.len()]) {
        let rate = self.sample_rate;
        self.swing = wow * 0.01 * WOW.1 * rate;
        self.tremble = flutter * 0.01 * FLUTTER.1 * rate;
        self.drive = 0.5 * 12.0_f32.powf(warmth * 0.01);
        self.wear = wear * 0.01;
        self.spread = spread * 0.01;
        self.head = Coefficients::bell(95.0, 0.8, 3.0 * warmth * 0.01, rate);
        let hz = 15_000.0 * 0.2_f32.powf(self.wear);
        self.treble = Coefficients::low_pass(hz, FRAC_1_SQRT_2, rate);
        (self.dry, self.wet) = crossfade(mix * 0.01, 1.0);
    }
}

impl Effect for Cassette {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap();
        self.wow = Lfo::default();
        self.flutter = Lfo::default();
        self.wander = Self::wanders(self.sample_rate);
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.magnet = self.curve.state(0.0);
        self.filters = Default::default();
    }

    fn is_whole_on_the_left(&self) -> bool {
        true
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            if let Some(values) = self.controls.tick() {
                self.update(values);
            }
            // Recording: both tracks are magnetised together.
            let drive = f64::from(self.drive);
            let pushed = [*l, *r].map(|x| f64::from(x) * drive);
            let taped = self.curve.tick(&mut self.magnet, pushed);

            self.wow.tick(WOW.0, self.sample_rate);
            self.flutter.tick(FLUTTER.0, self.sample_rate);
            let [both, right_only, contact] = &mut self.wander;
            let (both, right_only) = (both.tick(), right_only.tick());
            // Only the rare deep dips of the noise are heard.
            let loss = (contact.tick() - 0.7).max(0.0) * self.wear;
            let level = (1.0 - 0.75 * loss).max(0.1) / self.drive;
            for (channel, x) in [l, r].into_iter().enumerate() {
                let apart = channel as f32 * self.spread;
                let drift = both * (1.0 - apart) + right_only * apart;
                let wobble = self.wow.sine(0.2 * apart) + WANDER * drift;
                let delay = NEAREST * self.sample_rate
                    + self.swing * (1.0 + 2.0 * WANDER + wobble)
                    + self.tremble * (1.0 + self.flutter.sine(0.25 * apart));
                let line = &mut self.lines[channel];
                line.push(taped[channel] as f32);
                let [head, treble] = &mut self.filters[channel];
                let y = head.tick(&self.head, line.read(delay));
                let y = treble.tick(&self.treble, y);
                *x = self.dry * *x + self.wet * level * y;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::modulation::testing::{amplitude, build, run, sine};

    #[test]
    fn warmth_rounds_loud_notes_and_leaves_quiet_ones() {
        let still = [("wow", 0.0), ("flutter", 0.0), ("wear", 0.0)];
        let third = |warmth: f32, level: f32| {
            let settings = [&still[..], &[("warmth", warmth)]].concat();
            let note: Vec<f32> = sine(400.0, 48_000).iter().map(|x| x * level).collect();
            let (left, _) = run(&mut *build("cassette", &settings), &note);
            amplitude(&left[24_000..], 1200.0) / amplitude(&left[24_000..], 400.0)
        };
        assert!(third(100.0, 0.5) > 0.05);
        assert!(third(100.0, 0.01) < 0.002);
        assert!(third(0.0, 0.25) < 0.005);
    }
}
