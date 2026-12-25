//! Delays and reverbs.

mod delay;
mod echo;
pub(crate) mod memory;
mod reverb;
mod reverse;
mod rooms;
#[cfg(test)]
mod tests;

use crate::{Descriptor, ParamSpec, Ramp, Taper};

pub(crate) static EFFECTS: &[Descriptor] = &[
    delay::DESCRIPTOR,
    echo::DIGITAL,
    echo::PING_PONG,
    echo::DUAL,
    reverse::DESCRIPTOR,
    rooms::REVERB,
    rooms::ROOM,
    rooms::HALL,
    rooms::PLATE,
    rooms::SHIMMER,
    rooms::CLOUD,
];

/// Repeats and tails below this (-200 dB) become exact silence, long before
/// they turn into slow denormals.
const SILENCE: f32 = 1e-10;

fn flush(x: f32) -> f32 {
    if x.abs() < SILENCE { 0.0 } else { x }
}

const fn percent(id: &'static str, name: &'static str, max: f32, default: f32) -> ParamSpec {
    ParamSpec {
        id,
        name,
        unit: "%",
        min: 0.0,
        max,
        default,
        taper: Taper::Linear,
    }
}

const fn log(
    id: &'static str,
    name: &'static str,
    unit: &'static str,
    [min, default, max]: [f32; 3],
) -> ParamSpec {
    ParamSpec {
        id,
        name,
        unit,
        min,
        max,
        default,
        taper: Taper::Log,
    }
}

/// Dry and wet levels. The effect rises to full level over the first half of
/// the control while the dry signal stays at unity; the second half fades the
/// dry signal out.
#[derive(Debug)]
struct Mix {
    dry: Ramp,
    wet: Ramp,
}

impl Mix {
    fn new(percent: f32, ticks: u32) -> Self {
        let (dry, wet) = Self::gains(percent);
        Self {
            dry: Ramp::new(dry, ticks),
            wet: Ramp::new(wet, ticks),
        }
    }

    fn gains(percent: f32) -> (f32, f32) {
        let mix = percent / 50.0;
        ((2.0 - mix).min(1.0), mix.min(1.0))
    }

    fn set(&mut self, percent: f32) {
        let (dry, wet) = Self::gains(percent);
        self.dry.set(dry);
        self.wet.set(wet);
    }

    fn snap(&mut self) {
        self.dry.snap();
        self.wet.snap();
    }

    fn tick(&mut self) -> (f32, f32) {
        (self.dry.tick(), self.wet.tick())
    }
}

/// Turns the wet signal down while the guitar plays, and lets it rise in the gaps.
#[derive(Debug)]
struct Duck {
    amount: Ramp,
    level: f32,
    attack: f32,
    release: f32,
    smooth: f32,
    gain: f32,
}

impl Duck {
    /// Level at which the wet signal is halfway down.
    const HALFWAY: f32 = 0.05;

    fn new(percent: f32, rate: f32) -> Self {
        let share = |seconds: f32| 1.0 - (-1.0 / (seconds * rate)).exp();
        Self {
            amount: Ramp::new(percent / 100.0, (rate * 0.05) as u32),
            level: 0.0,
            attack: share(0.004),
            release: share(0.35),
            smooth: share(0.015),
            gain: 1.0,
        }
    }

    fn set(&mut self, percent: f32) {
        self.amount.set(percent / 100.0);
    }

    fn reset(&mut self) {
        self.amount.snap();
        self.level = 0.0;
        self.gain = 1.0;
    }

    /// The wet signal's gain for the next dry sample.
    #[inline]
    fn tick(&mut self, left: f32, right: f32) -> f32 {
        let amount = self.amount.tick();
        let now = left.abs().max(right.abs());
        let share = if now > self.level {
            self.attack
        } else {
            self.release
        };
        self.level = flush(self.level + share * (now - self.level));
        let gain = 1.0 - amount * self.level / (self.level + Self::HALFWAY);
        self.gain += self.smooth * (gain - self.gain);
        self.gain
    }
}

/// A setting that cannot be interpolated, such as a delay time, and is
/// crossfaded instead. A change made during a fade waits for its end.
#[derive(Debug)]
struct Swap<T> {
    from: T,
    to: T,
    waiting: Option<T>,
    fade: Ramp,
}

impl<T: Copy> Swap<T> {
    fn new(value: T, ticks: u32) -> Self {
        Self {
            from: value,
            to: value,
            waiting: None,
            fade: Ramp::new(1.0, ticks),
        }
    }

    fn set(&mut self, value: T) {
        self.waiting = Some(value);
    }

    fn snap(&mut self) {
        self.to = self.waiting.take().unwrap_or(self.to);
        self.fade.set(1.0);
        self.fade.snap();
    }

    /// Starts the waiting change if the last one has finished.
    fn begin(&mut self) {
        if !self.is_fading()
            && let Some(next) = self.waiting.take()
        {
            self.from = std::mem::replace(&mut self.to, next);
            self.fade = Ramp::new(0.0, self.fade.length());
            self.fade.set(1.0);
        }
    }

    fn is_fading(&self) -> bool {
        !self.fade.is_settled()
    }

    /// Share of `to`; one means `from` is inaudible.
    fn share(&self) -> f32 {
        let x = self.fade.value();
        x * x * (3.0 - 2.0 * x)
    }

    /// Advances the fade and returns the new share.
    fn tick(&mut self) -> f32 {
        self.fade.tick();
        self.share()
    }
}
