//! Delays and reverbs.

mod delay;
pub(crate) mod memory;
mod reverb;
#[cfg(test)]
mod tests;

use crate::{Descriptor, ParamSpec, Ramp, Taper};

pub(crate) static EFFECTS: &[Descriptor] = &[delay::DESCRIPTOR, reverb::DESCRIPTOR];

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
