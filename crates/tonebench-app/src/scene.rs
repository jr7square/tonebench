//! What is on the board, independent of how it is drawn.
//!
//! Lengths are millimetres. X points right and Y points down. Heights point out
//! of the board, towards the viewer. Colours are linear RGB.

use glam::{Vec2, Vec3};

/// One frame's worth of board.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    /// What part of the board is visible.
    pub camera: Camera,
    /// The only light source.
    pub light: Light,
    /// Gear in drawing order, bottom first.
    pub items: Vec<Item>,
    /// Patch cables.
    pub cables: Vec<Cable>,
}

/// Maps the board to the viewport.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    /// Board position at the centre of the viewport.
    pub center: Vec2,
    /// Physical pixels per millimetre.
    pub pixels_per_mm: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            center: Vec2::ZERO,
            pixels_per_mm: 3.0,
        }
    }
}

/// A distant soft light.
#[derive(Clone, Copy, Debug)]
pub struct Light {
    /// Unit vector from the board towards the light.
    pub direction: Vec3,
    /// Colour and strength.
    pub color: Vec3,
    /// Light arriving evenly from everywhere.
    pub ambient: Vec3,
}

impl Default for Light {
    fn default() -> Self {
        Self {
            direction: Vec3::new(-0.45, -0.6, 0.66).normalize(),
            color: Vec3::new(1.0, 0.96, 0.9) * 2.6,
            ambient: Vec3::new(0.2, 0.22, 0.26),
        }
    }
}

/// One piece of gear.
#[derive(Clone, Debug)]
pub struct Item {
    /// Its design.
    pub face: &'static Face,
    /// Where it is.
    pub pose: Pose,
    /// State of its controls.
    pub controls: Controls,
    /// Index into `face.parts` of the part under the pointer or keyboard focus.
    pub highlighted: Option<usize>,
    /// Half the distance between the left and right sockets, for the inputs and
    /// the outputs of lane A and lane B. Zero is a single socket.
    pub spread: [[f32; 2]; 2],
}

impl Item {
    /// Sockets relative to the centre, and whether each is an output.
    pub fn jacks(&self) -> impl Iterator<Item = (Vec2, bool)> + '_ {
        let sockets = || {
            self.face.parts.iter().filter_map(|part| match part.kind {
                PartKind::Jack { output } => Some((part.center, output)),
                _ => None,
            })
        };
        sockets().flat_map(move |(center, output)| {
            let is_lower = sockets().any(|(other, o)| o == output && other.y < center.y);
            let spread = self.spread[usize::from(output)][usize::from(is_lower)];
            let one = [-spread, spread].map(|y| (center + Vec2::new(0.0, y), output));
            one.into_iter().take(if spread > 0.0 { 2 } else { 1 })
        })
    }
}

/// Placement of an item.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    /// Centre on the board.
    pub center: Vec2,
    /// Height above the board. Zero rests on it.
    pub lift: f32,
    /// Lean in radians. Positive X raises the left edge, positive Y the top.
    pub tilt: Vec2,
    /// Opacity, for gear entering and leaving.
    pub opacity: f32,
}

/// Animated control state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Controls {
    /// Knob travel in `0.0..=1.0`, indexed by effect parameter.
    pub knobs: Vec<f32>,
    /// Footswitch depth, from zero (up) to one (fully down).
    pub pressed: f32,
    /// The same for the switch to tap the tempo with.
    pub tapped: f32,
    /// LED brightness, normally `0.0..=1.0`.
    pub led: f32,
}

impl Controls {
    /// Travel of a parameter, zero if it is unknown.
    #[must_use]
    pub fn travel(&self, param: usize) -> f32 {
        self.knobs.get(param).copied().unwrap_or(0.0)
    }
}

/// A cable as a smooth line through its points.
#[derive(Clone, Debug)]
pub struct Cable {
    /// Board position (XY) and height (Z) of each point.
    pub points: Vec<Vec3>,
    /// Thickness radius.
    pub radius: f32,
    /// Jacket colour.
    pub color: Vec3,
}

/// The unchanging design of a piece of gear.
#[derive(Clone, Debug)]
pub struct Face {
    /// Width and length.
    pub size: Vec2,
    /// Height of the top surface above the board.
    pub height: f32,
    /// Corner radius.
    pub corner: f32,
    /// Enclosure material.
    pub finish: Finish,
    /// Artwork over the finish.
    pub art: Option<Art>,
    /// Parts in drawing order.
    pub parts: Vec<Part>,
}

/// Artwork covering an enclosure, painted by the graphics card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Art {
    /// Identifies it; two different sources must not share a name.
    pub name: &'static str,
    /// Shader source that defines `paint`; see `render/shaders/art.wgsl`.
    pub source: &'static str,
}

/// Something mounted on a face.
#[derive(Clone, Debug)]
pub struct Part {
    /// Offset from the centre of the face.
    pub center: Vec2,
    /// What it is.
    pub kind: PartKind,
}

/// Kinds of parts.
#[derive(Clone, Debug)]
pub enum PartKind {
    /// Rotary control. Travel 0 to 1 turns it from -150 to +150 degrees, where
    /// zero degrees points up.
    Knob {
        /// Index of the effect parameter it controls.
        param: usize,
        /// Radius of the skirt.
        radius: f32,
        /// Shape and material.
        style: KnobStyle,
    },
    /// Two-position switch with a bat handle. Its lever follows the parameter's
    /// travel: zero points down, one points up.
    Toggle {
        /// Index of the effect parameter it controls.
        param: usize,
        /// Radius of the circle the switch and its lever stay within.
        radius: f32,
    },
    /// Bypass switch.
    Footswitch {
        /// Radius of the plunger.
        radius: f32,
    },
    /// Switch to tap the tempo with, which looks like the other.
    TapSwitch {
        /// Radius of the plunger.
        radius: f32,
    },
    /// Status light.
    Led {
        /// Radius of the lens.
        radius: f32,
        /// Colour when lit.
        color: Vec3,
    },
    /// Decorative screw.
    Screw {
        /// Radius of the head.
        radius: f32,
        /// Slot angle in radians.
        angle: f32,
    },
    /// Cable socket on the left (input) or right (output) edge.
    Jack {
        /// Whether this is the output.
        output: bool,
    },
    /// Raised or recessed panel.
    Plate {
        /// Width and height.
        size: Vec2,
        /// Corner radius.
        corner: f32,
        /// Height relative to the face; negative is recessed.
        height: f32,
        /// Material.
        finish: Finish,
    },
    /// Line engraved into the face and filled with enamel.
    Trace {
        /// Its course, relative to the part. Bends should be drawn with many
        /// points; the ends are cut off square.
        points: Vec<Vec2>,
        /// Width of the groove.
        width: f32,
        /// Enamel colour.
        color: Vec3,
    },
    /// Printed text, centred on the part.
    Label {
        /// The text.
        text: String,
        /// Height of capital letters.
        cap_height: f32,
        /// Ink colour.
        ink: Vec3,
        /// Typeface.
        font: Font,
        /// What it is printed with.
        print: Print,
    },
}

/// Typefaces for lettering. All but the first two are for names only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "named after the fonts in `assets/fonts`")]
pub enum Font {
    /// Montserrat semibold.
    Plain,
    /// Montserrat extra bold.
    Bold,
    Audiowide,
    Bangers,
    Chango,
    CinzelDecorative,
    Limelight,
    Michroma,
    Monoton,
    Orbitron,
    Pacifico,
    RacingSansOne,
    Shrikhand,
}

/// How lettering is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Print {
    /// Flat ink.
    Ink,
    /// Raised polished metal with a dark edge.
    Foil,
    /// A light behind the enclosure, on while the pedal is.
    Neon,
}

/// Knob designs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KnobStyle {
    /// Fluted black plastic with a white line.
    Fluted,
    /// Smooth bakelite with a skirt.
    Bakelite,
    /// Turned aluminium.
    Metal,
    /// Small cream plastic.
    Cream,
    /// Turned and dyed aluminium.
    Anodized(Vec3),
    /// Black with a cut glass top that is lit while the pedal is on.
    Jewel(Vec3),
    /// Plastic arrow on a round base.
    Pointer(Vec3),
    /// Fluted black plastic with a polished metal cap.
    Capped(Vec3),
}

/// Surface materials.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Finish {
    /// Slightly rough paint.
    PowderCoat(Vec3),
    /// Paint with metallic flakes under a clear coat.
    MetalFlake(Vec3),
    /// Metal brushed along X.
    BrushedMetal(Vec3),
    /// Textured amp covering.
    Tolex(Vec3),
    /// Woven speaker cloth.
    GrilleCloth(Vec3),
}
