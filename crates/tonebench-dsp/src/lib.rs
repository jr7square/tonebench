//! Tonebench's effects and the DSP primitives they are built from.
//!
//! No I/O happens here. [`Effect::process`], [`Effect::set_param`] and
//! [`Effect::reset`] run on the audio thread, so implementations must not
//! allocate, lock or panic in them.

#[cfg(test)]
mod circuit;
mod classic;
mod control;
mod diode;
mod drive;
mod dynamics;
mod eq;
mod gain;
mod lfo;
mod live;
#[cfg(test)]
mod measure;
mod modulation;
mod one_pole;
mod oversample;
mod part;
mod pitch;
mod schematics;
mod shaper;
mod smooth;
mod svf;
mod table;
mod time;
mod wide;

pub use pitch::{Pitch, PitchDetector};
pub use smooth::Ramp;
pub use svf::{Coefficients, Svf};

/// How a control's travel maps onto its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taper {
    /// Equal travel gives equal change.
    Linear,
    /// Equal travel gives an equal ratio, for frequencies and times.
    Log,
}

/// Static description of one effect parameter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParamSpec {
    /// Stable identifier used in presets.
    pub id: &'static str,
    /// Label shown to the player.
    pub name: &'static str,
    /// Unit suffix, empty if there is none.
    pub unit: &'static str,
    /// Smallest value.
    pub min: f32,
    /// Largest value.
    pub max: f32,
    /// Initial value.
    pub default: f32,
    /// Knob mapping.
    pub taper: Taper,
}

impl ParamSpec {
    /// Limits `value` to the range; non-finite values become the default.
    #[must_use]
    pub fn clamp(&self, value: f32) -> f32 {
        if value.is_finite() {
            value.clamp(self.min, self.max)
        } else {
            self.default
        }
    }

    /// Maps a value to knob travel in `0.0..=1.0`.
    #[must_use]
    pub fn to_travel(&self, value: f32) -> f32 {
        let value = self.clamp(value);
        match self.taper {
            Taper::Linear => (value - self.min) / (self.max - self.min),
            Taper::Log => (value / self.min).ln() / (self.max / self.min).ln(),
        }
    }

    /// Maps knob travel in `0.0..=1.0` to a value.
    #[must_use]
    pub fn from_travel(&self, travel: f32) -> f32 {
        let travel = travel.clamp(0.0, 1.0);
        self.clamp(match self.taper {
            Taper::Linear => self.min + travel * (self.max - self.min),
            Taper::Log => self.min * (self.max / self.min).powf(travel),
        })
    }

    /// The value on a scale where equal steps sound equal, for gliding from one to
    /// another.
    pub(crate) fn encode(&self, value: f32) -> f32 {
        match self.taper {
            Taper::Linear => value,
            Taper::Log => value.ln(),
        }
    }
}

/// A stereo, in-place audio effect.
pub trait Effect: Send {
    /// Sets the parameter at `index` in the descriptor's list. Values are
    /// already clamped. Unknown indices are ignored.
    fn set_param(&mut self, index: usize, value: f32);

    /// Clears audio state and jumps parameters to their targets.
    fn reset(&mut self);

    /// Samples by which the output lags behind the input, so that parallel paths
    /// can be aligned. Must not change while the effect exists.
    fn latency(&self) -> usize {
        0
    }

    /// Processes two channels of equal length in place.
    fn process(&mut self, left: &mut [f32], right: &mut [f32]);
}

/// What sort of effect something is. In the order in which lists show them,
/// which is roughly that of a usual chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[allow(missing_docs)]
pub enum Kind {
    Amp,
    Cab,
    Boost,
    Overdrive,
    Distortion,
    Fuzz,
    Compressor,
    Gate,
    Equalizer,
    Wah,
    Chorus,
    Flanger,
    Phaser,
    Tremolo,
    Delay,
    Reverb,
    Utility,
}

impl Kind {
    /// What a group of them is called.
    #[must_use]
    pub fn plural(self) -> &'static str {
        match self {
            Self::Amp => "Amps",
            Self::Cab => "Cabs",
            Self::Boost => "Boosts",
            Self::Overdrive => "Overdrives",
            Self::Distortion => "Distortions",
            Self::Fuzz => "Fuzzes",
            Self::Compressor => "Compressors",
            Self::Gate => "Noise gates",
            Self::Equalizer => "Equalizers",
            Self::Wah => "Wahs & filters",
            Self::Chorus => "Choruses",
            Self::Flanger => "Flangers",
            Self::Phaser => "Phasers & vibes",
            Self::Tremolo => "Tremolo, vibrato & tape",
            Self::Delay => "Delays & echoes",
            Self::Reverb => "Reverbs",
            Self::Utility => "Utilities & routing",
        }
    }
}

/// An effect the user can add to a chain.
#[derive(Debug)]
pub struct Descriptor {
    /// Stable identifier used in presets.
    pub id: &'static str,
    /// Display name.
    pub name: &'static str,
    /// What sort of effect it is.
    pub kind: Kind,
    /// What it does and what it is good for, in a sentence or two.
    pub about: &'static str,
    /// The well-known pedal it follows, with its maker and year.
    pub inspired_by: Option<&'static str>,
    /// Parameters, in index order.
    pub params: &'static [ParamSpec],
    /// Creates an instance for a sample rate in Hz.
    pub create: fn(f32) -> Box<dyn Effect>,
}

static BASIC: [Descriptor; 2] = [gain::DESCRIPTOR, eq::DESCRIPTOR];

/// Every built-in effect, grouped by family.
pub fn effects() -> impl Iterator<Item = &'static Descriptor> {
    [
        &BASIC[..],
        dynamics::EFFECTS,
        drive::EFFECTS,
        classic::EFFECTS,
        schematics::EFFECTS,
        modulation::EFFECTS,
        time::EFFECTS,
    ]
    .into_iter()
    .flatten()
}

/// Finds a built-in effect by identifier.
#[must_use]
pub fn find_effect(id: &str) -> Option<&'static Descriptor> {
    effects().find(|effect| effect.id == id)
}

/// Converts decibels to linear amplitude.
#[must_use]
pub fn db_to_gain(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptors_are_consistent() {
        for (i, effect) in effects().enumerate() {
            assert!(effects().skip(i + 1).all(|other| other.id != effect.id));
            for (j, p) in effect.params.iter().enumerate() {
                assert!(effect.params[j + 1..].iter().all(|other| other.id != p.id));
                assert!(p.min < p.max && p.default >= p.min && p.default <= p.max);
                assert!(p.taper == Taper::Linear || p.min > 0.0);
                for travel in [0.0, 0.3, 1.0] {
                    assert!((p.to_travel(p.from_travel(travel)) - travel).abs() < 1e-4);
                }
            }
        }
    }

    /// Every effect must stay finite at extreme settings and give the same
    /// result however the host slices its buffers.
    #[test]
    fn effects_are_stable_and_block_size_independent() {
        for effect in effects() {
            for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
                for travel in [0.0, 0.5, 1.0] {
                    let render = |block: usize| {
                        let mut fx = (effect.create)(rate);
                        for (i, p) in effect.params.iter().enumerate() {
                            fx.set_param(i, p.from_travel(travel));
                        }
                        let mut seed = 1_u32;
                        let mut left: Vec<f32> = (0..8192)
                            .map(|_| {
                                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                                (seed >> 16) as f32 / 32_768.0 - 1.0
                            })
                            .collect();
                        let mut right = left.clone();
                        for (l, r) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
                            fx.process(l, r);
                        }
                        left
                    };
                    let whole = render(8192);
                    assert!(whole.iter().all(|x| x.is_finite() && x.abs() < 1e4));
                    assert_eq!(whole, render(7), "{} at {rate}", effect.id);
                }
            }
        }
    }
}
