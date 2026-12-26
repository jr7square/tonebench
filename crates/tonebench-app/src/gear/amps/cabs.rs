//! Speaker cabinets that look like the ones an impulse response was made of, with
//! the right number of speakers.

use std::path::Path;

use glam::Vec2;

use super::names::{contains, texts_of};
use super::{Design, Place, rgb};
use crate::scene::{Art, Finish, KnobStyle};

macro_rules! cabs {
    ($($(#[$doc:meta])* $cab:ident = $id:literal, $paint:literal, $about:literal);* $(;)?) => {
        /// The box behind an impulse response.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Cab {
            $($(#[$doc])* $cab,)*
        }

        impl Cab {
            pub(super) const ALL: &[Self] = &[$(Self::$cab),*];

            pub(super) fn id(self) -> &'static str {
                match self {
                    $(Self::$cab => $id,)*
                }
            }

            pub(super) fn about(self) -> &'static str {
                match self {
                    $(Self::$cab => $about,)*
                }
            }

            pub(super) fn art(self) -> Art {
                match self {
                    $(Self::$cab => Art {
                        name: $id,
                        source: concat!(
                            include_str!("common.wgsl"),
                            include_str!("cabs.wgsl"),
                            "fn paint(p: vec2f) -> Ink { return ", $paint, "(p); }",
                        ),
                    },)*
                }
            }
        }
    };
}

cabs!(
    /// One small speaker, in sea green.
    Small = "cab-1x10", "small", "Small cabinet with one speaker";
    /// One twelve-inch speaker in oiled wood.
    Open = "cab-1x12", "open", "Cabinet with one twelve-inch speaker";
    /// One fifteen-inch speaker in blue.
    Large = "cab-1x15", "large", "Cabinet with one fifteen-inch speaker";
    /// Two speakers behind silver cloth.
    Silver = "cab-2x12", "silver", "Cabinet with two speakers";
    /// Two speakers behind a lattice of diamonds.
    Diamonds = "cab-2x12-diamonds", "diamonds", "British cabinet with two speakers";
    /// Four ten-inch speakers in tweed.
    Tweed = "cab-4x10", "tweed", "Cabinet with four ten-inch speakers";
    /// The lower half of a British stack.
    British = "cab-4x12", "british", "Cabinet with four twelve-inch speakers";
    /// Four speakers behind steel mesh.
    Mesh = "cab-4x12-mesh", "mesh", "High-gain cabinet with four speakers";
    /// Four speakers in bright orange.
    Orange = "cab-4x12-orange", "basket", "Orange cabinet with four speakers";
    /// The tower for bass, with eight ten-inch speakers.
    Tower = "cab-8x10", "tower", "Bass cabinet with eight ten-inch speakers";
);

pub(super) fn design(cab: Cab) -> Design {
    let light = rgb(0xF2EEE4);
    let coal = rgb(0x141416);
    let black = Finish::Tolex(rgb(0x19191B));
    let gold = KnobStyle::Capped(rgb(0xE2B75C));
    let chrome = KnobStyle::Capped(rgb(0xD6DADF));
    let look = |size: [f32; 2], cover, panel, ink, knob, lamp| Design {
        size: Vec2::from(size),
        stand: 0.0,
        corner: 6.0,
        cover,
        place: Place::Below,
        panel,
        ink,
        knob,
        lamp: rgb(lamp),
    };
    let coat = |color| Finish::PowderCoat(rgb(color));
    let metal = |color| Finish::BrushedMetal(rgb(color));
    match cab {
        Cab::Small => look(
            [184.0, 172.0],
            coat(0x5FA596),
            coat(0xF1E8D2),
            coal,
            KnobStyle::Cream,
            0xFF7A1F,
        ),
        Cab::Open => look(
            [188.0, 196.0],
            coat(0x9A5A2A),
            coat(0x1B1713),
            rgb(0xF0D6A0),
            gold,
            0xFFB347,
        ),
        Cab::Large => look(
            [200.0, 214.0],
            coat(0x1D3A66),
            metal(0xD2D6DA),
            rgb(0x0C1C3C),
            chrome,
            0x4DA8FF,
        ),
        Cab::Silver => look(
            [252.0, 178.0],
            black,
            coat(0x121214),
            light,
            KnobStyle::Bakelite,
            0xFF2A1A,
        ),
        Cab::Diamonds => look(
            [252.0, 178.0],
            black,
            coat(0x6B2A20),
            rgb(0xF5EBD3),
            KnobStyle::Pointer(rgb(0x121214)),
            0xFF2A1A,
        ),
        Cab::Tweed => look(
            [204.0, 216.0],
            coat(0xC79A4E),
            metal(0xC9CCD0),
            coal,
            KnobStyle::Pointer(rgb(0x1A1413)),
            0xFF2A1A,
        ),
        Cab::British => look([216.0, 236.0], black, metal(0xE0B862), coal, gold, 0xFF2A1A),
        Cab::Mesh => look(
            [216.0, 236.0],
            Finish::Tolex(rgb(0x121214)),
            coat(0x141416),
            light,
            KnobStyle::Metal,
            0xFF2A1A,
        ),
        Cab::Orange => look(
            [216.0, 236.0],
            Finish::Tolex(rgb(0xE8641A)),
            coat(0xF0EADB),
            coal,
            KnobStyle::Fluted,
            0xFF7A1F,
        ),
        Cab::Tower => look(
            [184.0, 284.0],
            black,
            metal(0xD2D6DA),
            rgb(0x0C1C3C),
            chrome,
            0x4DA8FF,
        ),
    }
}

/// Makers and models whose cabinets have a look of their own.
const FAMILIES: &[(Cab, &[&str])] = &[
    (Cab::Orange, &["orange", "ppc412", "ppc"]),
    (
        Cab::British,
        &[
            "marshall", "1960", "1960a", "1960b", "1960ax", "1960bx", "1960tv", "friedman",
        ],
    ),
    (
        Cab::Mesh,
        &[
            "mesa",
            "boogie",
            "recto",
            "rectifier",
            "evh",
            "5150",
            "5153",
            "6505",
            "peavey",
            "engl",
            "diezel",
            "bogner",
            "framus",
            "zilla",
            "oversized",
        ],
    ),
    (
        Cab::Diamonds,
        &["vox", "ac30", "ac 30", "matchless", "bad cat"],
    ),
];

/// Speakers that are common in some of them. They do not tell how many there are.
const SPEAKERS: &[(Cab, &[&str])] = &[
    (Cab::Mesh, &["v30", "vintage 30"]),
    (Cab::British, &["greenback", "g12m"]),
    (Cab::Diamonds, &["alnico blue"]),
];

/// Those known by a model's name, when nothing says how many speakers there are.
const MODELS: &[(Cab, &[&str])] = &[
    (Cab::Tower, &["svt", "ampeg", "fridge", "vintage bass"]),
    (Cab::Large, &["b15", "b 15", "portaflex"]),
    (Cab::Tweed, &["bassman", "super reverb"]),
    (Cab::Small, &["princeton", "champ"]),
    (Cab::Open, &["deluxe", "ac15", "ac 15", "blues junior"]),
    (Cab::Silver, &["twin", "jc120", "jc 120", "jazz chorus"]),
];

/// The cabinet of an impulse response, going by the name of its file and then of
/// its folder, or nothing if there is no telling.
pub(super) fn recognise(path: &Path) -> Option<Cab> {
    texts_of(path).iter().find_map(|words| {
        let known = |list: &[(Cab, &[&str])]| {
            let mut list = list.iter();
            let found = list.find(|(_, names)| names.iter().any(|name| contains(words, name)));
            found.map(|(cab, _)| *cab)
        };
        let maker = known(FAMILIES);
        let like = || maker.or_else(|| known(SPEAKERS));
        // The number of speakers comes first, so that none is shown too many.
        match speakers(words) {
            Some((1, 8 | 10)) => Some(Cab::Small),
            Some((1, 12)) => Some(Cab::Open),
            Some((1, 15)) => Some(Cab::Large),
            Some((2, _)) => Some(match like() {
                Some(Cab::Diamonds) => Cab::Diamonds,
                _ => Cab::Silver,
            }),
            Some((4, 10)) => Some(Cab::Tweed),
            Some((4, 12)) => Some(match like() {
                Some(cab @ (Cab::Mesh | Cab::Orange)) => cab,
                _ => Cab::British,
            }),
            Some((8, 10)) => Some(Cab::Tower),
            Some(_) => None,
            None => known(MODELS).or(maker),
        }
    })
}

/// How many speakers of how many inches, from `4x12`, `4 x 12` or `412`.
fn speakers(words: &[String]) -> Option<(u32, u32)> {
    let size = |count: &str, inches: &str| {
        let found = (count.parse().ok()?, inches.parse().ok()?);
        (matches!(found.0, 1 | 2 | 4 | 6 | 8) && matches!(found.1, 8 | 10 | 12 | 15))
            .then_some(found)
    };
    let digits = |text: &str| -> String { text.chars().take_while(char::is_ascii_digit).collect() };
    let apart = words.windows(3).find_map(|three| match three {
        [count, x, inches] if x == "x" => size(count, &digits(inches)),
        _ => None,
    });
    let joined = || {
        words.iter().find_map(|word| {
            let (count, inches) = word.split_once('x')?;
            size(count, &digits(inches))
        })
    };
    let short = || {
        words.iter().find_map(|word| {
            // Also in the middle, as in `ppc412`.
            let mut runs = word.split(|c: char| !c.is_ascii_digit());
            runs.find_map(|run| (run.len() == 3).then(|| size(&run[..1], &run[1..]))?)
        })
    };
    apart.or_else(joined).or_else(short)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cabinets_have_as_many_speakers_as_their_names_say() {
        for (file, expected) in [
            // Those that come with the application.
            ("1x12 Open Back.wav", Some(Cab::Open)),
            ("2x12 Open Back.wav", Some(Cab::Silver)),
            ("4x12 Closed Back.wav", Some(Cab::British)),
            ("8x10 Bass.wav", Some(Cab::Tower)),
            ("4×12 room.wav", Some(Cab::British)),
            ("cab 4 x 12 sm57.wav", Some(Cab::British)),
            ("bg412s-balls-v30-sm57.wav", Some(Cab::Mesh)),
            ("Mesa_Recto_4x12_V30.wav", Some(Cab::Mesh)),
            ("Marshall 1960A V30 cap edge.wav", Some(Cab::British)),
            ("PPC412 r121.wav", Some(Cab::Orange)),
            ("Vox AC30 2x12 blue.wav", Some(Cab::Diamonds)),
            ("Vox 1x12.wav", Some(Cab::Open)),
            ("ampeg svt.wav", Some(Cab::Tower)),
            ("410 bass.wav", Some(Cab::Tweed)),
            ("115.wav", Some(Cab::Large)),
            ("tweed 1x8.wav", Some(Cab::Small)),
            ("rigs/Orange/sm57 edge.wav", Some(Cab::Orange)),
            // No telling, or none that looks like it.
            ("V30 sm57.wav", None),
            ("6x10.wav", None),
            ("my cab 3.wav", None),
            ("mix 1200.wav", None),
        ] {
            assert_eq!(recognise(Path::new(file)), expected, "{file}");
        }
    }
}
