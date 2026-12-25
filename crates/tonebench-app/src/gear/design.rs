//! Colours, materials and lettering of each pedal.

use glam::Vec3;

use crate::scene::{Finish, KnobStyle};

/// How a pedal looks, apart from where its controls go.
#[derive(Clone, Copy)]
pub struct Design {
    pub finish: Finish,
    /// Lettering on the enclosure.
    pub ink: Vec3,
    /// Colour of the glyph.
    pub accent: Vec3,
    /// Second glyph colour, on every other bar.
    pub accent2: Vec3,
    pub knob: KnobStyle,
    pub led: Vec3,
    pub corner: f32,
    pub lettering: Lettering,
    /// Plate under the knobs, and the ink printed on it.
    pub panel: Option<(Finish, Vec3)>,
    /// Rubber treads around the footswitch.
    pub treads: bool,
}

/// How the pedal's name is set.
#[derive(Clone, Copy)]
pub enum Lettering {
    Capitals,
    Title,
    Lowercase,
}

impl Lettering {
    pub fn apply(self, name: &str) -> String {
        match self {
            Self::Capitals => name.to_uppercase(),
            Self::Title => name.to_owned(),
            Self::Lowercase => name.to_lowercase(),
        }
    }
}

/// Converts a familiar sRGB hex colour to linear RGB.
pub fn rgb(hex: u32) -> Vec3 {
    let channel = |shift: u32| {
        let c = ((hex >> shift) & 0xff) as f32 / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    Vec3::new(channel(16), channel(8), channel(0))
}

const RED: Vec3 = Vec3::new(1.0, 0.06, 0.03);
const AMBER: Vec3 = Vec3::new(1.0, 0.42, 0.04);
const GREEN: Vec3 = Vec3::new(0.12, 1.0, 0.25);
const BLUE: Vec3 = Vec3::new(0.08, 0.35, 1.0);
const WHITE: Vec3 = Vec3::new(1.0, 0.9, 0.75);
const VIOLET: Vec3 = Vec3::new(0.55, 0.15, 1.0);

/// The design for an effect. Unknown effects always get the same one of a few
/// spare colourways.
pub fn design(id: &str) -> Design {
    use Finish::{BrushedMetal, MetalFlake, PowderCoat};
    use Lettering::{Capitals, Lowercase, Title};

    let plain = |finish, ink, accent, knob, led| Design {
        finish,
        ink: rgb(ink),
        accent: rgb(accent),
        accent2: rgb(accent),
        knob,
        led,
        corner: 6.0,
        lettering: Capitals,
        panel: None,
        treads: false,
    };
    match id {
        "gain" => Design {
            corner: 8.0,
            lettering: Lowercase,
            ..plain(
                PowderCoat(rgb(0xEDE3CC)),
                0x2A2320,
                0xD4552B,
                KnobStyle::Fluted,
                AMBER,
            )
        },
        "eq" => plain(
            PowderCoat(rgb(0x4A5F70)),
            0xF1EBDD,
            0xE9B44C,
            KnobStyle::Metal,
            GREEN,
        ),
        "gate" => Design {
            corner: 3.5,
            ..plain(
                PowderCoat(rgb(0x3A3D42)),
                0xF2F2EE,
                0xE5533D,
                KnobStyle::Metal,
                RED,
            )
        },
        "compressor" => Design {
            panel: Some((BrushedMetal(rgb(0xD3D6D8)), rgb(0x16263A))),
            ..plain(
                PowderCoat(rgb(0x8DB3C9)),
                0x13243A,
                0x13243A,
                KnobStyle::Bakelite,
                WHITE,
            )
        },
        "overdrive" => Design {
            corner: 8.0,
            lettering: Title,
            ..plain(
                PowderCoat(rgb(0xB8452F)),
                0xFFF3DC,
                0xF6C46A,
                KnobStyle::Cream,
                AMBER,
            )
        },
        "distortion" => Design {
            corner: 3.5,
            ..plain(
                MetalFlake(rgb(0x7A1622)),
                0xF8EDE6,
                0xF8EDE6,
                KnobStyle::Metal,
                WHITE,
            )
        },
        "fuzz" => Design {
            corner: 11.0,
            lettering: Lowercase,
            ..plain(
                MetalFlake(rgb(0x5C2B66)),
                0xFBE6EE,
                0xF29BB5,
                KnobStyle::Cream,
                VIOLET,
            )
        },
        "chorus" => Design {
            corner: 9.0,
            lettering: Lowercase,
            accent2: rgb(0xE8674F),
            ..plain(
                PowderCoat(rgb(0xA8D5C2)),
                0x143B38,
                0x1D5C57,
                KnobStyle::Bakelite,
                BLUE,
            )
        },
        "phaser" => Design {
            lettering: Title,
            ..plain(
                MetalFlake(rgb(0x0E6468)),
                0xF0FAF2,
                0x9FE3C8,
                KnobStyle::Cream,
                GREEN,
            )
        },
        "flanger" => Design {
            corner: 4.0,
            ..plain(
                BrushedMetal(rgb(0xD99A6E)),
                0x24130B,
                0x4A2212,
                KnobStyle::Fluted,
                RED,
            )
        },
        "tremolo" => Design {
            corner: 9.0,
            lettering: Title,
            panel: Some((PowderCoat(rgb(0xF6ECD2)), rgb(0x40260F))),
            ..plain(
                PowderCoat(rgb(0xE5B84B)),
                0x40260F,
                0x7A3B12,
                KnobStyle::Bakelite,
                RED,
            )
        },
        "wah" => Design {
            corner: 5.0,
            treads: true,
            ..plain(
                PowderCoat(rgb(0x2C5A45)),
                0xF3EBD3,
                0xD9B65C,
                KnobStyle::Metal,
                AMBER,
            )
        },
        "delay" => Design {
            panel: Some((BrushedMetal(rgb(0xD9C9A8)), rgb(0x141E3C))),
            ..plain(
                MetalFlake(rgb(0x1D2E5E)),
                0xF4E9CF,
                0xE7B75F,
                KnobStyle::Fluted,
                AMBER,
            )
        },
        "reverb" => Design {
            corner: 9.0,
            lettering: Lowercase,
            ..plain(
                MetalFlake(rgb(0xC4BEE0)),
                0x292350,
                0x4B3F96,
                KnobStyle::Fluted,
                BLUE,
            )
        },
        _ => {
            let (finish, ink, accent, knob, led) = match seed(id) % 5 {
                0 => (0x46566B, 0xF5F0E4, 0xF0B66A, KnobStyle::Cream, AMBER),
                1 => (0xD8A7A0, 0x3B1A20, 0x8C2F39, KnobStyle::Fluted, RED),
                2 => (0xB9C4A0, 0x24301A, 0x4F6B2C, KnobStyle::Bakelite, GREEN),
                3 => (0x6E3F2C, 0xFAEBD6, 0xEAA15A, KnobStyle::Metal, WHITE),
                _ => (0xD5D0C4, 0x26292E, 0x2F6F8F, KnobStyle::Fluted, BLUE),
            };
            plain(PowderCoat(rgb(finish)), ink, accent, knob, led)
        }
    }
}

/// Stable hash (FNV-1a), so unknown effects look the same in every session.
pub fn seed(id: &str) -> u32 {
    id.bytes().fold(0x811c_9dc5, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}
