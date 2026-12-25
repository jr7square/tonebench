//! Tape past its heads, or charge through a chip: a signal carried by something
//! that moves, faster or slower.
//!
//! Every sample is stored with its place on the medium. A head plays whatever
//! has got as far as itself, so a change of speed bends the pitch of what is
//! already on its way, as it does in the originals.

use std::array::from_fn;

use crate::oversample::Frame;
use crate::time::memory::lagrange;

pub(super) struct Medium {
    cells: Vec<Frame>,
    places: Vec<f64>,
    /// Samples written since the last clear.
    written: usize,
    /// How far the medium has moved.
    now: f64,
}

/// Where a playback head last was: samples since the last clear.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Head(usize);

impl Medium {
    /// With room for a delay of so many samples.
    pub(super) fn new(longest: f32) -> Self {
        let len = (longest as usize + 8).next_power_of_two();
        // Writing through `black_box` maps the pages now, not on the audio thread.
        let (mut cells, mut places) = (vec![Frame::default(); len], vec![0.0; len]);
        std::hint::black_box(&mut cells).fill([0.0; 2]);
        std::hint::black_box(&mut places).fill(0.0);
        Self {
            cells,
            places,
            written: 0,
            now: 0.0,
        }
    }

    /// Heads must be reset too.
    pub(super) fn clear(&mut self) {
        self.written = 0;
        self.now = 0.0;
    }

    /// Moves the medium on. Comes first in every sample.
    #[inline]
    pub(super) fn advance(&mut self, distance: f32) {
        self.now += f64::from(distance);
    }

    /// Records at a place `ahead` of where recording at zero would be. That may
    /// change, but only by less than the medium moves.
    #[inline]
    pub(super) fn write(&mut self, ahead: f32, x: Frame) {
        let at = self.written & (self.cells.len() - 1);
        self.cells[at] = x;
        self.places[at] = self.now + f64::from(ahead);
        self.written += 1;
    }

    /// Plays what was recorded `behind`.
    #[inline]
    pub(super) fn read(&self, head: &mut Head, behind: f32) -> Frame {
        let mask = self.cells.len() - 1;
        let target = self.now - f64::from(behind);
        head.0 = head.0.max(self.written.saturating_sub(mask));
        while head.0 + 3 < self.written && self.places[(head.0 + 1) & mask] <= target {
            head.0 += 1;
        }
        let k = head.0;
        let place = self.places[k & mask];
        if k == 0 || k + 2 >= self.written || target < place {
            return [0.0; 2];
        }
        let step = self.places[(k + 1) & mask] - place;
        let share = (((target - place) / step) as f32).clamp(0.0, 1.0);
        let weights = lagrange(1.0 - share);
        from_fn(|channel| {
            (0..4)
                .map(|i| weights[i] * self.cells[(k + i - 1) & mask][channel])
                .sum()
        })
    }
}

/// How unevenly tape runs: slow drift, and once around for each of two wheels.
pub(super) struct Flutter {
    rate: f32,
    seed: u32,
    drift: [f32; 2],
    share: f32,
    scale: f32,
    wheels: [(crate::lfo::Lfo, f32, f32); 2],
}

impl Flutter {
    /// The usual size of the drift below 1 Hz, then rate in hertz and depth of
    /// both wheels. All as shares of the speed.
    pub(super) fn new(rate: f32, drift: f32, wheels: [(f32, f32); 2]) -> Self {
        let share = 1.0 - (-std::f32::consts::TAU / rate).exp();
        Self {
            rate,
            seed: 1,
            drift: [0.0; 2],
            share,
            // Of even noise through two equal filters.
            scale: drift * (12.0 / share).sqrt(),
            wheels: wheels.map(|(hz, depth)| (crate::lfo::Lfo::default(), hz, depth)),
        }
    }

    pub(super) fn reset(&mut self) {
        self.seed = 1;
        self.drift = [0.0; 2];
        self.wheels
            .iter_mut()
            .for_each(|wheel| wheel.0 = crate::lfo::Lfo::default());
    }

    /// The speed's deviation from one.
    #[inline]
    pub(super) fn tick(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        let noise = self.seed as f32 / u32::MAX as f32 - 0.5;
        self.drift[0] += self.share * (noise - self.drift[0]);
        self.drift[1] += self.share * (self.drift[0] - self.drift[1]);
        let mut sum = self.scale * self.drift[1];
        for (lfo, hz, depth) in &mut self.wheels {
            lfo.tick(*hz, self.rate);
            sum += *depth * lfo.sine(0.0);
        }
        sum.clamp(-0.02, 0.02)
    }
}

/// Magnetisation of tape: the error function, as is usual (J. Pakarinen et al. in
/// "DAFX: Digital Audio Effects", 2nd ed., 2011, as quoted by J. Downing and C.
/// Terjesen, see `parabola.rs`). Approximation 7.1.26 of Abramowitz and Stegun.
pub(super) fn magnetise(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
    let poly = [
        0.254_829_592,
        -0.284_496_736,
        1.421_413_741,
        -1.453_152_027,
        1.061_405_429,
    ];
    let sum = poly.iter().rev().fold(0.0, |sum, c| (sum + c) * t);
    (1.0 - sum * (-x * x).exp()).copysign(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heads_play_what_reaches_them() {
        // An impulse on a medium that changes from slow to fast on its way.
        let mut medium = Medium::new(3000.0);
        let mut head = Head::default();
        let mut found = None;
        for n in 0..4000 {
            medium.advance(if n < 500 { 1e-3 } else { 2e-3 });
            if medium.read(&mut head, 1.0)[0] > 0.4 {
                found.get_or_insert(n);
            }
            medium.write(0.0, [if (98..=102).contains(&n) { 1.0 } else { 0.0 }; 2]);
        }
        // 0.4 of the way slowly, then 0.6 in 300 samples.
        assert!(
            found.is_some_and(|n: i32| (n - 799).abs() <= 3),
            "{found:?}"
        );
    }

    #[test]
    fn flutter_is_as_deep_as_asked_at_every_rate() {
        for rate in [44_100.0, 192_000.0] {
            let mut flutter = Flutter::new(rate, 1e-3, [(1.0, 0.0); 2]);
            let len = (rate * 120.0) as usize;
            let sum: f32 = (0..len).map(|_| flutter.tick().powi(2)).sum::<f32>();
            let size = (sum / len as f32).sqrt();
            assert!((4e-4..2.5e-3).contains(&size), "{size} at {rate}");
        }
    }

    #[test]
    fn magnetisation_is_the_error_function() {
        for (x, y) in [
            (0.0, 0.0),
            (0.5, 0.520_499_9),
            (-1.0, -0.842_700_8),
            (2.0, 0.995_322_3),
        ] {
            assert!((magnetise(x) - y).abs() < 1e-6, "{x}");
        }
    }
}
