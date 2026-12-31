//! Stompboxes for captures of pedals. A lit strip on each shows what its kind of
//! effect does to a note, and the colour follows a well-known pedal if the capture
//! is of one.

use glam::{Vec2, Vec3};
use tonebench_dsp::{Descriptor, Kind};

use super::super::builder::{Builder, Name};
use super::super::design::rgb;
use super::super::{is_switch, pedal};
use crate::scene::{Art, Face, Finish, Font, KnobStyle, Print};

/// The colour of a stompbox.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "their names say it all")]
pub enum Paint {
    Green,
    Gold,
    Black,
    Orange,
    Yellow,
    Red,
    Blue,
    Silver,
}

impl Paint {
    const ALL: [Self; 8] = [
        Self::Green,
        Self::Gold,
        Self::Black,
        Self::Orange,
        Self::Yellow,
        Self::Red,
        Self::Blue,
        Self::Silver,
    ];

    /// The enclosure and the lettering.
    fn colors(self) -> (Finish, Vec3) {
        let (light, dark) = (rgb(0xF6F1E4), rgb(0x0B0B0D));
        match self {
            Self::Green => (Finish::PowderCoat(rgb(0x5AA868)), dark),
            Self::Gold => (Finish::MetalFlake(rgb(0xD9AE58)), dark),
            Self::Black => (Finish::PowderCoat(rgb(0x1B1B1E)), light),
            Self::Orange => (Finish::PowderCoat(rgb(0xE5702A)), dark),
            Self::Yellow => (Finish::PowderCoat(rgb(0xE9BE2E)), dark),
            Self::Red => (Finish::PowderCoat(rgb(0xB02A26)), light),
            Self::Blue => (Finish::MetalFlake(rgb(0x2C5FAE)), light),
            Self::Silver => (Finish::BrushedMetal(rgb(0xB9BCC2)), dark),
        }
    }
}

/// The kinds of pedal that can be captured: what they do to a note depends on that
/// note and what came right before it. A capture knows nothing of time beyond that,
/// so there are no echoes, reverbs or modulation, nor gates, which close long after.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "their names say it all")]
pub enum Stomp {
    Overdrive,
    Distortion,
    Fuzz,
    Compressor,
    Equalizer,
    /// Left in one position.
    Wah,
    /// Also preamps.
    Boost,
}

impl Stomp {
    /// All of them.
    pub const ALL: [Self; 7] = [
        Self::Overdrive,
        Self::Distortion,
        Self::Fuzz,
        Self::Compressor,
        Self::Equalizer,
        Self::Wah,
        Self::Boost,
    ];

    /// The section of the gear drawer it is in.
    #[must_use]
    pub fn kind(self) -> Kind {
        match self {
            Self::Overdrive => Kind::Overdrive,
            Self::Distortion => Kind::Distortion,
            Self::Fuzz => Kind::Fuzz,
            Self::Compressor => Kind::Compressor,
            Self::Equalizer => Kind::Equalizer,
            Self::Wah => Kind::Wah,
            Self::Boost => Kind::Utility,
        }
    }

    /// The one in a section, if captures can be in it.
    #[must_use]
    pub fn of(kind: Kind) -> Option<Self> {
        Self::ALL.into_iter().find(|stomp| stomp.kind() == kind)
    }

    /// What players call it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Overdrive => "overdrive",
            Self::Distortion => "distortion",
            Self::Fuzz => "fuzz",
            Self::Compressor => "compressor",
            Self::Equalizer => "equalizer",
            Self::Wah => "wah",
            Self::Boost => "boost",
        }
    }

    pub(super) fn about(self) -> &'static str {
        match self {
            Self::Overdrive => "Overdrive capture",
            Self::Distortion => "Distortion capture",
            Self::Fuzz => "Fuzz capture",
            Self::Compressor => "Compressor capture",
            Self::Equalizer => "Equalizer capture",
            Self::Wah => "Wah capture",
            Self::Boost => "Boost capture",
        }
    }

    /// The colours it comes in, first the usual one.
    fn paints(self) -> &'static [Paint] {
        match self {
            Self::Overdrive | Self::Distortion | Self::Fuzz => &Paint::ALL,
            Self::Compressor => &[Paint::Blue],
            Self::Equalizer => &[Paint::Silver],
            Self::Wah => &[Paint::Black],
            Self::Boost => &[Paint::Red],
        }
    }

    /// In this colour, or in its own if it does not come in that.
    #[must_use]
    pub fn painted(self, paint: Option<Paint>) -> Stompbox {
        let usual = match self {
            Self::Overdrive => Paint::Green,
            Self::Distortion => Paint::Orange,
            Self::Fuzz => Paint::Gold,
            _ => self.paints()[0],
        };
        let paint = paint.filter(|paint| self.paints().contains(paint));
        Stompbox {
            stomp: self,
            paint: paint.unwrap_or(usual),
        }
    }
}

/// A stompbox in its colour. [`Stomp::painted`] makes only those that exist.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Stompbox {
    stomp: Stomp,
    paint: Paint,
}

macro_rules! in_every_color {
    ($name:literal, $paint:expr) => {
        match $paint {
            Paint::Green => concat!($name, "-green"),
            Paint::Gold => concat!($name, "-gold"),
            Paint::Black => concat!($name, "-black"),
            Paint::Orange => concat!($name, "-orange"),
            Paint::Yellow => concat!($name, "-yellow"),
            Paint::Red => concat!($name, "-red"),
            Paint::Blue => concat!($name, "-blue"),
            Paint::Silver => concat!($name, "-silver"),
        }
    };
}

macro_rules! art {
    ($name:literal, $motif:literal) => {
        Art {
            name: concat!("captured-", $name),
            source: concat!(
                "const MOTIF: i32 = ",
                $motif,
                ";\n",
                include_str!("pedal.wgsl")
            ),
        }
    };
}

impl Stompbox {
    pub(super) fn all() -> impl Iterator<Item = Self> {
        let boxes = |stomp: Stomp| {
            let paints = stomp.paints().iter();
            paints.map(move |&paint| Self { stomp, paint })
        };
        Stomp::ALL.into_iter().flat_map(boxes)
    }

    /// What kind of pedal it is.
    #[must_use]
    pub fn stomp(self) -> Stomp {
        self.stomp
    }

    pub(super) fn id(self) -> &'static str {
        match self.stomp {
            Stomp::Overdrive => in_every_color!("pedal-overdrive", self.paint),
            Stomp::Distortion => in_every_color!("pedal-distortion", self.paint),
            Stomp::Fuzz => in_every_color!("pedal-fuzz", self.paint),
            Stomp::Compressor => "pedal-compressor",
            Stomp::Equalizer => "pedal-equalizer",
            Stomp::Wah => "pedal-wah",
            Stomp::Boost => "pedal-boost",
        }
    }

    pub(super) fn art(self) -> Art {
        match self.stomp {
            Stomp::Overdrive => art!("overdrive", "0"),
            Stomp::Distortion => art!("distortion", "1"),
            Stomp::Fuzz => art!("fuzz", "2"),
            Stomp::Compressor => art!("compressor", "3"),
            Stomp::Equalizer => art!("equalizer", "4"),
            Stomp::Wah => art!("wah", "5"),
            Stomp::Boost => art!("boost", "6"),
        }
    }

    pub(super) fn face(self, effect: &Descriptor) -> Face {
        let mut builder = Builder::new(Vec2::new(116.0, pedal::LENGTH));
        let (cover, ink) = self.paint.colors();
        // The tone controls next to the gain, everything else below.
        let count = effect.params.len();
        let top = count.div_ceil(2);
        for (param, spec) in effect.params.iter().enumerate() {
            let (row, column) = (param / top, param % top);
            let in_row = if row == 0 { top } else { count - top };
            let x = (column as f32 - (in_row - 1) as f32 / 2.0) * 27.0;
            let y = 21.0 + 30.0 * row as f32;
            let text = &spec.name.to_uppercase();
            let name = Name { param, text };
            if is_switch(spec) {
                builder.toggle(x, y, name, ink);
            } else {
                builder.bare_knob((x, y), 8.5, KnobStyle::Fluted, name, ink);
            }
        }
        let style = (Font::Michroma, Print::Ink, ink);
        let title = self.stomp.name().to_uppercase();
        builder.title((0.0, 80.0), &title, 5.6, style);
        builder.led(0.0, 9.0, 1.8, rgb(0xFF2A1A));
        builder.footswitch(0.0, 106.0, 6.6);
        builder.finish_with(pedal::THICKNESS, 6.0, cover, self.art())
    }
}
