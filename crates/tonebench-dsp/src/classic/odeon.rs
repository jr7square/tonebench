//! Plate reverb after the EMT 140 of 1957.
//!
//! The physics are those of R. Russo, "Physical Modeling and Optimisation of a EMT 140
//! Plate Reverb", master's thesis, Aalborg University 2021 (projekter.aau.dk/
//! projekter/files/517547034/Master_Thesis_Russo.pdf, read in December 2026): a
//! sheet of steel of 2 by 1 m, 0.5 mm thick, with a driver and two pickups.
//! - Bending waves get faster with the square root of their frequency, so that a click
//!   arrives as a very fast downward chirp. A chain of all-pass filters does that.
//! - Heat flow damps the plate towards high frequencies, as in its section 3.3.
//! - The damper is a porous panel. The closer it gets, the more it takes below about
//!   1 kHz, as in the thesis's figure 3.6.
//!
//! The thesis adds up all modes one by one. Here a network of 16 delays has as many
//! of them, 1.27 per hertz everywhere, with the same damping. That makes the same
//! dense tail without the plate's exact pitches.
//!
//! How long it rings follows the real one: about 5 s at 500 Hz with the damper away
//! (soundtoys.com/wp-content/uploads/Little-Plate-Manual.pdf) and about 1 s with it
//! close (vintagedigital.com.au/?p=144376, both read in December 2026). The thesis's own
//! figures for a bare plate end sooner.
//!
//! Assumed: how that goes on at other frequencies and between the damper's ends, and the shape of Low Cut. Left out: radiation, which
//! the thesis finds small below 10 kHz, and the amplifiers. As in the original one
//! driver gets the sum of left and right, and both pickups together make it wide.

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
/// Amplitude lost per second, in nepers, to heat, at high frequencies: R1 C1 / 2 H² of
/// the thesis.
const HEAT: f32 = 3.59;
/// Where half of it is lost. The thesis's 118 Hz would end every tail within 2 s, but
/// the EMT 140 is known for 5 s at 500 Hz.
const HEAT_HZ: f32 = 2500.0;
/// To everything else, which makes up those 5 s.
const REST: f32 = 1.25;
/// To the damper at its closest, for 1 s at 500 Hz, and the corner of its fall.
const POROUS: f32 = 6.3;
const POROUS_HZ: f32 = 1300.0;
/// Metres from the driver to the pickups.
const PATH: f32 = 0.5;
/// Stiffness of the plate: bending waves travel at twice the root of this times the
/// angular frequency.
const STIFFNESS: f32 = 0.785;
/// Milliseconds that the filters above the audible range would add.
const REMAINDER: f32 = 0.8;
/// The network's level, set for a little less than the dry signal with Mix half way.
const LEVEL: f32 = 0.085;

fn seconds(line: usize) -> f32 {
    SHORTEST * (LONGEST / SHORTEST).powf(line as f32 / (LINES - 1) as f32)
}

/// Dry, wet, pre-delay in samples, low cut, then what the damper leaves in each line.
fn coefficients([damper, wait, cut, mix]: [f32; 4], rate: f32) -> [f32; 4 + LINES] {
    let mix = mix / 10.0;
    let (dry, wet) = ((1.0 - mix).min(0.5) * 2.0, mix.min(0.5) * 2.0);
    from_fn(|i| match i {
        0 => dry,
        1 => LEVEL * wet,
        2 => (wait + REMAINDER) * rate / 1000.0,
        3 => OnePole::coefficient(cut, rate),
        _ => (-POROUS * (damper / 10.0).powi(2) * seconds(i - 4)).exp(),
    })
}

struct Odeon {
    rate: f32,
    controls: Controls<4, { 4 + LINES }>,
    wait: Vec<f32>,
    cut: [OnePole; 2],
    chirp: Vec<[f32; 2]>,
    lines: Vec<Lines>,
    at: usize,
    lengths: [usize; LINES],
    /// Two places along every line for each pickup.
    taps: [[usize; LINES]; 4],
    signs: [Lines; 4],
    /// What is left of high frequencies after a line, and of all.
    heat: Lines,
    rest: Lines,
    corners: [f32; 2],
    states: [Lines; 2],
    air: Analog,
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
            heat: from_fn(|i| (-HEAT * seconds(i)).exp()),
            rest: from_fn(|i| (-REST * seconds(i)).exp()),
            corners: [HEAT_HZ, POROUS_HZ].map(|hz| OnePole::coefficient(hz, rate)),
            states: [[0.0; LINES]; 2],
            air: Analog::low_pass(14_000.0, rate),
        }
    }

    #[inline]
    fn frame(&mut self, input: [f32; 2], values: &[f32; 4 + LINES]) -> [f32; 2] {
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
        let out = back(&self.lengths);
        // Bass keeps what high frequencies lose to heat, and the other way around with
        // the damper.
        let bass = low(&mut self.states[0], self.corners[0], &out);
        let out: Lines = from_fn(|i| self.heat[i] * (out[i] - bass[i]) + bass[i]);
        let bass = low(&mut self.states[1], self.corners[1], &out);
        let out = from_fn(|i| (out[i] + (damper[i] - 1.0) * bass[i]) * self.rest[i]);
        let mixed = scatter(out);
        self.lines[self.at & mask] = from_fn(|i| flush(mixed[i] + x * self.signs[0][i]));
        self.at = self.at.wrapping_add(1);
        let pickups = self.air.tick([a + b + x, c + d + x]);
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
        self.states = [[0.0; LINES]; 2];
        self.air.reset();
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

    #[test]
    fn decay_follows_the_formulas() {
        for rate in [44_100.0, 48_000.0, 192_000.0] {
            for damper in [0.0, 10.0] {
                let [left, right] = click(rate, damper);
                for hz in [125.0, 250.0, 500.0, 1000.0, 4000.0] {
                    let lost = |seconds: f32| {
                        // What the two one-pole filters let through.
                        let heat = ((hz / HEAT_HZ).powi(2), (-HEAT * seconds).exp());
                        let heat = (1.0 + heat.1 * heat.1 * heat.0) / (1.0 + heat.0);
                        let close = (damper / 10.0).powi(2);
                        let left = (-POROUS * close * seconds).exp();
                        let turn = (hz / POROUS_HZ).powi(2);
                        let porous = (left * left + turn) / (1.0 + turn);
                        REST * seconds - 0.5 * (heat * porous).ln()
                    };
                    let whole: f32 = (0..LINES).map(seconds).sum();
                    let expected =
                        6.908 * whole / (0..LINES).map(|i| lost(seconds(i))).sum::<f32>();
                    let (a, b) = (octave(&left, hz, rate), octave(&right, hz, rate));
                    let level = |from: f32| {
                        let start = (from * rate) as usize;
                        let range = start..start + (0.5 * rate) as usize;
                        let sum: f32 = range.map(|n| a[n] * a[n] + b[n] * b[n]).sum();
                        10.0 * sum.log10()
                    };
                    let found = 60.0 * 0.6 / (level(0.1) - level(0.7));
                    println!("{rate} {damper} {hz} Hz: {found:.2} s, {expected:.2} s");
                    // Slower neighbours lengthen the band around the lowest.
                    let most = if hz < 200.0 { 0.35 } else { 0.2 };
                    assert!((found / expected - 1.0).abs() < most, "{found}, {expected}");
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
