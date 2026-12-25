use crate::{Descriptor, Effect, Kind, ParamSpec, Ramp, Taper, db_to_gain};

pub(crate) const DESCRIPTOR: Descriptor = Descriptor {
    id: "gain",
    name: "Gain",
    kind: Kind::Utility,
    about: "A clean level control, to push what follows or to even out two presets.",
    inspired_by: None,
    params: &[ParamSpec {
        id: "gain",
        name: "Gain",
        unit: "dB",
        min: -60.0,
        max: 24.0,
        default: 0.0,
        taper: Taper::Linear,
    }],
    create: |rate| Box::new(Gain::new(rate)),
};

/// Clean level control.
#[derive(Debug)]
pub struct Gain {
    gain: Ramp,
}

impl Gain {
    /// Creates a unity gain.
    #[must_use]
    pub fn new(sample_rate: f32) -> Self {
        Self {
            gain: Ramp::new(1.0, (sample_rate * 0.02) as u32),
        }
    }
}

impl Effect for Gain {
    fn set_param(&mut self, index: usize, value: f32) {
        if index == 0 {
            self.gain.set(db_to_gain(value));
        }
    }

    fn reset(&mut self) {
        self.gain.snap();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            let gain = self.gain.tick();
            *l *= gain;
            *r *= gain;
        }
    }
}
