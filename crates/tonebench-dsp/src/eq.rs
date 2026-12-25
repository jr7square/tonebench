use std::f32::consts::FRAC_1_SQRT_2;

use crate::{Coefficients, Descriptor, Effect, Kind, ParamSpec, Ramp, Svf, Taper};

const BANDS: usize = 5;
/// Samples between coefficient updates while a control is moving.
const CONTROL_INTERVAL: u32 = 16;

const fn hz(id: &'static str, name: &'static str, min: f32, max: f32, default: f32) -> ParamSpec {
    ParamSpec {
        id,
        name,
        unit: "Hz",
        min,
        max,
        default,
        taper: Taper::Log,
    }
}

const fn db(id: &'static str, name: &'static str) -> ParamSpec {
    ParamSpec {
        id,
        name,
        unit: "dB",
        min: -15.0,
        max: 15.0,
        default: 0.0,
        taper: Taper::Linear,
    }
}

const PARAMS: [ParamSpec; 9] = [
    hz("low_cut", "Low Cut", 20.0, 500.0, 20.0),
    hz("low_freq", "Low Freq", 40.0, 500.0, 120.0),
    db("low_gain", "Low"),
    hz("mid_freq", "Mid Freq", 150.0, 6000.0, 750.0),
    db("mid_gain", "Mid"),
    ParamSpec {
        id: "mid_q",
        name: "Mid Q",
        unit: "",
        min: 0.3,
        max: 8.0,
        default: 0.8,
        taper: Taper::Log,
    },
    hz("high_freq", "High Freq", 1000.0, 10_000.0, 3500.0),
    db("high_gain", "High"),
    hz("high_cut", "High Cut", 1500.0, 20_000.0, 20_000.0),
];

pub(crate) const DESCRIPTOR: Descriptor = Descriptor {
    id: "eq",
    name: "Parametric EQ",
    kind: Kind::Equalizer,
    about: "A low cut, a movable mid band and a high cut, to make room in a mix or to tame a bright rig.",
    inspired_by: None,
    params: &PARAMS,
    create: |rate| Box::new(Eq::new(rate)),
};

/// Three-band parametric equaliser with low and high cuts.
#[derive(Debug)]
pub struct Eq {
    rate: f32,
    /// Smoothed in the log domain for [`Taper::Log`] parameters.
    params: [Ramp; PARAMS.len()],
    coefficients: [Coefficients; BANDS],
    state: [[Svf; BANDS]; 2],
    until_update: u32,
}

impl Eq {
    /// Creates an equaliser with flat bands.
    #[must_use]
    pub fn new(sample_rate: f32) -> Self {
        let ticks = (sample_rate * 0.03) as u32 / CONTROL_INTERVAL;
        let mut eq = Self {
            rate: sample_rate,
            params: PARAMS.map(|p| Ramp::new(encode(&p, p.default), ticks)),
            coefficients: Default::default(),
            state: Default::default(),
            until_update: 0,
        };
        eq.update();
        eq
    }

    fn update(&mut self) {
        let mut v = [0.0; PARAMS.len()];
        for ((v, ramp), spec) in v.iter_mut().zip(&self.params).zip(&PARAMS) {
            *v = match spec.taper {
                Taper::Linear => ramp.value(),
                Taper::Log => ramp.value().exp(),
            };
        }
        let q = FRAC_1_SQRT_2;
        self.coefficients = [
            Coefficients::high_pass(v[0], q, self.rate),
            Coefficients::low_shelf(v[1], q, v[2], self.rate),
            Coefficients::bell(v[3], v[5], v[4], self.rate),
            Coefficients::high_shelf(v[6], q, v[7], self.rate),
            Coefficients::low_pass(v[8], q, self.rate),
        ];
    }
}

fn encode(spec: &ParamSpec, value: f32) -> f32 {
    match spec.taper {
        Taper::Linear => value,
        Taper::Log => value.ln(),
    }
}

impl Effect for Eq {
    fn set_param(&mut self, index: usize, value: f32) {
        if let (Some(ramp), Some(spec)) = (self.params.get_mut(index), PARAMS.get(index)) {
            ramp.set(encode(spec, value));
        }
    }

    fn reset(&mut self) {
        self.params.iter_mut().for_each(Ramp::snap);
        self.state = Default::default();
        self.until_update = 0;
        self.update();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            if self.until_update == 0 {
                self.until_update = CONTROL_INTERVAL;
                if self.params.iter().any(|p| !p.is_settled()) {
                    for ramp in &mut self.params {
                        ramp.tick();
                    }
                    self.update();
                }
            }
            self.until_update -= 1;
            for (sample, state) in [l, r].into_iter().zip(&mut self.state) {
                for (filter, c) in state.iter_mut().zip(&self.coefficients) {
                    *sample = filter.tick(c, *sample);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Steady-state gain in dB of a sine through the EQ.
    fn response(settings: &[(usize, f32)], hz: f32) -> f32 {
        let rate = 48_000.0;
        let mut eq = Eq::new(rate);
        for &(index, value) in settings {
            eq.set_param(index, value);
        }
        eq.reset();
        let input: Vec<f32> = (0..48_000)
            .map(|n| (std::f32::consts::TAU * hz * n as f32 / rate).sin())
            .collect();
        let (mut l, mut r) = (input.clone(), input.clone());
        eq.process(&mut l, &mut r);
        assert_eq!(l, r);
        let power = |x: &[f32]| x[24_000..].iter().map(|v| v * v).sum::<f32>();
        10.0 * (power(&l) / power(&input)).log10()
    }

    #[test]
    fn bands_reach_their_set_gain() {
        assert!((response(&[(3, 1000.0), (4, 9.0)], 1000.0) - 9.0).abs() < 0.1);
        assert!((response(&[(1, 500.0), (2, 6.0)], 60.0) - 6.0).abs() < 0.2);
        assert!((response(&[(6, 1000.0), (7, -6.0)], 9000.0) + 6.0).abs() < 0.3);
    }

    #[test]
    fn cuts_are_three_db_down_at_cutoff() {
        assert!((response(&[(0, 200.0)], 200.0) + 3.0).abs() < 0.1);
        assert!((response(&[(8, 4000.0)], 4000.0) + 3.0).abs() < 0.1);
    }

    #[test]
    fn default_is_flat_in_the_guitar_range() {
        for hz in [82.0, 440.0, 1000.0, 5000.0] {
            assert!(response(&[], hz).abs() < 0.1, "{hz} Hz");
        }
    }
}
