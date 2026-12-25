//! Turns player-facing parameters into smoothly moving coefficients.

use crate::{ParamSpec, Ramp, Taper};

/// Frames between coefficient calculations while a control is moving.
const INTERVAL: u32 = 16;
const GLIDE_SECONDS: f32 = 0.03;

/// `P` parameters mapped to `C` coefficients. Coefficients are calculated at
/// a reduced rate and interpolated in between, so moving a control makes no
/// steps and leaving it alone costs nothing.
#[derive(Clone, Debug)]
pub(crate) struct Controls<const P: usize, const C: usize> {
    specs: &'static [ParamSpec; P],
    /// In the log domain for [`Taper::Log`] parameters.
    params: [Ramp; P],
    current: [f32; C],
    goal: [f32; C],
    step: [f32; C],
    until_update: u32,
    moving: bool,
}

impl<const P: usize, const C: usize> Controls<P, C> {
    /// `map` must be the same function here, in [`Self::snap`] and in
    /// [`Self::tick`].
    pub(crate) fn new(
        specs: &'static [ParamSpec; P],
        rate: f32,
        map: impl Fn([f32; P]) -> [f32; C],
    ) -> Self {
        let ticks = (rate * GLIDE_SECONDS) as u32 / INTERVAL;
        let mut controls = Self {
            specs,
            params: std::array::from_fn(|i| Ramp::new(encode(&specs[i], specs[i].default), ticks)),
            current: [0.0; C],
            goal: [0.0; C],
            step: [0.0; C],
            until_update: 0,
            moving: false,
        };
        controls.snap(map);
        controls
    }

    pub(crate) fn set(&mut self, index: usize, value: f32) {
        if let (Some(ramp), Some(spec)) = (self.params.get_mut(index), self.specs.get(index)) {
            ramp.set(encode(spec, value));
        }
    }

    /// Jumps to the targets.
    pub(crate) fn snap(&mut self, map: impl Fn([f32; P]) -> [f32; C]) {
        self.params.iter_mut().for_each(Ramp::snap);
        self.goal = map(self.values());
        self.current = self.goal;
        self.until_update = 0;
        self.moving = false;
    }

    /// The coefficients now in use.
    pub(crate) fn current(&self) -> &[f32; C] {
        &self.current
    }

    /// Advances one frame and returns the coefficients to use for it.
    #[inline]
    pub(crate) fn tick(&mut self, map: impl Fn([f32; P]) -> [f32; C]) -> &[f32; C] {
        if self.until_update == 0 {
            self.until_update = INTERVAL;
            self.update(map);
        }
        self.until_update -= 1;
        if self.moving {
            for (value, step) in self.current.iter_mut().zip(&self.step) {
                *value += step;
            }
        }
        &self.current
    }

    fn update(&mut self, map: impl Fn([f32; P]) -> [f32; C]) {
        self.current = self.goal;
        self.moving = self.params.iter().any(|p| !p.is_settled());
        if self.moving {
            for ramp in &mut self.params {
                ramp.tick();
            }
            self.goal = map(self.values());
            self.step = std::array::from_fn(|i| (self.goal[i] - self.current[i]) / INTERVAL as f32);
        }
    }

    /// The parameters now in use.
    pub(crate) fn values(&self) -> [f32; P] {
        std::array::from_fn(|i| match self.specs[i].taper {
            Taper::Linear => self.params[i].value(),
            Taper::Log => self.params[i].value().exp(),
        })
    }
}

fn encode(spec: &ParamSpec, value: f32) -> f32 {
    match spec.taper {
        Taper::Linear => value,
        Taper::Log => value.ln(),
    }
}
