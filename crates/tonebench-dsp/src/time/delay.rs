//! Warm stereo echo.
//!
//! An original design. Repeats alternate between two stereo lines, so that
//! they can be panned to opposite sides without losing the input's own stereo
//! image. The loop darkens each repeat, removes rumble and saturates softly
//! like tape, which is what bounds it when feedback exceeds unity.

use std::f32::consts::{FRAC_PI_4, SQRT_2, TAU};

use super::{
    Mix, Swap, flush, log,
    memory::{Memory, lagrange, split},
    percent,
};
use crate::{Descriptor, Effect, Kind, ParamSpec, Ramp};

/// Left and right of the odd repeats, then of the even repeats.
type Frame = [f32; 4];

const MAX_MS: f32 = 2000.0;
const RUMBLE_HZ: f32 = 60.0;
/// Rate in Hz and depth in ms at full modulation: slow wow and fast flutter.
const WOW: (f32, f32) = (0.5, 2.0);
const FLUTTER: (f32, f32) = (5.3, 0.06);

const PARAMS: [ParamSpec; 6] = [
    log("time", "Time", "ms", [20.0, 420.0, MAX_MS]),
    percent("feedback", "Feedback", 110.0, 35.0),
    percent("mix", "Mix", 100.0, 25.0),
    log("tone", "Tone", "Hz", [800.0, 4000.0, 12_000.0]),
    percent("modulation", "Modulation", 100.0, 20.0),
    percent("spread", "Spread", 100.0, 80.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "delay",
    name: "Tape Echo",
    kind: Kind::Delay,
    about: "Tape-style echoes that grow darker and drift as they repeat.",
    inspired_by: None,
    params: &PARAMS,
    create: |rate| Box::new(Delay::new(rate)),
};

struct Delay {
    rate: f32,
    memory: Memory<Frame>,
    time: Swap<usize>,
    feedback: Ramp,
    mix: Mix,
    damping: Ramp,
    depth: Ramp,
    spread: Ramp,
    rumble: f32,
    low: Frame,
    rumble_state: Frame,
    wow: f32,
    flutter: f32,
}

impl Delay {
    fn new(rate: f32) -> Self {
        let ticks = (rate * 0.03) as u32;
        let longest = samples(MAX_MS + WOW.1 + FLUTTER.1, rate) + 4;
        Self {
            rate,
            memory: Memory::new(longest),
            time: Swap::new(samples(PARAMS[0].default, rate), (rate * 0.06) as u32),
            feedback: Ramp::new(PARAMS[1].default / 100.0, ticks),
            mix: Mix::new(PARAMS[2].default, ticks),
            damping: Ramp::new(one_pole(PARAMS[3].default, rate), ticks),
            depth: Ramp::new(PARAMS[4].default / 100.0, ticks),
            spread: Ramp::new(PARAMS[5].default / 100.0, ticks),
            rumble: one_pole(RUMBLE_HZ, rate),
            low: Frame::default(),
            rumble_state: Frame::default(),
            wow: 0.0,
            flutter: 0.0,
        }
    }

    /// Delay offset in samples from wow and flutter.
    fn wobble(&mut self) -> f32 {
        let depth = self.depth.tick() * self.rate / 1000.0;
        self.wow = (self.wow + WOW.0 / self.rate).fract();
        self.flutter = (self.flutter + FLUTTER.0 / self.rate).fract();
        if depth == 0.0 {
            return 0.0;
        }
        depth * (WOW.1 * (self.wow * TAU).sin() + FLUTTER.1 * (self.flutter * TAU).sin())
    }

    fn read(&self, delay: usize, offset: f32, gain: f32, frame: &mut Frame) {
        let (whole, fraction) = split(offset);
        let mut cells = [Frame::default(); 4];
        self.memory
            .read(0, delay.saturating_add_signed(whole + 2), &mut cells);
        for (cell, weight) in cells.into_iter().zip(lagrange(fraction)) {
            for (y, x) in frame.iter_mut().zip(cell) {
                *y += x * weight * gain;
            }
        }
    }

    /// Reads both lines and applies the loop's filters.
    fn repeats(&mut self) -> Frame {
        self.time.begin();
        let fade = self.time.tick();
        let offset = self.wobble();
        let mut frame = Frame::default();
        self.read(self.time.to, offset, fade, &mut frame);
        if fade < 1.0 {
            self.read(self.time.from, offset, 1.0 - fade, &mut frame);
        }
        let damping = self.damping.tick();
        for ((x, low), rumble) in frame
            .iter_mut()
            .zip(&mut self.low)
            .zip(&mut self.rumble_state)
        {
            *low = flush(*low + (*x - *low) * damping);
            *rumble = flush(*rumble + (*low - *rumble) * self.rumble);
            *x = *low - *rumble;
        }
        frame
    }
}

impl Effect for Delay {
    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            0 => self.time.set(samples(value, self.rate)),
            1 => self.feedback.set(value / 100.0),
            2 => self.mix.set(value),
            3 => self.damping.set(one_pole(value, self.rate)),
            4 => self.depth.set(value / 100.0),
            5 => self.spread.set(value / 100.0),
            _ => {}
        }
    }

    fn reset(&mut self) {
        self.memory.clear();
        self.time.snap();
        self.mix.snap();
        for ramp in [
            &mut self.feedback,
            &mut self.damping,
            &mut self.depth,
            &mut self.spread,
        ] {
            ramp.snap();
        }
        self.low = Frame::default();
        self.rumble_state = Frame::default();
        self.wow = 0.0;
        self.flutter = 0.0;
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let (mut pan, mut near, mut far) = (f32::NAN, 0.0, 0.0);
        for (l, r) in left.iter_mut().zip(right) {
            let [odd_l, odd_r, even_l, even_r] = self.repeats();

            let feedback = self.feedback.tick();
            let input = [
                *l + feedback * even_l,
                *r + feedback * even_r,
                feedback * odd_l,
                feedback * odd_r,
            ];
            self.memory.write(0, &[input.map(|x| flush(saturate(x)))]);
            self.memory.advance(1);

            // Equal-power panning of each repeat's middle; its sides narrow
            // as it moves outwards.
            let spread = self.spread.tick();
            if spread != pan {
                pan = spread;
                let (sin, cos) = (FRAC_PI_4 * (1.0 + spread)).sin_cos();
                (near, far) = (SQRT_2 * sin, SQRT_2 * cos);
            }
            let odd = 0.5 * (odd_l + odd_r);
            let even = 0.5 * (even_l + even_r);
            let side = 0.5 * (1.0 - spread) * (odd_l - odd_r + even_l - even_r);
            let (dry, wet) = self.mix.tick();
            *l = dry * *l + wet * (near * odd + far * even + side);
            *r = dry * *r + wet * (far * odd + near * even - side);
        }
    }
}

fn samples(ms: f32, rate: f32) -> usize {
    (ms * rate / 1000.0).round() as usize
}

/// Smoothing factor of a one-pole low-pass.
fn one_pole(hz: f32, rate: f32) -> f32 {
    1.0 - (-TAU * hz / rate).exp()
}

/// Soft limit at one with unity gain for quiet signals: a rational
/// approximation of tanh that reaches its limit, with zero slope, at three.
fn saturate(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}
