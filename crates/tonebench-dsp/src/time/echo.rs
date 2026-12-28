//! Clean digital delays: straight, from side to side, and two at once.
//!
//! An original design. Unlike the tape echo, repeats stay as they were played
//! apart from two gentle filters, and nothing bends them until they are louder
//! than full scale.

use std::f32::consts::{FRAC_PI_4, SQRT_2, TAU};

use super::{
    Duck, Mix, Swap, flush, log,
    memory::{Memory, lagrange, split},
    percent,
};
use crate::{Descriptor, Effect, Kind, ParamSpec, Ramp, Taper, lfo::Lfo};

type Frame = [f32; 2];

const MAX_MS: f32 = 2000.0;
/// Largest share of two repeats that the first one of a pair takes.
const MAX_SWING: f32 = 0.75;
/// Rate in Hz and depth in ms at full modulation.
const DRIFT: (f32, f32) = (0.55, 2.2);

const TIME: ParamSpec = log("time", "Time", "ms", [20.0, 450.0, MAX_MS]);
const FEEDBACK: ParamSpec = percent("feedback", "Feedback", 100.0, 40.0);
const LOW_CUT: ParamSpec = log("low_cut", "Low Cut", "Hz", [20.0, 90.0, 1000.0]);
const TONE: ParamSpec = log("tone", "Tone", "Hz", [1000.0, 7000.0, 18_000.0]);
const MODULATION: ParamSpec = percent("modulation", "Modulation", 100.0, 15.0);
const WIDTH: ParamSpec = percent("width", "Width", 100.0, 100.0);
const MIX: ParamSpec = percent("mix", "Mix", 100.0, 28.0);

/// Where the two lines get their sound from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    /// Each from its own side.
    Straight,
    /// The second from the first, and the other way round.
    PingPong,
    /// Both from the middle, with a time of their own.
    Dual,
}

struct Voice {
    route: Route,
    params: &'static [ParamSpec],
}

static DIGITAL_VOICE: Voice = Voice {
    route: Route::Straight,
    params: &[
        TIME,
        FEEDBACK,
        LOW_CUT,
        TONE,
        MODULATION,
        percent("duck", "Duck", 100.0, 0.0),
        MIX,
    ],
};

pub(super) const DIGITAL: Descriptor = Descriptor {
    id: "digital",
    name: "Digital Delay",
    kind: Kind::Delay,
    about: "Clear repeats that stay the way you played them. Sync it to a dotted eighth for \
            rhythmic parts; Duck keeps them out of the way while you play.",
    inspired_by: None,
    params: DIGITAL_VOICE.params,
    create: |rate| Box::new(Echo::new(&DIGITAL_VOICE, rate)),
};

static PING_PONG_VOICE: Voice = Voice {
    route: Route::PingPong,
    params: &[
        TIME,
        percent("feedback", "Feedback", 100.0, 55.0),
        ParamSpec {
            id: "swing",
            name: "Swing",
            unit: "%",
            min: 50.0,
            max: 100.0 * MAX_SWING,
            default: 50.0,
            taper: Taper::Linear,
        },
        WIDTH,
        TONE,
        MODULATION,
        MIX,
    ],
};

pub(super) const PING_PONG: Descriptor = Descriptor {
    id: "ping_pong",
    name: "Ping Pong",
    kind: Kind::Delay,
    about: "Repeats bounce between left and right. Swing makes them gallop. Run it in stereo.",
    inspired_by: None,
    params: PING_PONG_VOICE.params,
    create: |rate| Box::new(Echo::new(&PING_PONG_VOICE, rate)),
};

static DUAL_VOICE: Voice = Voice {
    route: Route::Dual,
    params: &[
        ParamSpec {
            name: "Left",
            default: 375.0,
            ..TIME
        },
        ParamSpec {
            id: "time_right",
            name: "Right",
            default: 500.0,
            ..TIME
        },
        FEEDBACK,
        TONE,
        MODULATION,
        WIDTH,
        MIX,
    ],
};

pub(super) const DUAL: Descriptor = Descriptor {
    id: "dual_delay",
    name: "Dual Delay",
    kind: Kind::Delay,
    about: "Two delays side by side, each with its own time. A dotted eighth on the left and \
            a quarter on the right weave the pattern of countless worship songs.",
    inspired_by: None,
    params: DUAL_VOICE.params,
    create: |rate| Box::new(Echo::new(&DUAL_VOICE, rate)),
};

struct Echo {
    voice: &'static Voice,
    rate: f32,
    memory: Memory<Frame>,
    /// Set by the controls, in milliseconds and as a share.
    time: Frame,
    swing: f32,
    delays: Swap<[usize; 2]>,
    feedback: Ramp,
    mix: Mix,
    /// Coefficients of the one-pole filters.
    bass: Ramp,
    treble: Ramp,
    depth: Ramp,
    width: Ramp,
    duck: Duck,
    drift: Lfo,
    low: Frame,
    rumble: Frame,
}

impl Echo {
    fn new(voice: &'static Voice, rate: f32) -> Self {
        let ticks = (rate * 0.03) as u32;
        let default = |id: &str, otherwise: f32| {
            let spec = voice.params.iter().find(|spec| spec.id == id);
            spec.map_or(otherwise, |spec| spec.default)
        };
        let longest = if voice.route == Route::PingPong {
            2.0 * MAX_SWING * MAX_MS
        } else {
            MAX_MS
        };
        let left = default("time", 0.0);
        let mut echo = Self {
            voice,
            rate,
            memory: Memory::new(((longest + DRIFT.1) * rate / 1000.0) as usize + 8),
            time: [left, default("time_right", left)],
            swing: default("swing", 50.0) / 100.0,
            delays: Swap::new([1; 2], (rate * 0.06) as u32),
            feedback: Ramp::new(default("feedback", 0.0) / 100.0, ticks),
            mix: Mix::new(default("mix", 0.0), ticks),
            bass: Ramp::new(one_pole(default("low_cut", 90.0), rate), ticks),
            treble: Ramp::new(one_pole(default("tone", 7000.0), rate), ticks),
            depth: Ramp::new(default("modulation", 0.0) / 100.0, ticks),
            width: Ramp::new(default("width", 100.0) / 100.0, ticks),
            duck: Duck::new(default("duck", 0.0), rate),
            drift: Lfo::default(),
            low: Frame::default(),
            rumble: Frame::default(),
        };
        echo.set_delays();
        echo.delays.snap();
        echo
    }

    fn set_delays(&mut self) {
        let [left, right] = self.time;
        let times = match self.voice.route {
            Route::Straight => [left; 2],
            Route::Dual => [left, right],
            Route::PingPong => [2.0 * left * self.swing, 2.0 * left * (1.0 - self.swing)],
        };
        self.delays
            .set(times.map(|ms| (ms * self.rate / 1000.0).round() as usize));
    }

    #[inline]
    fn read(&self, delays: [usize; 2], offsets: Frame, gain: f32, out: &mut Frame) {
        for (channel, y) in out.iter_mut().enumerate() {
            let (whole, fraction) = split(offsets[channel]);
            let mut cells = [Frame::default(); 4];
            let oldest = delays[channel].saturating_add_signed(whole + 2);
            self.memory.read(0, oldest, &mut cells);
            for (cell, weight) in cells.iter().zip(lagrange(fraction)) {
                *y += gain * weight * cell[channel];
            }
        }
    }

    /// The next sample of both lines, filtered.
    #[inline]
    fn repeats(&mut self) -> Frame {
        self.delays.begin();
        let fade = self.delays.tick();
        // The sides drift apart by a quarter of a cycle.
        self.drift.tick(DRIFT.0, self.rate);
        let depth = self.depth.tick() * DRIFT.1 * self.rate / 1000.0;
        let offsets = [0.0, 0.25].map(|side| depth * self.drift.sine(side));
        let mut frame = Frame::default();
        self.read(self.delays.to, offsets, fade, &mut frame);
        if fade < 1.0 {
            self.read(self.delays.from, offsets, 1.0 - fade, &mut frame);
        }
        let (bass, treble) = (self.bass.tick(), self.treble.tick());
        for (channel, x) in frame.iter_mut().enumerate() {
            let low = &mut self.low[channel];
            *low = flush(*low + (*x - *low) * treble);
            let rumble = &mut self.rumble[channel];
            *rumble = flush(*rumble + (*low - *rumble) * bass);
            *x = *low - *rumble;
        }
        frame
    }
}

impl Effect for Echo {
    fn set_param(&mut self, index: usize, value: f32) {
        let Some(spec) = self.voice.params.get(index) else {
            return;
        };
        match spec.id {
            "time" => {
                self.time[0] = value;
                self.set_delays();
            }
            "time_right" => {
                self.time[1] = value;
                self.set_delays();
            }
            "swing" => {
                self.swing = value / 100.0;
                self.set_delays();
            }
            "feedback" => self.feedback.set(value / 100.0),
            "low_cut" => self.bass.set(one_pole(value, self.rate)),
            "tone" => self.treble.set(one_pole(value, self.rate)),
            "modulation" => self.depth.set(value / 100.0),
            "width" => self.width.set(value / 100.0),
            "duck" => self.duck.set(value),
            "mix" => self.mix.set(value),
            _ => {}
        }
    }

    fn reset(&mut self) {
        self.memory.clear();
        self.delays.snap();
        self.mix.snap();
        self.duck.reset();
        for ramp in [
            &mut self.feedback,
            &mut self.bass,
            &mut self.treble,
            &mut self.depth,
            &mut self.width,
        ] {
            ramp.snap();
        }
        self.drift = Lfo::default();
        self.low = Frame::default();
        self.rumble = Frame::default();
    }

    /// Its sides drift apart, and their average would be a comb that moves.
    fn is_whole_on_the_left(&self) -> bool {
        self.voice.route == Route::Straight
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let (mut pan, mut near, mut far) = (f32::NAN, 0.0, 0.0);
        for (l, r) in left.iter_mut().zip(right) {
            let [a, b] = self.repeats();
            let feedback = self.feedback.tick();
            let middle = 0.5 * (*l + *r);
            let input = match self.voice.route {
                Route::Straight => [*l + feedback * a, *r + feedback * b],
                Route::PingPong => [middle + feedback * b, feedback * a],
                Route::Dual => [middle + feedback * a, middle + feedback * b],
            };
            self.memory.write(0, &[input.map(|x| flush(limit(x)))]);
            self.memory.advance(1);

            let width = self.width.tick();
            let (wet_l, wet_r) = if self.voice.route == Route::Straight {
                (a, b)
            } else {
                if width != pan {
                    pan = width;
                    let (sin, cos) = (FRAC_PI_4 * (1.0 + width)).sin_cos();
                    (near, far) = (SQRT_2 * sin, SQRT_2 * cos);
                }
                (near * a + far * b, far * a + near * b)
            };
            let duck = self.duck.tick(*l, *r);
            let (dry, wet) = self.mix.tick();
            *l = dry * *l + wet * duck * wet_l;
            *r = dry * *r + wet * duck * wet_r;
        }
    }
}

/// Smoothing factor of a one-pole low-pass.
pub(super) fn one_pole(hz: f32, rate: f32) -> f32 {
    1.0 - (-TAU * hz / rate).exp()
}

/// Leaves everything up to full scale alone and bends what is above it towards
/// twice that.
pub(super) fn limit(x: f32) -> f32 {
    let over = x.abs() - 1.0;
    if over <= 0.0 {
        x
    } else {
        (1.0 + over / (1.0 + over)).copysign(x)
    }
}
