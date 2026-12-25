//! A tank of two springs.
//!
//! Waves on a spring are slower the closer they get to its transition frequency,
//! above which next to nothing passes, so every echo is a chirp. As in J. Parker,
//! "Efficient Dispersion Generation Structures for Spring Reverb Emulation",
//! EURASIP Journal on Advances in Signal Processing 2011, 646134, a chain of
//! stretched all-pass filters with a delay stands for a trip along the spring. The
//! amount of dispersion is not his but follows from the equation of motion in J.
//! Parker and S. Bilbao, "Spring Reverberation: A Physical Perspective", DAFx-09.
//!
//! The tank is a 4AB3C1B, as in Fender's reissue of 1963's unit: two springs of 33
//! and 41 ms and a decay of 2.75 to 4 seconds ("Spring Reverb Tanks Explained &
//! Compared", music-electronics-forum.com/filedata/fetch?id=837607).
//!
//! What a tank sounds like was measured on a real one, an Accutronics 4EB2C1B, from
//! 1122 notes played through it (M. Martinez Ramirez, E. Benetos, J. Reiss, "Modeling
//! plate and spring reverberation using a DSP-informed deep neural network",
//! zenodo.org/records/3746119, CC BY 4.0). Its answer to a click shows:
//! - chirps that bend towards a transition frequency of about 6.5 kHz;
//! - a level that falls by 6 dB per octave from 300 Hz on;
//! - a wash of noise that fills the time between the chirps at once, and echoes that
//!   blur into it: after 0.4 s hardly one stands out. Waves are scattered all along a
//!   spring. A small network of delays stands for the first of it, and two all-pass
//!   filters on the way back blur each echo a little more than the one before;
//! - a tail in which no note stands out. A network of so few delays would whistle if
//!   it rang for long, so this one is short and leaves the tail to the springs.
//!
//! The dimensions of the two tanks differ, so only these traits were taken over.
//!
//! All sources were read in December 2026.

use std::array::from_fn;

use crate::one_pole::OnePole;
use crate::oversample::{Frame, flush};
use crate::{Coefficients, Svf};

/// Trips to the end and back, both springs, both channels.
const LANES: usize = 8;
type Lanes = [f32; LANES];
/// One for each side of the first spring, then of the second.
type Lanes4 = [usize; 4];

const SECTIONS: usize = 222;
/// Coefficient of the all-pass filters, fitted to the equation of motion.
const DISPERSION: f64 = 0.66;
/// Seconds for a low note from one end to the other.
const TRIP: [f64; 2] = [0.033, 0.041];
/// Left and right have a tank each, and no two are quite alike.
const TANKS: [[f64; 2]; 2] = [[1.0, 1.0], [1.031, 0.973]];
/// Where waves become slowest, in hertz.
const TRANSITION: [f64; 2] = [6400.0, 6750.0];
/// Seconds to fall by 60 dB: the middle of the tank's range.
const DECAY: f64 = 3.2;
/// Treble needs longer for a trip, so it has to lose more on each for all of it to
/// fade together, as it is assumed to. Corner of a low-pass filter that does so.
const DAMPING: f32 = 7500.0;
/// Next to nothing is left above, although the filters would let it through.
const TOP: f32 = 5600.0;
/// From here on the level falls, and what brings it back to about one at 1 kHz.
const TILT: f32 = 300.0;
const GAIN: f32 = 3.5;
/// The poles of a Butterworth filter of eighth order.
const STEEP: [f32; 4] = [0.5098, 0.6013, 0.9, 2.5629];

/// Lines of the wash, half of them for each side.
const LINES: usize = 8;
/// Their lengths in seconds.
const SCATTER: [f64; LINES] = [
    0.009_31, 0.013_27, 0.017_93, 0.023_11, 0.029_47, 0.035_83, 0.041_57, 0.047_29,
];
/// Seconds in which the wash falls by 60 dB, and the corner of what it loses besides.
/// How long, how much and from where on, and the blur below, are fitted to the real
/// tank's echoes and to how even its tail is.
const WASH_DECAY: f64 = 0.4;
const WASH_DAMPING: f32 = 14_000.0;
/// How much is scattered.
const WASH: f32 = 0.45;
/// Long waves hardly notice what scatters short ones.
const WASH_FROM: f32 = 2600.0;

/// Seconds that the all-pass filters hold back what they blur, for each side and
/// spring, and how much they do.
const BLUR: [[f64; 4]; 2] = [
    [0.001_24, 0.001_32, 0.001_48, 0.001_40],
    [0.002_84, 0.002_68, 0.003_16, 0.003_32],
];
const BLURRED: f32 = 0.3;

/// Scattered waves: a network of delays with a Householder matrix between them.
struct Wash {
    line: Vec<[f32; LINES]>,
    at: usize,
    lengths: [usize; LINES],
    loss: [f32; LINES],
    damping: f32,
    damped: [f32; LINES],
}

impl Wash {
    fn new(rate: f32) -> Self {
        let lengths = SCATTER.map(|seconds| (seconds * f64::from(rate)).round() as usize);
        Self {
            line: vec![[0.0; LINES]; lengths[LINES - 1].next_power_of_two()],
            at: 0,
            lengths,
            loss: SCATTER.map(|seconds| 10.0_f64.powf(-3.0 * seconds / WASH_DECAY) as f32),
            damping: OnePole::coefficient(WASH_DAMPING, rate),
            damped: [0.0; LINES],
        }
    }

    fn reset(&mut self) {
        self.line.fill([0.0; LINES]);
        self.damped = [0.0; LINES];
    }

    #[inline]
    fn tick(&mut self, input: [f32; LINES]) -> Frame {
        let mask = self.line.len() - 1;
        let late: [f32; LINES] =
            from_fn(|i| self.line[self.at.wrapping_sub(self.lengths[i]) & mask][i]);
        let change: [f32; LINES] = from_fn(|i| self.damping * (late[i] - self.damped[i]));
        let kept: [f32; LINES] = from_fn(|i| self.damped[i] + change[i]);
        self.damped = from_fn(|i| flush(kept[i] + change[i]));
        let kept: [f32; LINES] = from_fn(|i| self.loss[i] * kept[i]);
        let shared = kept.iter().sum::<f32>() * 2.0 / LINES as f32;
        self.line[self.at & mask] = from_fn(|i| flush(input[i] + kept[i] - shared));
        self.at = self.at.wrapping_add(1);
        from_fn(|side| late[side] - late[side + 2] + late[side + 4] - late[side + 6])
    }
}

/// All-pass filters, one after the other.
struct Blur {
    line: Vec<[[f32; 4]; 2]>,
    at: usize,
    lengths: [Lanes4; 2],
}

impl Blur {
    fn new(rate: f32) -> Self {
        let lengths = BLUR.map(|filter| filter.map(|s| (s * f64::from(rate)).round() as usize));
        let longest = lengths.as_flattened().iter().max().map_or(1, |n| n + 1);
        Self {
            line: vec![[[0.0; 4]; 2]; longest.next_power_of_two()],
            at: 0,
            lengths,
        }
    }

    fn reset(&mut self) {
        self.line.fill([[0.0; 4]; 2]);
    }

    #[inline]
    fn tick(&mut self, mut x: [f32; 4]) -> [f32; 4] {
        let mask = self.line.len() - 1;
        for (n, lengths) in self.lengths.iter().enumerate() {
            let late: [f32; 4] =
                from_fn(|i| self.line[self.at.wrapping_sub(lengths[i]) & mask][n][i]);
            let kept: [f32; 4] = from_fn(|i| flush(x[i] - BLURRED * late[i]));
            self.line[self.at & mask][n] = kept;
            x = from_fn(|i| late[i] + BLURRED * kept[i]);
        }
        self.at = self.at.wrapping_add(1);
        x
    }
}

pub(super) struct Springs {
    /// One row of all sections for every sample of the stretched delays.
    rows: Vec<[Lanes; SECTIONS]>,
    row: usize,
    /// First-order all-pass filters for the fractions of the stretch: input before
    /// and output before.
    fraction: Lanes,
    before: Box<[[Lanes; 2]; SECTIONS]>,
    /// What is on its way, without its dispersion.
    line: Vec<Lanes>,
    at: usize,
    lengths: [usize; LANES],
    loss: [f32; 2],
    damping: f32,
    damped: Lanes,
    blur: Blur,
    top: [Coefficients; 4],
    steep: [[Svf; 4]; 2],
    wash: Wash,
    /// Bass on its way into the wash, of each spring.
    long: (f32, [OnePole; 2]),
    tilt: (f32, OnePole),
}

impl Springs {
    pub(super) fn new(rate: f32) -> Self {
        let precise = f64::from(rate);
        let stretch = TRANSITION.map(|hz| precise / (2.0 * hz));
        let whole = ((stretch[1] - 0.5) as usize).max(1);
        let fraction = stretch.map(|k| {
            let rest = k - whole as f64;
            ((1.0 - rest) / (1.0 + rest)) as f32
        });
        // The chain delays low notes too.
        let chain = |k: f64| SECTIONS as f64 * k * (1.0 - DISPERSION) / (1.0 + DISPERSION);
        let blur = Blur::new(rate);
        let lengths: [usize; LANES] = from_fn(|lane| {
            let (side, spring) = (lane % 2, lane / 2 % 2);
            let trip = TRIP[spring] * TANKS[side][spring] * precise;
            let length = (trip - chain(stretch[spring])).round() as usize;
            // Being blurred takes time.
            if lane < 4 {
                length
            } else {
                length - blur.lengths[0][lane % 4] - blur.lengths[1][lane % 4]
            }
        });
        let longest = lengths.iter().fold(0, |most, length| most.max(*length));
        Self {
            rows: vec![[[0.0; LANES]; SECTIONS]; whole],
            row: 0,
            fraction: from_fn(|lane| fraction[lane / 2 % 2]),
            before: Box::new([[[0.0; LANES]; 2]; SECTIONS]),
            line: vec![[0.0; LANES]; longest.next_power_of_two()],
            at: 0,
            lengths,
            loss: TRIP.map(|trip| 10.0_f64.powf(-3.0 * trip / DECAY) as f32),
            damping: OnePole::coefficient(DAMPING, rate),
            damped: [0.0; LANES],
            blur,
            top: STEEP.map(|q| Coefficients::low_pass(TOP, q, rate)),
            steep: [[Svf::default(); 4]; 2],
            wash: Wash::new(rate),
            long: (OnePole::coefficient(WASH_FROM, rate), Default::default()),
            tilt: (OnePole::coefficient(TILT, rate), OnePole::default()),
        }
    }

    pub(super) fn reset(&mut self) {
        self.rows.fill([[0.0; LANES]; SECTIONS]);
        self.before.fill([[0.0; LANES]; 2]);
        self.line.fill([0.0; LANES]);
        self.damped = [0.0; LANES];
        self.blur.reset();
        self.steep = [[Svf::default(); 4]; 2];
        self.wash.reset();
        self.long.1 = Default::default();
        self.tilt.1 = OnePole::default();
    }

    #[inline]
    pub(super) fn tick(&mut self, input: Frame) -> Frame {
        let x = self.trips(input);
        let [first, second] = &mut self.long.1;
        let [a, b] = [
            first.high(self.long.0, [x[0], x[1]]),
            second.high(self.long.0, [x[2], x[3]]),
        ];
        let short = [a[0], a[1], b[0], b[1]];
        let wash = self.wash.tick(from_fn(|i| short[i % 4]));
        // The springs are assumed to pull in opposite directions, so that their bass
        // does not add up.
        let heard: Frame = from_fn(|i| {
            self.steep[i]
                .iter_mut()
                .zip(&self.top)
                .fold(x[i] - x[i + 2] + WASH * wash[i], |y, (filter, top)| {
                    filter.tick(top, y)
                })
        });
        self.tilt.1.low(self.tilt.0, heard).map(|x| GAIN * x)
    }

    /// What arrives at the ends.
    #[inline]
    fn trips(&mut self, input: Frame) -> Lanes {
        let mask = self.line.len() - 1;
        // Lanes: forth on both springs, left and right of each, then back.
        let mut x: Lanes =
            from_fn(|lane| self.line[self.at.wrapping_sub(self.lengths[lane]) & mask][lane]);
        let a = DISPERSION as f32;
        let rest = 1.0 - a * a;
        let row = &mut self.rows[self.row];
        for (cell, before) in row.iter_mut().zip(self.before.iter_mut()) {
            let late: Lanes =
                from_fn(|i| self.fraction[i] * (cell[i] - before[1][i]) + before[0][i]);
            before[0] = *cell;
            before[1] = late;
            *cell = from_fn(|i| x[i] - a * late[i]);
            x = from_fn(|i| a * x[i] + rest * late[i]);
        }
        self.row = (self.row + 1) % self.rows.len();
        let change: Lanes = from_fn(|i| self.damping * (x[i] - self.damped[i]));
        let kept: Lanes = from_fn(|i| self.damped[i] + change[i]);
        self.damped = from_fn(|i| flush(kept[i] + change[i]));
        let blurred = self.blur.tick(from_fn(|i| kept[i]));
        self.line[self.at & mask] = from_fn(|lane| {
            let loss = self.loss[lane / 2 % 2];
            // What arrives at one end sets out from the other.
            flush(if lane < 4 {
                input[lane % 2] + loss * kept[lane + 4]
            } else {
                loss * blurred[lane - 4]
            })
        });
        self.at = self.at.wrapping_add(1);
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATES: [f32; 4] = [44_100.0, 48_000.0, 96_000.0, 192_000.0];

    /// Seconds after which a short burst around a frequency arrives first, for each
    /// spring by itself.
    fn arrival(hz: f64, spring: usize, rate: f32) -> f64 {
        let mut springs = Springs::new(rate);
        springs.loss = [0.0; 2];
        let period = f64::from(rate) / hz;
        let len = (0.006 * f64::from(rate)).max(period) as usize;
        let (mut sum, mut weight) = (0.0, 0.0);
        for n in 0..(0.17 * rate) as usize {
            let phase = std::f64::consts::TAU * n as f64 / period;
            let window = (std::f64::consts::PI * n as f64 / len as f64).sin().powi(2);
            let x = if n < len {
                (window * phase.sin()) as f32
            } else {
                0.0
            };
            let power = f64::from(springs.trips([x; 2])[2 * spring]).powi(2);
            sum += power * n as f64;
            weight += power;
        }
        (sum / weight - 0.5 * len as f64) / f64::from(rate)
    }

    /// Time for a trip relative to that of the lowest notes, from the equation of
    /// motion of a thin helix: w = u (1 - u²) / √(1 + u²).
    fn exact(share: f64) -> f64 {
        let w = |u: f64| u * (1.0 - u * u) / (1.0 + u * u).sqrt();
        let top = ((17.0_f64.sqrt() - 3.0) / 4.0).sqrt();
        let (mut low, mut high) = (0.0, top);
        for _ in 0..50 {
            let middle = 0.5 * (low + high);
            if w(middle) < share * w(top) {
                low = middle;
            } else {
                high = middle;
            }
        }
        2e-6 / (w(low + 1e-6) - w(low - 1e-6))
    }

    #[test]
    fn chirps_follow_the_equation_of_motion() {
        for rate in RATES {
            for spring in 0..2 {
                for share in [0.1, 0.3, 0.5, 0.7, 0.8, 0.9] {
                    let found = arrival(share * TRANSITION[spring], spring, rate);
                    let error = found / (TRIP[spring] * exact(share)) - 1.0;
                    println!("{rate} {spring} {share}: {:.1} %", 100.0 * error);
                    assert!(error.abs() < 0.15, "{error} at {share}, {rate}");
                }
            }
        }
    }

    #[test]
    fn decay_is_that_of_the_tank() {
        for rate in RATES {
            let mut springs = Springs::new(rate);
            let output: Vec<f32> = (0..(4.0 * rate) as usize)
                .map(|n| springs.tick([if n == 0 { 1.0 } else { 0.0 }; 2])[0])
                .collect();
            let level = |start: f32| {
                let from = (start * rate) as usize;
                let part = &output[from..from + rate as usize];
                10.0 * part.iter().map(|x| x * x).sum::<f32>().log10()
            };
            let decay = 60.0 * 2.0 / (level(0.5) - level(2.5));
            println!("{rate}: {decay:.2} s");
            assert!((2.75..4.0).contains(&decay), "{decay}");
        }
    }

    fn click(rate: f32, seconds: f32) -> [Vec<f32>; 2] {
        let mut springs = Springs::new(rate);
        let output: Vec<Frame> = (0..(seconds * rate) as usize)
            .map(|n| springs.tick([if n == 0 { 1.0 } else { 0.0 }; 2]))
            .collect();
        [0, 1].map(|side| output.iter().map(|x| x[side]).collect())
    }

    /// How far single echoes rise above the rest between 0.4 and 0.9 s, around 1.5 kHz.
    /// Those of the real tank do by 4 dB.
    #[test]
    fn late_echoes_blur() {
        for rate in [44_100.0, 96_000.0] {
            for output in click(rate, 0.9) {
                let band = [
                    Coefficients::high_pass(1150.0, 0.7, rate),
                    Coefficients::low_pass(1950.0, 0.7, rate),
                ];
                let mut states = [Svf::default(); 2];
                let heard: Vec<f32> = output
                    .iter()
                    .map(|x| {
                        states
                            .iter_mut()
                            .zip(&band)
                            .fold(*x, |x, (f, c)| f.tick(c, x))
                    })
                    .collect();
                let late = &heard[(0.4 * rate) as usize..];
                let mut levels: Vec<f32> = late
                    .chunks_exact((0.004 * rate) as usize)
                    .map(|part| 10.0 * part.iter().map(|x| x * x).sum::<f32>().log10())
                    .collect();
                // What the decay does to them.
                let (count, fall) = (levels.len() as f32, 60.0 * 0.004 / 2.7);
                for (n, level) in levels.iter_mut().enumerate() {
                    *level += fall * (n as f32 - 0.5 * count);
                }
                levels.sort_by(f32::total_cmp);
                let peaks = levels[levels.len() * 95 / 100] - levels[levels.len() / 2];
                println!("{rate}: {peaks:.1} dB");
                assert!(peaks < 6.0, "{peaks} dB");
            }
        }
    }

    /// The tail has no notes of its own. The mean square of its spectrum's power, over
    /// the square of its mean, is 2 for noise, 4 for the real tank and high for a few
    /// notes that ring.
    #[test]
    fn the_tail_does_not_whistle() {
        const SPAN: usize = 80;
        let rate = 44_100.0;
        for output in click(rate, 1.05) {
            let tail = &output[(0.25 * rate) as usize..];
            let len = tail.len() as f64;
            let power: Vec<f64> = (0..1200)
                .map(|n| {
                    let step = std::f64::consts::TAU * (400.0 + n as f64 * 1.25) / f64::from(rate);
                    let mut sum = [0.0; 2];
                    for (i, x) in tail.iter().enumerate() {
                        let window = (std::f64::consts::PI * i as f64 / len).sin().powi(2);
                        let (sin, cos) = (step * i as f64).sin_cos();
                        sum[0] += f64::from(*x) * window * cos;
                        sum[1] += f64::from(*x) * window * sin;
                    }
                    sum[0].powi(2) + sum[1].powi(2)
                })
                .collect();
            let ratios = power.windows(SPAN).map(|part| {
                let mean = part.iter().sum::<f64>() / SPAN as f64;
                (part[SPAN / 2] / mean).powi(2)
            });
            let evenness = ratios.sum::<f64>() / (power.len() - SPAN + 1) as f64;
            println!("{evenness:.2}");
            assert!(evenness < 5.0, "{evenness}");
        }
    }
}
