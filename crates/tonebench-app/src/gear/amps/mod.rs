//! Amplifiers and cabinets that look like the one a capture was made of.
//!
//! Each look has the covering, grille cloth, panel and knobs that a family of
//! real amps is known by. None shows a maker's name or logo.

mod cabs;
mod names;
mod stomp;

use glam::{Vec2, Vec3};
use tonebench_dsp::Descriptor;

pub use cabs::Cab;
pub use names::{guess, is_telling, recognise};
pub use stomp::{Paint, Stomp, Stompbox};

use super::builder::{Builder, LABEL_OFFSET, Name};
use super::design::rgb;
use super::is_switch;
use crate::scene::{Art, Face, Finish, KnobStyle};

macro_rules! amps {
    ($($(#[$doc:meta])* $amp:ident = $name:literal, $head:literal, $rig:literal, $paint:literal);* $(;)?) => {
        /// A family of amps.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Amp {
            $($(#[$doc])* $amp,)*
        }

        impl Amp {
            const ALL: &[Self] = &[$(Self::$amp),*];

            fn id(self, form: Form) -> &'static str {
                match (self, form) {
                    $((Self::$amp, Form::Head) => concat!("amp-", $name),
                    (Self::$amp, Form::Rig) => concat!("rig-", $name),)*
                }
            }

            fn about(self, form: Form) -> &'static str {
                match (self, form) {
                    $((Self::$amp, Form::Head) => $head,
                    (Self::$amp, Form::Rig) => $rig,)*
                }
            }

            fn source(self, form: Form) -> &'static str {
                match (self, form) {
                    $((Self::$amp, Form::Head) => concat!(
                        include_str!("common.wgsl"),
                        include_str!("cabs.wgsl"),
                        include_str!(concat!($name, ".wgsl")),
                        "fn paint(p: vec2f) -> Ink { return head(p); }",
                    ),
                    (Self::$amp, Form::Rig) => concat!(
                        include_str!("common.wgsl"),
                        include_str!("cabs.wgsl"),
                        include_str!(concat!($name, ".wgsl")),
                        "fn paint(p: vec2f) -> Ink { ", $paint, " }",
                    ),)*
                }
            }
        }
    };
}

// The last text paints the amp with its speakers: a combo, which has its controls on
// top, or a head on its cabinet.
amps!(
    /// American amps of the sixties: black, with silver cloth.
    Blackface = "blackface", "American head of the sixties", "American combo of the sixties",
        "ABOVE = true; return silver(p);";
    /// American amps of the fifties, in lacquered tweed.
    Tweed = "tweed", "American head of the fifties", "American combo of the fifties",
        "ABOVE = true; return tweed(p);";
    /// British amps: black with gold piping and a gold panel.
    Plexi = "plexi", "British head", "British stack",
        "if on_head(p) { return head(to_head(p)); } return stand(p, british(to_cab(p)));";
    /// British amps with diamonds in their cloth.
    Chime = "chime", "Chiming British head", "British combo",
        "ABOVE = true; return diamonds(p);";
    /// Amps behind a sheet of tread plate.
    Rectifier = "rectifier", "Californian high-gain head", "Californian high-gain stack",
        "if on_head(p) { return head(to_head(p)); } return stand(p, mesh(to_cab(p)));";
    /// Small Californian amps in hardwood and wicker.
    Hardwood = "hardwood", "Californian head", "Californian combo",
        "return combo(p);";
    /// Black amps with a steel mesh and a silver panel.
    Block = "block", "American high-gain head", "American high-gain stack",
        "if on_head(p) { return head(to_head(p)); } return stand(p, mesh(to_cab(p)));";
    /// Ivory amps with a black mesh.
    Ivory = "ivory", "Modern high-gain head", "Modern high-gain stack",
        "if on_head(p) { return head(to_head(p)); } return stand(p, mesh(to_cab(p)));";
    /// Bright orange amps.
    Orange = "orange", "British head in orange", "British stack in orange",
        "if on_head(p) { return head(to_head(p)); } return stand(p, basket(to_cab(p)));";
    /// Black British amps with white piping.
    Stage = "stage", "Loud and clean British head", "Loud and clean British stack",
        "if on_head(p) { return head(to_head(p)); } return stand(p, cabinet(to_cab(p)));";
    /// Grey solid-state amps.
    Jazz = "jazz", "Solid-state head", "Solid-state combo",
        "return combo(p);";
    /// Bass amps with blue and silver cloth.
    Bass = "bass", "Bass head", "Bass stack",
        "if on_head(p) { return head(to_head(p)); } return stand(p, checked(to_cab(p), vec2f(4.0, 2.0)));";
    /// Hand-made amps in suede.
    Boutique = "boutique", "Hand-made head", "Hand-made stack",
        "if on_head(p) { return head(to_head(p)); } return stand(p, cabinet(to_cab(p)));";
    /// Hot-rodded amps in purple.
    Lead = "lead", "Hot-rodded lead head", "Hot-rodded lead stack",
        "if on_head(p) { return head(to_head(p)); } return stand(p, mesh(to_cab(p)));";
    /// German amps in steel, lit from inside.
    Steel = "steel", "German high-gain head", "German high-gain stack",
        "if on_head(p) { return head(to_head(p)); } return stand(p, mesh(to_cab(p)));";
    /// One that is like no other, or not known.
    Plain = "plain", "Amp head", "Amp and cab in one",
        "return combo(p);";
);

/// How much of an amp was captured.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Form {
    /// Only the head, which needs a cabinet after it.
    Head,
    /// The amp with its speakers.
    Rig,
}

/// What the gear of a capture looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Look {
    /// An amp without speakers.
    Head(Amp),
    /// An amp with its speakers: a combo, or a head on its cabinet.
    Rig(Amp),
    /// A stompbox.
    Pedal(Stompbox),
    /// A speaker cabinet.
    Cab(Cab),
}

impl Look {
    /// Every look there is.
    pub fn all() -> impl Iterator<Item = Self> {
        let amps = Amp::ALL.iter().copied();
        let cabs = Cab::ALL.iter().copied().map(Self::Cab);
        amps.flat_map(|amp| [Self::Head(amp), Self::Rig(amp)])
            .chain(Stompbox::all().map(Self::Pedal))
            .chain(cabs)
    }

    /// The effect that plays captures of such gear.
    pub fn effect_id(self) -> &'static str {
        match self {
            Self::Cab(_) => "cab",
            _ => "nam",
        }
    }

    /// Tells it from all others.
    pub fn id(self) -> &'static str {
        match self {
            Self::Head(amp) => amp.id(Form::Head),
            Self::Rig(amp) => amp.id(Form::Rig),
            Self::Pedal(stompbox) => stompbox.id(),
            Self::Cab(cab) => cab.id(),
        }
    }

    /// Says what sort of gear it is.
    pub fn about(self) -> &'static str {
        match self {
            Self::Head(amp) => amp.about(Form::Head),
            Self::Rig(amp) => amp.about(Form::Rig),
            Self::Pedal(stompbox) => stompbox.stomp().about(),
            Self::Cab(cab) => cab.about(),
        }
    }

    fn art(self) -> Art {
        let source = match self {
            Self::Head(amp) => amp.source(Form::Head),
            Self::Rig(amp) => amp.source(Form::Rig),
            Self::Pedal(stompbox) => return stompbox.art(),
            Self::Cab(cab) => return cab.art(),
        };
        Art {
            name: self.id(),
            source,
        }
    }
}

/// `common.wgsl` leaves room for these.
const BORDER: f32 = 9.0;
const PANEL: f32 = 38.0;
/// Panel space at each end, for the lamp and the switch.
const END: f32 = 28.0;
/// Heads are low and wide. Bass heads are a little larger.
const HEAD: Vec2 = Vec2::new(238.0, 122.0);
const COMBO: Vec2 = Vec2::new(226.0, 208.0);
/// Height of the cabinet below a head. `common.wgsl` has the same.
const STAND: f32 = 142.0;

/// Where the controls are.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Above,
    Below,
}

struct Design {
    size: Vec2,
    /// How much of its height is a cabinet below the amp.
    stand: f32,
    corner: f32,
    cover: Finish,
    place: Place,
    panel: Finish,
    ink: Vec3,
    knob: KnobStyle,
    lamp: Vec3,
}

fn design(amp: Amp, form: Form) -> Design {
    let mut design = amp_design(amp);
    match (form, design.place) {
        (Form::Head, _) => {}
        (Form::Rig, Place::Above) => design.size = COMBO,
        (Form::Rig, Place::Below) => {
            design.size.y += STAND;
            design.stand = STAND;
        }
    }
    design
}

/// That of a head. Where its controls are above, the whole amp is a combo.
fn amp_design(amp: Amp) -> Design {
    let black = Finish::Tolex(rgb(0x19191B));
    let (cream, coal) = (rgb(0xF5EBD3), rgb(0x141416));
    let red = rgb(0xFF2A1A);
    match amp {
        Amp::Blackface => Design {
            size: HEAD,
            stand: 0.0,
            corner: 5.0,
            cover: black,
            place: Place::Above,
            panel: Finish::PowderCoat(rgb(0x121214)),
            ink: rgb(0xF2F2EE),
            knob: KnobStyle::Bakelite,
            lamp: red,
        },
        Amp::Tweed => Design {
            size: HEAD,
            stand: 0.0,
            corner: 7.0,
            cover: Finish::PowderCoat(rgb(0xC79A4E)),
            place: Place::Above,
            panel: Finish::BrushedMetal(rgb(0xC9CCD0)),
            ink: coal,
            knob: KnobStyle::Pointer(rgb(0x1A1413)),
            lamp: red,
        },
        Amp::Plexi => Design {
            size: HEAD,
            stand: 0.0,
            corner: 5.0,
            cover: black,
            place: Place::Below,
            panel: Finish::BrushedMetal(rgb(0xE0B862)),
            ink: coal,
            knob: KnobStyle::Capped(rgb(0xE2B75C)),
            lamp: red,
        },
        Amp::Chime => Design {
            size: HEAD,
            stand: 0.0,
            corner: 5.0,
            cover: black,
            place: Place::Above,
            panel: Finish::PowderCoat(rgb(0x6B2A20)),
            ink: cream,
            knob: KnobStyle::Pointer(rgb(0x121214)),
            lamp: red,
        },
        Amp::Rectifier => Design {
            size: HEAD,
            stand: 0.0,
            corner: 5.0,
            cover: Finish::Tolex(rgb(0x121214)),
            place: Place::Below,
            panel: Finish::PowderCoat(rgb(0x141416)),
            ink: rgb(0xE8E8E8),
            knob: KnobStyle::Metal,
            lamp: red,
        },
        Amp::Hardwood => Design {
            size: HEAD,
            stand: 0.0,
            corner: 5.0,
            cover: Finish::PowderCoat(rgb(0x7A4322)),
            place: Place::Above,
            panel: Finish::PowderCoat(rgb(0x161514)),
            ink: cream,
            knob: KnobStyle::Fluted,
            lamp: red,
        },
        Amp::Block => Design {
            size: HEAD,
            stand: 0.0,
            corner: 5.0,
            cover: black,
            place: Place::Below,
            panel: Finish::BrushedMetal(rgb(0xAEB1B6)),
            ink: coal,
            knob: KnobStyle::Fluted,
            lamp: red,
        },
        Amp::Ivory => Design {
            size: HEAD,
            stand: 0.0,
            corner: 5.0,
            cover: Finish::Tolex(rgb(0xDDD4BD)),
            place: Place::Below,
            panel: Finish::PowderCoat(rgb(0x161618)),
            ink: cream,
            knob: KnobStyle::Cream,
            lamp: rgb(0x3D8BFF),
        },
        Amp::Orange => Design {
            size: HEAD,
            stand: 0.0,
            corner: 6.0,
            cover: Finish::Tolex(rgb(0xE8641A)),
            place: Place::Below,
            panel: Finish::PowderCoat(rgb(0xF0EADB)),
            ink: coal,
            knob: KnobStyle::Fluted,
            lamp: rgb(0xFF7A1F),
        },
        Amp::Stage => Design {
            size: HEAD,
            stand: 0.0,
            corner: 4.0,
            cover: Finish::Tolex(rgb(0x141416)),
            place: Place::Below,
            panel: Finish::BrushedMetal(rgb(0x55585D)),
            ink: rgb(0xF4F4F4),
            knob: KnobStyle::Pointer(rgb(0x0F0F10)),
            lamp: red,
        },
        Amp::Jazz => Design {
            size: HEAD,
            stand: 0.0,
            corner: 4.0,
            cover: Finish::Tolex(rgb(0x3A3D40)),
            place: Place::Above,
            panel: Finish::BrushedMetal(rgb(0x2A2C30)),
            ink: rgb(0xDDE9F2),
            knob: KnobStyle::Capped(rgb(0xC6CBD1)),
            lamp: red,
        },
        Amp::Bass => Design {
            size: Vec2::new(246.0, 126.0),
            stand: 0.0,
            corner: 5.0,
            cover: black,
            place: Place::Below,
            panel: Finish::BrushedMetal(rgb(0xD2D6DA)),
            ink: rgb(0x0C1C3C),
            knob: KnobStyle::Capped(rgb(0xD6DADF)),
            lamp: red,
        },
        Amp::Boutique => Design {
            size: HEAD,
            stand: 0.0,
            corner: 6.0,
            cover: Finish::PowderCoat(rgb(0x6E6A66)),
            place: Place::Below,
            panel: Finish::PowderCoat(rgb(0x1B1A19)),
            ink: rgb(0xEBCF93),
            knob: KnobStyle::Capped(rgb(0xDDB468)),
            lamp: rgb(0xFFB347),
        },
        Amp::Lead => Design {
            size: HEAD,
            stand: 0.0,
            corner: 5.0,
            cover: Finish::Tolex(rgb(0x4B2A66)),
            place: Place::Below,
            panel: Finish::PowderCoat(rgb(0x141316)),
            ink: rgb(0xF1ECF6),
            knob: KnobStyle::Pointer(rgb(0xEDE8DC)),
            lamp: red,
        },
        Amp::Steel => Design {
            size: HEAD,
            stand: 0.0,
            corner: 4.0,
            cover: Finish::Tolex(rgb(0x131416)),
            place: Place::Below,
            panel: Finish::BrushedMetal(rgb(0x3E4247)),
            ink: rgb(0xEAF2FA),
            knob: KnobStyle::Metal,
            lamp: rgb(0x4DA8FF),
        },
        Amp::Plain => Design {
            size: HEAD,
            stand: 0.0,
            corner: 6.0,
            cover: Finish::Tolex(rgb(0x1D1C1F)),
            place: Place::Above,
            panel: Finish::BrushedMetal(rgb(0x2B2A2C)),
            ink: rgb(0xFFF0D2),
            knob: KnobStyle::Capped(rgb(0xE2B468)),
            lamp: rgb(0xFF7A1F),
        },
    }
}

/// The face of an effect that plays a capture of such gear.
pub fn face(effect: &Descriptor, look: Look) -> Face {
    let design = match look {
        Look::Head(amp) => design(amp, Form::Head),
        Look::Rig(amp) => design(amp, Form::Rig),
        Look::Cab(cab) => cabs::design(cab),
        Look::Pedal(stompbox) => return stompbox.face(effect),
    };
    let Design {
        size, stand, ink, ..
    } = design;
    let mut builder = Builder::new(size);
    let y = match design.place {
        Place::Above => BORDER + PANEL / 2.0,
        Place::Below => size.y - stand - BORDER - PANEL / 2.0,
    };
    let panel = Vec2::new(size.x - 2.0 * BORDER, PANEL);
    builder.plate(0.0, y, panel, 2.0, 0.8, design.panel);
    builder.screws(0.0, y, panel);
    let count = effect.params.len();
    let pitch = ((panel.x - 2.0 * END) / count.max(1) as f32).min(36.0);
    let knob_y = y - LABEL_OFFSET / 2.0 - 0.6;
    for (param, spec) in effect.params.iter().enumerate() {
        let x = (param as f32 - (count - 1) as f32 / 2.0) * pitch;
        let text = &spec.name.to_uppercase();
        let name = Name { param, text };
        if is_switch(spec) {
            builder.toggle(x, knob_y, name, ink);
        } else {
            builder.knob(x, knob_y, 8.0, design.knob, name, ink);
        }
    }
    let end = (panel.x - END) / 2.0;
    builder.led(-end, y, 3.2, design.lamp);
    builder.footswitch(end, y, 6.0);
    builder.finish_with(60.0, design.corner, design.cover, look.art())
}
