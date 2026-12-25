//! Amp and pedal captures in the Neural Amp Modeler format.
//!
//! Captures are mono, so a stereo signal goes through two of them, like two
//! identical amps side by side. The second one only runs while the sides differ,
//! so a mono signal costs no more than one amp.

use std::{f32::consts::TAU, path::Path};

use tonebench_dsp::{Descriptor, Effect, Kind, ParamSpec, Ramp, Taper, db_to_gain};

use crate::{
    Error, PassThrough, check_rate,
    network::Network,
    read_file,
    resample::{MAX_SLICE, RateAdapter},
    tone::{self, Tone},
};

const INPUT: usize = 0;
const BASS: usize = 1;
const TREBLE: usize = 3;
const OUTPUT: usize = 4;
const NORMALIZE: usize = 5;
const SIZE: usize = 6;

/// Seconds the second side runs unheard after a pause. It has to replace all
/// that the network remembers, which is under 0.1 s for the usual captures.
const WARM_UP: f32 = 0.15;
/// Seconds of identical sides after which the second one pauses.
const HOLD: f32 = 2.0;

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

const PARAMS: [ParamSpec; 7] = [
    // How hard the amp is driven. Presets know it and the volume by older names.
    level("input", "Gain"),
    tone::knob("bass", "Bass"),
    tone::knob("mid", "Mid"),
    tone::knob("treble", "Treble"),
    level("output", "Volume"),
    // On from 0.5: evens out level differences between captures.
    unit("normalize", "Normalize"),
    // Captures that hold several sizes trade accuracy for processor time.
    unit("size", "Size"),
];

pub(crate) const DESCRIPTOR: Descriptor = Descriptor {
    id: "nam",
    name: "NAM Capture",
    kind: Kind::Amp,
    about: "Plays Neural Amp Modeler captures: the sound of a real amp or pedal, from a .nam file. Its looks follow the capture.",
    inspired_by: None,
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
    let bytes = read_file(path)?;
    let networks = [Network::parse(&bytes)?, Network::parse(&bytes)?];
    Ok(Box::new(Nam::new(
        networks,
        check_rate(f64::from(sample_rate))?,
    )))
}

/// The capture as one side hears it.
struct Channel {
    network: Network,
    adapter: Option<RateAdapter>,
    /// One-pole high-pass at 5 Hz against offset from asymmetric distortion.
    dc_input: f32,
    dc_output: f32,
    dc_pole: f32,
}

impl Channel {
    fn new(network: Network, rate: u32) -> Self {
        Self {
            adapter: RateAdapter::new(rate, network.sample_rate),
            network,
            dc_input: 0.0,
            dc_output: 0.0,
            dc_pole: 1.0 - TAU * 5.0 / rate as f32,
        }
    }

    fn reset(&mut self) {
        self.network.reset();
        if let Some(adapter) = &mut self.adapter {
            adapter.reset();
        }
        self.dc_input = 0.0;
        self.dc_output = 0.0;
    }

    /// Processes at most [`MAX_SLICE`] samples. Returns `false`, with silence,
    /// if the capture overflowed, which must not poison the effects after it.
    fn process(&mut self, io: &mut [f32]) -> bool {
        match &mut self.adapter {
            Some(adapter) => adapter.process(io, |inner| self.network.process(inner)),
            None => self.network.process(io),
        }
        if io.iter().any(|x| !x.is_finite()) {
            io.fill(0.0);
            return false;
        }
        for x in io {
            let blocked = *x - self.dc_input + self.dc_pole * self.dc_output;
            self.dc_input = *x;
            self.dc_output = if blocked.abs() < 1e-20 { 0.0 } else { blocked };
            *x = blocked;
        }
        true
    }
}

/// Decides when the right side needs a capture of its own.
struct Link {
    /// Whether the second capture runs.
    running: bool,
    /// Samples it still has to run before it can be heard.
    warm_up: usize,
    /// Samples since the sides last differed.
    equal: usize,
    /// How far the right side has faded from the first capture to the second.
    heard: usize,
    fade: usize,
    hold: usize,
    warm_up_from: usize,
}

impl Link {
    fn new(rate: u32) -> Self {
        let samples = |seconds: f32| (seconds * rate as f32) as usize;
        let mut link = Self {
            running: true,
            warm_up: 0,
            equal: 0,
            heard: 0,
            fade: samples(0.02),
            hold: samples(HOLD),
            warm_up_from: samples(WARM_UP),
        };
        link.reset();
        link
    }

    /// Both captures are fresh, so the second one can be heard at once.
    fn reset(&mut self) {
        self.running = true;
        self.warm_up = 0;
        self.equal = 0;
        self.heard = self.fade;
    }

    fn start(&mut self) {
        self.running = true;
        self.warm_up = self.warm_up_from;
        self.equal = 0;
        self.heard = 0;
    }

    /// Advances one sample and returns the share of the second capture.
    fn tick(&mut self, same: bool) -> f32 {
        self.equal = if same { self.equal + 1 } else { 0 };
        if self.warm_up > 0 {
            self.warm_up -= 1;
        } else if self.equal > self.hold {
            self.heard = self.heard.saturating_sub(1);
            self.running = self.heard > 0;
        } else if self.heard < self.fade {
            self.heard += 1;
        }
        self.heard as f32 / self.fade as f32
    }
}

struct Nam {
    channels: [Channel; 2],
    link: Link,
    tone: Tone,
    input: Ramp,
    output: Ramp,
    output_db: f32,
    normalize: bool,
    size_setting: f32,
    /// Position in the mute that hides a change of size. Counts down from twice
    /// `fade`; the change happens at `fade`, where the gain is zero.
    mute: usize,
    fade: usize,
}

impl Nam {
    fn new(networks: [Network; 2], rate: u32) -> Self {
        let smoothing = rate / 50;
        let mut nam = Self {
            channels: networks.map(|network| Channel::new(network, rate)),
            link: Link::new(rate),
            tone: Tone::new(rate as f32),
            input: Ramp::new(1.0, smoothing),
            output: Ramp::new(1.0, smoothing),
            output_db: PARAMS[OUTPUT].default,
            normalize: true,
            size_setting: 1.0,
            mute: 0,
            fade: rate as usize / 200,
        };
        nam.update_output();
        nam.output.snap();
        nam
    }

    fn update_output(&mut self) {
        let correction = match self.channels[0].network.loudness() {
            Some(loudness) if self.normalize => (TARGET_LOUDNESS - loudness).clamp(-40.0, 40.0),
            _ => 0.0,
        };
        self.output.set(db_to_gain(self.output_db + correction));
    }

    fn change_size(&mut self) {
        let network = &self.channels[0].network;
        let size = network.size_for(self.size_setting);
        if size != network.size() {
            for channel in &mut self.channels {
                channel.network.select(size);
            }
            self.update_output();
            self.output.snap();
        }
    }

    fn clear(&mut self) {
        self.channels.iter_mut().for_each(Channel::reset);
        self.link.reset();
        self.tone.clear();
    }

    /// Runs the second capture where it is needed. `left` is what the first one
    /// was given and `first` what it made of that. Returns `false` on overflow.
    fn process_right(&mut self, left: &[f32], first: &[f32], right: &mut [f32]) -> bool {
        let mut start = 0;
        while start < right.len() {
            if !self.link.running {
                let differ = left[start..].iter().zip(&right[start..]);
                let same = differ.take_while(|(l, r)| l == r).count();
                right[start..start + same].copy_from_slice(&first[start..start + same]);
                start += same;
                if start == right.len() {
                    break;
                }
                self.link.start();
            }
            let mut shares = [0.0; MAX_SLICE];
            let mut len = 0;
            for (l, r) in left[start..].iter().zip(&right[start..]) {
                shares[len] = self.link.tick(l == r);
                len += 1;
                if !self.link.running {
                    break;
                }
            }
            let part = &mut right[start..start + len];
            if !self.channels[1].process(part) {
                return false;
            }
            for ((x, first), share) in part.iter_mut().zip(&first[start..]).zip(shares) {
                if share < 1.0 {
                    *x = first + share * (*x - first);
                }
            }
            start += len;
        }
        true
    }

    fn process_slice(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(&mut *right) {
            let gain = self.input.tick();
            (*l, *r) = (*l * gain, *r * gain);
        }
        let mut buffer = [0.0; MAX_SLICE];
        let given = &mut buffer[..left.len()];
        given.copy_from_slice(left);
        if !self.channels[0].process(left) || !self.process_right(given, left, right) {
            left.fill(0.0);
            right.fill(0.0);
            self.clear();
        }
        for (l, r) in left.iter_mut().zip(right) {
            self.tone.tick([l, r]);
            let mut gain = self.output.tick();
            if self.mute > 0 {
                self.mute -= 1;
                gain *= self.mute.abs_diff(self.fade) as f32 / self.fade as f32;
            }
            *l *= gain;
            *r *= gain;
        }
    }
}

impl Effect for Nam {
    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            INPUT => self.input.set(db_to_gain(value)),
            BASS..=TREBLE => self.tone.set(index - BASS, value),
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
                let network = &self.channels[0].network;
                if network.size_for(value) != network.size() {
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
        self.tone.reset();
        self.input.snap();
        self.output.snap();
    }

    fn latency(&self) -> usize {
        self.channels[0]
            .adapter
            .as_ref()
            .map_or(0, RateAdapter::latency)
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
