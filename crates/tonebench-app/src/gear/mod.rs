//! What each effect looks like.
//!
//! Pedals share one length, jack height and set of proportions, so any chain
//! lines up on the board. What sets them apart is colour, material, knobs,
//! lettering and an inlaid [`glyph`] that pictures what the effect does to a
//! note.

mod builder;
mod design;
mod eq;
mod glyph;
mod large;
mod pedal;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

use tonebench_dsp::Descriptor;

use crate::scene::Face;

/// Returns the design for an effect. The same effect always gives the same
/// reference.
#[must_use]
pub fn face(effect: &'static Descriptor) -> &'static Face {
    static FACES: LazyLock<Mutex<HashMap<&'static str, &'static Face>>> =
        LazyLock::new(Mutex::default);
    FACES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(effect.id)
        .or_insert_with(|| Box::leak(Box::new(build(effect))))
}

fn build(effect: &Descriptor) -> Face {
    match effect.id {
        "eq" => eq::face(effect).unwrap_or_else(|| pedal::face(effect)),
        "nam" => large::amp(effect),
        "cab" => large::cabinet(effect),
        _ => pedal::face(effect),
    }
}
