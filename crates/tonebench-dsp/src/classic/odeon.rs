//! Plate reverb after the EMT 140 of 1957.
//!
//! The physics are those of R. Russo, "Physical Modeling and Optimisation of a EMT 140
//! Plate Reverb", master's thesis, Aalborg University 2021 (projekter.aau.dk/
//! projekter/files/517547034/Master_Thesis_Russo.pdf, read in December 2026): a
//! sheet of steel of 2 by 1 m, 0.5 mm thick, with a driver and two pickups.
//! - Bending waves get faster with the square root of their frequency, so that a click
//!   arrives as a very fast downward chirp. A chain of all-pass filters does that.
//! - Heat flow and radiation damp the plate towards high frequencies.
//! - The damper is a porous panel. The closer it gets, the more it takes, most of all
//!   from the bass.
//!
//! The thesis adds up all modes one by one. Here a network of 16 delays has as many
//! of them, 1.27 per hertz everywhere. That makes the same dense tail without the
//! plate's exact pitches.
//!
//! All losses, the tone and the length of the chirp are fitted to impulse responses of a
//! real EMT 140 with its damper at five places, recorded by Greg Hopkins, Creative
//! Commons Attribution (github.com/oramics/sampled, IR/EMT140-Plate, the "bright" set,
//! measured in December 2026). That plate's own bass cut is Low Cut at about 120 Hz.
//!
//! Assumed: that the five places are evenly spaced, and the shape of Low Cut. As in the
//! original one driver gets the sum of left and right, and both pickups together make it
//! wide.

use std::array::from_fn;
use std::f32::consts::TAU;

use super::analog::Analog;
use crate::control::Controls;
use crate::drive::knob;
use crate::one_pole::OnePole;
use crate::oversample::flush;
use crate::{Descriptor, Effect, Kind, ParamSpec, Taper};

const LINES: usize = 16;
type Lines = [f32; LINES];
const COEFFICIENTS: usize = 4 + 3 * LINES;

const LONGEST_WAIT: f32 = 200.0;

static PARAMS: [ParamSpec; 4] = [
    knob("damper", "Damper", 3.0),
    ParamSpec {
        id: "pre_delay",
        name: "Pre-Delay",
        unit: "ms",
        min: 1.0,
        max: LONGEST_WAIT,
        default: 15.0,
        taper: Taper::Log,
    },
    ParamSpec {
        id: "low_cut",
        name: "Low Cut",
        unit: "Hz",
        min: 40.0,
        max: 600.0,
        default: 180.0,
        taper: Taper::Log,
    },
    knob("mix", "Mix", 3.3),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "odeon",
    name: "Odeon",
    kind: Kind::Reverb,
    about: "Dense, bright studio reverb from a large sheet of steel. Blooms at once \
            around the note and stays behind it.",
    inspired_by: Some("EMT 140 (1957)"),
    params: &PARAMS,
    create: |rate| Box::new(Odeon::new(rate)),
};

/// Delays of the network in seconds: 1.27 together, which makes 1.27 modes per hertz.
const SHORTEST: f32 = 0.0436;
const LONGEST: f32 = 0.131;
/// Amplitude lost per second, in nepers, at all frequencies.
const REST: f32 = 0.387;
/// What more is lost above a corner in hertz: heat flow, then radiation.
const HEAT: [[f32; 2]; 2] = [[1.542, 252.0], [7.344, 3555.0]];
/// What the damper takes at its closest: everywhere, then more below two corners.
const DAMPER: f32 = 0.663;
const POROUS: [[f32; 2]; 2] = [[1.570, 4060.0], [4.698, 202.0]];
/// Metres from the driver to the pickups.
const PATH: f32 = 0.95;
/// Stiffness of the plate: bending waves travel at twice the root of this times the
/// angular frequency.
const STIFFNESS: f32 = 0.785;
/// Milliseconds that the filters above the audible range would add.
const REMAINDER: f32 = 1.5;
/// The network's level, set for a little less than the dry signal with Mix half way.
const LEVEL: f32 = 0.061;

fn seconds(line: usize) -> f32 {
    SHORTEST * (LONGEST / SHORTEST).powf(line as f32 / (LINES - 1) as f32)
}

/// Dry, wet, pre-delay in samples, low cut, then what each line keeps: of all, and of
/// what is below the damper's two corners.
fn coefficients([damper, wait, cut, mix]: [f32; 4], rate: f32) -> [f32; COEFFICIENTS] {
    let mix = mix / 10.0;
    let (dry, wet) = ((1.0 - mix).min(0.5) * 2.0, mix.min(0.5) * 2.0);
    from_fn(|i| match i {
        0 => dry,
        1 => LEVEL * wet,
        2 => (wait + REMAINDER) * rate / 1000.0,
        3 => OnePole::coefficient(cut, rate),
        _ => {
            let close = (damper / 10.0).powf(2.12);
            let loss = match (i - 4) / LINES {
                0 => REST + close * DAMPER,
                k => close * POROUS[k - 1][0],
            };
            (-loss * seconds((i - 4) % LINES)).exp()
        }
    })
}

/// Driver, pickups and amplifiers: fuller around 360 Hz, and soft above 4 kHz.
fn tone(rate: f32) -> [Analog; 3] {
    // 1 + s / (w q) + s² / w²
    let pair = |hz: f64, q: f64| {
        let w = std::f64::consts::TAU * hz;
        [1.0, 1.0 / (w * q), 1.0 / (w * w), 0.0]
    };
    [
        Analog::new(pair(359.0, 0.617), pair(359.0, 1.031), rate),
        Analog::new(pair(8930.0, 1.559), pair(9010.0, 0.411), rate),
        Analog::low_pass(9000.0, rate),
    ]
}

struct Odeon {
    rate: f32,
    controls: Controls<4, COEFFICIENTS>,
    wait: Vec<f32>,
    cut: [OnePole; 2],
    chirp: Vec<[f32; 2]>,
    lines: Vec<Lines>,
    at: usize,
    lengths: [usize; LINES],
    /// Two places along every line for each pickup.
    taps: [[usize; LINES]; 4],
    signs: [Lines; 4],
    /// What is left of high frequencies after a line.
    heat: [Lines; 2],
    /// Of the filters for heat, then for the damper.
    corners: [f32; 4],
    states: [Lines; 4],
    tone: [Analog; 3],
}

/// An orthogonal mix of all lines, by adding and subtracting neighbours.
#[inline]
fn scatter(mut x: Lines) -> Lines {
    for step in [1, 2, 4, 8] {
        let y = x;
        x = from_fn(|i| {
            if i & step == 0 {
                y[i] + y[i | step]
            } else {
                y[i ^ step] - y[i]
            }
        });
    }
    x.map(|x| 0.25 * x)
}

/// A one-pole filter for every line, whose state is twice as fast as its output.
#[inline]
fn low(state: &mut Lines, share: f32, x: &Lines) -> Lines {
    let change: Lines = from_fn(|i| share * (x[i] - state[i]));
    let y: Lines = from_fn(|i| state[i] + change[i]);
    *state = from_fn(|i| flush(y[i] + change[i]));
    y
}

/// Coefficients of all-pass filters whose delays add up to that of bending waves over
/// `path` metres. Every one delays what is below its own corner; the corners get
/// denser towards the bass so that the sum falls with the root of the frequency.
fn chirp(path: f32, rate: f32) -> Vec<[f32; 2]> {
    let density = path / (2.0 * STIFFNESS.sqrt()) / (std::f32::consts::PI * 2.0_f32.sqrt());
    let corners = (0..).map(|i| ((i as f32 + 0.5) / (2.0 * density)).powi(2) / TAU);
    corners
        .take_while(|hz| *hz < 0.35 * rate.min(48_000.0))
        .map(|hz| [2.0 * OnePole::coefficient(hz, rate) - 1.0, 0.0])
        .collect()
}

impl Odeon {
    fn new(rate: f32) -> Self {
        // Odd lengths have fewer common echoes.
        let lengths = from_fn(|i| (seconds(i) * rate) as usize | 1);
        let place = |seed: f32| {
            from_fn(|i| {
                let share = (0.37 + seed + i as f32 * 0.618_034).fract();
                ((share * lengths[i] as f32) as usize).max(1)
            })
        };
        let sign = |mask: usize| {
            from_fn(|i: usize| {
                let odd = (i.wrapping_mul(mask) >> 2) & 1 == 1;
                if odd { -1.0 } else { 1.0 }
            })
        };
        let samples = ((LONGEST_WAIT + REMAINDER) * rate / 1000.0) as usize + 4;
        Self {
            rate,
            controls: Controls::new(&PARAMS, rate, |p| coefficients(p, rate)),
            wait: vec![0.0; samples.next_power_of_two()],
            cut: [OnePole::default(); 2],
            chirp: chirp(PATH, rate),
            lines: vec![[0.0; LINES]; (lengths[LINES - 1] + 1).next_power_of_two()],
            at: 0,
            lengths,
            taps: [place(0.0), place(0.31), place(0.53), place(0.79)],
            signs: [sign(3), sign(5), sign(7), sign(11)],
            heat: HEAT.map(|[loss, _]| from_fn(|i| (-loss * seconds(i)).exp())),
            corners: [HEAT[0], HEAT[1], POROUS[0], POROUS[1]]
                .map(|[_, hz]| OnePole::coefficient(hz, rate)),
            states: [[0.0; LINES]; 4],
            tone: tone(rate),
        }
    }

    #[inline]
    fn frame(&mut self, input: [f32; 2], values: &[f32; COEFFICIENTS]) -> [f32; 2] {
        let [dry, wet, wait, cut, damper @ ..] = values;
        let mask = self.wait.len() - 1;
        self.wait[self.at & mask] = 0.5 * (input[0] + input[1]);
        let whole = *wait as usize;
        let share = wait - whole as f32;
        let [near, far] =
            [whole, whole + 1].map(|back| self.wait[self.at.wrapping_sub(back) & mask]);
        let mut x = near + share * (far - near);
        for filter in &mut self.cut {
            x = filter.high(*cut, [x; 2])[0];
        }
        for [a, state] in &mut self.chirp {
            let y = *a * x + *state;
            *state = flush(x - *a * y);
            x = y;
        }

        let mask = self.lines.len() - 1;
        let back = |lengths: &[usize; LINES]| -> Lines {
            from_fn(|i| self.lines[self.at.wrapping_sub(lengths[i]) & mask][i])
        };
        let [a, b, c, d] = [0, 1, 2, 3].map(|k| {
            let taps = back(&self.taps[k]);
            (0..LINES).map(|i| taps[i] * self.signs[k][i]).sum::<f32>()
        });
        let mut out = back(&self.lengths);
        // Bass keeps what high frequencies lose to heat, and the other way around with
        // the damper.
        let (heat, porous) = self.states.split_at_mut(2);
        for (k, state) in heat.iter_mut().enumerate() {
            let bass = low(state, self.corners[k], &out);
            out = from_fn(|i| self.heat[k][i] * (out[i] - bass[i]) + bass[i]);
        }
        for (k, state) in porous.iter_mut().enumerate() {
            let bass = low(state, self.corners[2 + k], &out);
            out = from_fn(|i| out[i] + (damper[(k + 1) * LINES + i] - 1.0) * bass[i]);
        }
        let out = from_fn(|i| out[i] * damper[i]);
        let mixed = scatter(out);
        self.lines[self.at & mask] = from_fn(|i| flush(mixed[i] + x * self.signs[0][i]));
        self.at = self.at.wrapping_add(1);
        let pickups = self
            .tone
            .iter_mut()
            .fold([a + b + x, c + d + x], |x, f| f.tick(x));
        from_fn(|i| dry * input[i] + wet * pickups[i])
    }
}

impl Effect for Odeon {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        let rate = self.rate;
        self.controls.snap(|p| coefficients(p, rate));
        self.wait.fill(0.0);
        self.cut = [OnePole::default(); 2];
        self.chirp.iter_mut().for_each(|filter| filter[1] = 0.0);
        self.lines.fill([0.0; LINES]);
        self.states = [[0.0; LINES]; 4];
        self.tone.iter_mut().for_each(Analog::reset);
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let rate = self.rate;
        for (l, r) in left.iter_mut().zip(right) {
            let values = *self.controls.tick(|p| coefficients(p, rate));
            [*l, *r] = self.frame([*l, *r], &values);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::effect;
    use crate::{Coefficients, Svf};

    /// Both sides of the reverb of a click.
    fn click(rate: f32, damper: f32) -> [Vec<f32>; 2] {
        let settings = [
            ("mix", 10.0),
            ("low_cut", 40.0),
            ("pre_delay", 1.0),
            ("damper", damper),
        ];
        let mut left = vec![0.0; (3.0 * rate) as usize];
        left[0] = 1.0;
        let mut right = left.clone();
        effect("odeon", rate, &settings).process(&mut left, &mut right);
        [left, right]
    }

    fn octave(x: &[f32], hz: f32, rate: f32) -> Vec<f32> {
        let cuts = [
            Coefficients::high_pass(hz * 0.8, 0.9, rate),
            Coefficients::low_pass(hz * 1.25, 0.9, rate),
        ];
        let mut filters = [[Svf::default(); 2]; 2];
        x.iter()
            .map(|x| {
                let y = filters[0].iter_mut().fold(*x, |x, f| f.tick(&cuts[0], x));
                filters[1].iter_mut().fold(y, |x, f| f.tick(&cuts[1], x))
            })
            .collect()
    }

    /// Seconds to fall by 60 dB in the octaves from 125 Hz to 8 kHz, of the real plate
    /// with its damper away, half way and close.
    const MEASURED: [(f32, [f32; 7]); 3] = [
        (0.0, [10.09, 5.93, 4.24, 3.20, 2.05, 1.44, 0.99]),
        (5.0, [3.39, 3.16, 3.00, 2.67, 1.92, 1.40, 0.98]),
        (10.0, [1.43, 1.44, 1.65, 1.63, 1.34, 1.12, 0.86]),
    ];

    #[test]
    fn it_rings_as_long_as_the_real_one() {
        for rate in [44_100.0, 48_000.0, 192_000.0] {
            for (damper, seconds) in MEASURED {
                let [left, right] = click(rate, damper);
                for (k, expected) in seconds.into_iter().enumerate() {
                    let hz = 125.0 * (1 << k) as f32;
                    let (a, b) = (octave(&left, hz, rate), octave(&right, hz, rate));
                    let level = |from: f32| {
                        let start = (from * rate) as usize;
                        let range = start..start + (0.2 * rate) as usize;
                        let sum: f32 = range.map(|n| a[n] * a[n] + b[n] * b[n]).sum();
                        10.0 * sum.log10()
                    };
                    // Over about 20 dB, as far as the click is long.
                    let span = (expected / 3.0).min(2.6);
                    let found = 60.0 * span / (level(0.1) - level(0.1 + span));
                    println!("{rate} {damper} {hz} Hz: {found:.2} s, {expected:.2} s");
                    let error = (found / expected - 1.0).abs();
                    assert!(error < 0.3, "{damper}, {hz} Hz: {found}, {expected}");
                }
            }
        }
    }

    /// Group delay of the chain against that of bending waves.
    #[test]
    fn the_onset_is_a_chirp_of_bending_waves() {
        for rate in [44_100.0, 96_000.0] {
            for hz in [200.0, 1000.0, 5000.0, 10_000.0] {
                let w = TAU * hz / rate;
                let delay: f32 = chirp(PATH, rate)
                    .iter()
                    .map(|[a, _]| (1.0 - a * a) / (1.0 + 2.0 * a * w.cos() + a * a) / rate)
                    .sum::<f32>()
                    + 1e-3 * REMAINDER;
                let expected = PATH / (2.0 * (STIFFNESS * TAU * hz).sqrt());
                println!("{hz} Hz: {:.2} ms, {:.2} ms", 1e3 * delay, 1e3 * expected);
                assert!((delay / expected - 1.0).abs() < 0.16, "{hz} Hz");
            }
        }
    }

    /// The tail is noise-like soon: its peaks are not far above its mean.
    #[test]
    fn it_is_dense_at_once() {
        let [left, right] = click(48_000.0, 3.0);
        for side in [left, right] {
            for ms in [15, 60, 200] {
                let part = &side[ms * 48..ms * 48 + 1440];
                let mean = (part.iter().map(|x| x * x).sum::<f32>() / 1440.0).sqrt();
                let peak = part.iter().fold(0.0_f32, |m, x| m.max(x.abs()));
                println!("{ms} ms: {:.1}", peak / mean);
                assert!(peak / mean < 7.0);
            }
        }
    }
}
