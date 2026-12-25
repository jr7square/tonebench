//! A tank of two springs.
//!
//! Waves on a spring are slower the closer they get to its transition frequency,
//! above which next to nothing passes, so every echo is a chirp. As in J. Parker,
//! "Efficient Dispersion Generation Structures for Spring Reverb Emulation",
//! EURASIP Journal on Advances in Signal Processing 2011, 646134, a chain of
//! stretched all-pass filters with a delay stands for a trip along the spring.
//! His suggestion to leave out the second, wide-band series of echoes, at least 30
//! dB lower, is followed. The amount of dispersion is not his but follows from the
//! equation of motion in J. Parker and S. Bilbao, "Spring Reverberation: A Physical
//! Perspective", DAFx-09.
//!
//! The tank is a 4AB3C1B, as in Fender's reissue of 1963's unit: two springs of 33
//! and 41 ms and a decay of 2.75 to 4 seconds ("Spring Reverb Tanks Explained &
//! Compared", music-electronics-forum.com/filedata/fetch?id=837607). Its
//! transition frequencies are not published. They are assumed near the 4 kHz that
//! J. Abel and D. Berners show for its smaller brother, US patent 8391504. All
//! were read in December 2026.

use std::array::from_fn;

use crate::one_pole::OnePole;
use crate::oversample::{Frame, flush};
use crate::{Coefficients, Svf};

/// Trips to the end and back, both springs, both channels.
const LANES: usize = 8;
type Lanes = [f32; LANES];

const SECTIONS: usize = 140;
/// Coefficient of the all-pass filters, fitted to the equation of motion.
const DISPERSION: f64 = 0.66;
/// Seconds for a low note from one end to the other.
const TRIP: [f64; 2] = [0.033, 0.041];
/// Where waves become slowest, in hertz.
const TRANSITION: [f64; 2] = [3900.0, 4250.0];
/// Seconds to fall by 60 dB: the middle of the tank's range.
const DECAY: f64 = 3.2;
/// Treble needs longer for a trip, so it has to lose more on each for all of it to
/// fade together, as it is assumed to. Corner of a low-pass filter that does so.
const DAMPING: f32 = 7500.0;
/// The poles of a Butterworth filter of eighth order.
const STEEP: [f32; 4] = [0.5098, 0.6013, 0.9, 2.5629];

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
    lengths: [usize; 2],
    loss: [f32; 2],
    damping: f32,
    damped: Lanes,
    top: [Coefficients; 4],
    steep: [[Svf; 4]; 2],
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
        let lengths: [usize; 2] =
            from_fn(|i| (TRIP[i] * precise - chain(stretch[i])).round() as usize);
        Self {
            rows: vec![[[0.0; LANES]; SECTIONS]; whole],
            row: 0,
            fraction: from_fn(|lane| fraction[lane / 2 % 2]),
            before: Box::new([[[0.0; LANES]; 2]; SECTIONS]),
            line: vec![[0.0; LANES]; lengths[1].next_power_of_two()],
            at: 0,
            lengths,
            loss: TRIP.map(|trip| 10.0_f64.powf(-3.0 * trip / DECAY) as f32),
            damping: OnePole::coefficient(DAMPING, rate),
            damped: [0.0; LANES],
            top: STEEP.map(|q| Coefficients::low_pass(TRANSITION[1] as f32, q, rate)),
            steep: [[Svf::default(); 4]; 2],
        }
    }

    pub(super) fn reset(&mut self) {
        self.rows.fill([[0.0; LANES]; SECTIONS]);
        self.before.fill([[0.0; LANES]; 2]);
        self.line.fill([0.0; LANES]);
        self.damped = [0.0; LANES];
        self.steep = [[Svf::default(); 4]; 2];
    }

    #[inline]
    pub(super) fn tick(&mut self, input: Frame) -> Frame {
        let x = self.trips(input);
        // The springs are assumed to pull in opposite directions, so that their bass
        // does not add up.
        from_fn(|i| {
            self.steep[i]
                .iter_mut()
                .zip(&self.top)
                .fold(x[i] - x[i + 2], |y, (filter, top)| filter.tick(top, y))
        })
    }

    /// What arrives at the ends.
    #[inline]
    fn trips(&mut self, input: Frame) -> Lanes {
        let mask = self.line.len() - 1;
        // Lanes: forth on both springs, left and right of each, then back.
        let mut x: Lanes = from_fn(|lane| {
            let length = self.lengths[lane / 2 % 2];
            self.line[self.at.wrapping_sub(length) & mask][lane]
        });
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
        self.line[self.at & mask] = from_fn(|lane| {
            let loss = self.loss[lane / 2 % 2];
            // What arrives at one end sets out from the other.
            let back = loss * kept[(lane + 4) % LANES];
            flush(if lane < 4 {
                input[lane % 2] + back
            } else {
                back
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
}
