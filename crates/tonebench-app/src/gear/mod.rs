//! What each effect looks like.
//!
//! Pedals share one length, jack height and set of proportions, so any chain
//! lines up on the board. What sets them apart is colour, material, knobs,
//! lettering and an inlaid [`glyph`] that pictures what the effect does to a
//! note.

mod amps;
mod builder;
pub mod console;
mod design;
mod ends;
mod glyph;
mod large;
mod pedal;
mod pedals;
mod split;
#[cfg(test)]
mod tests;
pub mod tuner;

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

use glam::Vec3;
use tonebench_dsp::{Descriptor, ParamSpec};
use tonebench_engine::Side;

pub use amps::{Amp, Cab, Look, Paint, Stomp, guess, is_telling, recognise};

use crate::scene::Face;

/// Returns the design for an effect. The same effect always gives the same
/// reference.
#[must_use]
pub fn face(effect: &'static Descriptor) -> &'static Face {
    kept(effect.id, || build(effect))
}

/// Like [`face`], for an effect that plays a capture of gear that looks like this.
#[must_use]
pub fn captured_face(effect: &'static Descriptor, look: Look) -> &'static Face {
    kept(look.id(), || amps::face(effect, look))
}

fn kept(id: &'static str, build: impl FnOnce() -> Face) -> &'static Face {
    static FACES: LazyLock<Mutex<HashMap<&'static str, &'static Face>>> =
        LazyLock::new(Mutex::default);
    FACES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(id)
        .or_insert_with(|| Box::leak(Box::new(build())))
}

fn build(effect: &Descriptor) -> Face {
    if let Some(face) = pedals::face(effect) {
        return face;
    }
    match effect.id {
        "nam" => large::amp(effect),
        "cab" => large::cabinet(effect),
        "split" => split::splitter(),
        _ => pedal::face(effect),
    }
}

/// The box that joins the lanes of a split. [`face`] of
/// [`tonebench_engine::SPLIT`] is the one where they begin. Where a box has two
/// jacks on one side, the upper one is lane A.
#[must_use]
pub fn merge_face() -> &'static Face {
    static FACE: LazyLock<Face> = LazyLock::new(|| split::merger(&tonebench_engine::SPLIT));
    &FACE
}

/// The boxes where the chain starts and ends.
#[must_use]
pub fn end_faces() -> [&'static Face; 2] {
    static FACES: LazyLock<[Face; 2]> = LazyLock::new(|| [ends::input(), ends::output()]);
    FACES.each_ref()
}

/// Colour that stands for a lane of a split.
#[must_use]
pub fn lane_color(side: Side) -> Vec3 {
    design::rgb(match side {
        Side::A => 0x00A8_3C0A,
        Side::B => 0x001B_5FA6,
    })
}

/// Whether a parameter only knows off and on, which a range cannot tell.
#[must_use]
pub fn is_switch(spec: &ParamSpec) -> bool {
    matches!(
        spec.id,
        "color_switch"
            | "drive_down"
            | "fast"
            | "filter_matrix"
            | "high_peak"
            | "invert_b"
            | "normalize"
            | "range_high"
            | "vibrato"
    )
}
