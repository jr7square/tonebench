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
#[cfg(test)]
mod every;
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

pub use classic::firefly_speed;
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

    /// Whether the left side is the whole effect. In mono, that is then what is heard.
    /// Effects whose sides move at different moments need this, because their average
    /// would move less, or sound like something else.
    fn is_whole_on_the_left(&self) -> bool {
        false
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
    AmpCab,
    Cab,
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
            Self::AmpCab => "Amp + Cab",
            Self::Cab => "Cabs",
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

/// Names of effects that were taken out, because there was no recording of the real
/// pedal to check them against. Their identifiers are the same in lower case. Presets
/// from before may still have them.
static RETIRED: [&str; 30] = [
    "Beacon",
    "Branchline",
    "Breaker",
    "Candela",
    "Cascade",
    "Cicada",
    "Clerestory",
    "Clipper",
    "Comet",
    "Diapason",
    "Evergreen",
    "Express",
    "Governor",
    "Honeycomb",
    "Humpback",
    "Keystone",
    "Luna",
    "Mammoth",
    "Metropolis",
    "Narrows",
    "Nautilus",
    "Polder",
    "Reef",
    "Rotunda",
    "Sandstone",
    "Skylark",
    "Summit",
    "Tarn",
    "Toucan",
    "Updraft",
];

/// The name of an effect that there used to be.
#[must_use]
pub fn retired(id: &str) -> Option<&'static str> {
    let found = RETIRED.iter().find(|name| name.to_lowercase() == id);
    found.copied()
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
}
