//! The pedals with a design of their own.
//!
//! Each has a module that places its controls by hand and a shader next to it
//! that paints its art. The two are drawn for each other: the art leaves quiet
//! places under the lettering and is built around the knobs.
//!
//! An effect whose parameters are not the ones a design was made for gets the
//! plain layout of [`super::pedal`] instead.

use glam::Vec3;
use tonebench_dsp::Descriptor;

use super::builder::{Builder, Name};
use crate::scene::{Face, KnobStyle};

/// Identifier, printed name, centre measured from the top centre of the face,
/// and radius of a knob.
type Place<'a> = (&'a str, &'a str, f32, f32, f32);

macro_rules! designs {
    ($($id:ident),* $(,)?) => {
        $(mod $id;)*

        /// The hand-made design for an effect, if there is one.
        pub fn face(effect: &Descriptor) -> Option<Face> {
            match effect.id {
                $(stringify!($id) => $id::face(effect),)*
                _ => None,
            }
        }
    };
}

designs!(
    beacon, branchline, breaker, candela, capstan, cascade, cassette, chorus, cicada, clerestory,
    clipper, cloud, comet, compressor, cremona, delay, diapason, digital, distortion, dual_delay,
    emerald, ensemble, eq, escapement, evergreen, express, firefly, flanger, fuzz, gain, galilean,
    gate, glasshouse, governor, grotto, halcyon, hall, honeycomb, humpback, keystone, luna,
    mammoth, meridian, metropolis, monolith, moonrise, narrows, nautilus, odeon, orrery, overdrive,
    parabola, phaser, ping_pong, plate, polder, reef, regatta, reverb, reverse, ridgeline, room,
    rotary, rotunda, sandstone, shimmer, skylark, stillwater, summit, tarn, toucan, tremolo,
    turbine, updraft, vibrato, wah, waterlily,
);

/// Puts a knob at every place. Returns nothing unless the effect has exactly
/// these parameters.
fn knobs(
    builder: &mut Builder,
    effect: &Descriptor,
    places: &[Place],
    style: impl Fn(&str) -> KnobStyle,
    ink: Vec3,
) -> Option<()> {
    if effect.params.len() != places.len() {
        return None;
    }
    for (id, text, x, y, radius) in places {
        let param = effect.params.iter().position(|p| p.id == *id)?;
        builder.bare_knob((*x, *y), *radius, style(id), Name { param, text }, ink);
    }
    Some(())
}
