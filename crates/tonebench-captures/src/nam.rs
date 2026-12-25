//! Amp and pedal captures in the Neural Amp Modeler format.
//!
//! Captures are mono. Stereo input is averaged, as it would be by plugging into
//! one amp, and both outputs carry the result, so a stereo chain costs no more
//! than a mono one. To keep a stereo effect wide, place it after the capture.

use std::{f32::consts::TAU, path::Path};

use tonebench_dsp::{Descriptor, Effect, ParamSpec, Ramp, Taper, db_to_gain};

use crate::{
    Error, PassThrough, check_rate,
    network::Network,
    read_file,
    resample::{MAX_SLICE, RateAdapter},
};

const INPUT: usize = 0;
const OUTPUT: usize = 1;
const NORMALIZE: usize = 2;
const SIZE: usize = 3;

const fn level(id: &'static str, name: &'static str) -> ParamSpec {
    ParamSpec {
        id,
        name,
        unit: "dB",
        min: -24.0,
        max: 24.0,
        default: 0.0,
        taper: Taper::Linear,
    }
}

const fn unit(id: &'static str, name: &'static str) -> ParamSpec {
    ParamSpec {
        id,
        name,
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        taper: Taper::Linear,
    }
}

const PARAMS: [ParamSpec; 4] = [
    level("input", "Input"),
    level("output", "Output"),
    // On from 0.5: evens out level differences between captures.
    unit("normalize", "Normalize"),
    // Captures that hold several sizes trade accuracy for processor time.
    unit("size", "Size"),
];

pub(crate) const DESCRIPTOR: Descriptor = Descriptor {
    id: "nam",
    name: "NAM Capture",
    params: &PARAMS,
    create: |_| Box::new(PassThrough),
};

/// Level that captures are normalised to, as in the official NAM plugin.
const TARGET_LOUDNESS: f32 = -18.0;

/// Loads a `.nam` file to run at `sample_rate`.
///
/// # Errors
///
/// Fails if the file is unreadable, malformed or uses an unsupported feature.
pub fn load_nam(path: &Path, sample_rate: f32) -> Result<Box<dyn Effect>, Error> {
    let network = Network::parse(&read_file(path)?)?;
    Ok(Box::new(Nam::new(
        network,
        check_rate(f64::from(sample_rate))?,
    )))
}

struct Nam {
    network: Network,
    adapter: Option<RateAdapter>,
    input: Ramp,
    output: Ramp,
    output_db: f32,
    normalize: bool,
    size_setting: f32,
    /// Position in the mute that hides a change of size. Counts down from twice
    /// `fade`; the change happens at `fade`, where the gain is zero.
    mute: usize,
    fade: usize,
    /// One-pole high-pass at 5 Hz against offset from asymmetric distortion.
    dc_input: f32,
    dc_output: f32,
    dc_pole: f32,
}

impl Nam {
    fn new(network: Network, rate: u32) -> Self {
        let smoothing = rate / 50;
        let mut nam = Self {
            adapter: RateAdapter::new(rate, network.sample_rate),
            network,
            input: Ramp::new(1.0, smoothing),
            output: Ramp::new(1.0, smoothing),
            output_db: PARAMS[OUTPUT].default,
            normalize: true,
            size_setting: 1.0,
            mute: 0,
            fade: rate as usize / 200,
            dc_input: 0.0,
            dc_output: 0.0,
            dc_pole: 1.0 - TAU * 5.0 / rate as f32,
        };
        nam.update_output();
        nam.output.snap();
        nam
    }

    fn update_output(&mut self) {
        let correction = match self.network.loudness() {
            Some(loudness) if self.normalize => (TARGET_LOUDNESS - loudness).clamp(-40.0, 40.0),
            _ => 0.0,
        };
        self.output.set(db_to_gain(self.output_db + correction));
    }

    fn change_size(&mut self) {
        let size = self.network.size_for(self.size_setting);
        if size != self.network.size() {
            self.network.select(size);
            self.update_output();
            self.output.snap();
        }
    }

    fn clear(&mut self) {
        self.network.reset();
        if let Some(adapter) = &mut self.adapter {
            adapter.reset();
        }
        self.dc_input = 0.0;
        self.dc_output = 0.0;
    }

    fn process_slice(&mut self, left: &mut [f32], right: &mut [f32]) {
        let mut buffer = [0.0; MAX_SLICE];
        let mono = &mut buffer[..left.len()];
        for ((mono, l), r) in mono.iter_mut().zip(&*left).zip(&*right) {
            *mono = 0.5 * (l + r) * self.input.tick();
        }
        match &mut self.adapter {
            Some(adapter) => adapter.process(mono, |inner| self.network.process(inner)),
            None => self.network.process(mono),
        }
        // A hostile capture can overflow; it must not poison the effects after it.
        if mono.iter().any(|x| !x.is_finite()) {
            mono.fill(0.0);
            self.clear();
        }
        for ((mono, l), r) in mono.iter().zip(left).zip(right) {
            let blocked = mono - self.dc_input + self.dc_pole * self.dc_output;
            self.dc_input = *mono;
            self.dc_output = if blocked.abs() < 1e-20 { 0.0 } else { blocked };
            let mut gain = self.output.tick();
            if self.mute > 0 {
                self.mute -= 1;
                gain *= self.mute.abs_diff(self.fade) as f32 / self.fade as f32;
            }
            *l = blocked * gain;
            *r = *l;
        }
    }
}

impl Effect for Nam {
    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            INPUT => self.input.set(db_to_gain(value)),
            OUTPUT => {
                self.output_db = value;
                self.update_output();
            }
            NORMALIZE => {
                self.normalize = value >= 0.5;
                self.update_output();
            }
            SIZE => {
                self.size_setting = value;
                if self.network.size_for(value) != self.network.size() {
                    if self.mute == 0 {
                        self.mute = 2 * self.fade;
                    } else if self.mute <= self.fade {
                        // Already fading back in: turn round at the same gain.
                        self.mute = 2 * self.fade - self.mute;
                    }
                }
            }
            _ => {}
        }
    }

    fn reset(&mut self) {
        self.mute = 0;
        self.change_size();
        self.clear();
        self.input.snap();
        self.output.snap();
    }

    fn latency(&self) -> usize {
        self.adapter.as_ref().map_or(0, RateAdapter::latency)
    }

    fn process(&mut self, mut left: &mut [f32], mut right: &mut [f32]) {
        while !left.is_empty() {
            let mut frames = left.len().min(MAX_SLICE);
            if self.mute > self.fade {
                frames = frames.min(self.mute - self.fade);
            }
            let (l, r);
            (l, left) = left.split_at_mut(frames);
            (r, right) = right.split_at_mut(frames);
            self.process_slice(l, r);
            if self.mute == self.fade {
                self.change_size();
            }
        }
    }
}
