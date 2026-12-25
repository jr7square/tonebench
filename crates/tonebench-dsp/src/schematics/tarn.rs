//! Preamp after the input stage of the Maestro Echoplex EP-3 of the 1970s.
//!
//! Guitarists left the tape machine on for this alone: one field-effect transistor
//! on 22 V, and a control behind it that fades between the dry sound and the echo.
//!
//! Source: the factory schematic for serial numbers 12961 to 28591
//! (<https://music-electronics-forum.com/filedata/fetch?id=912886>, read in December
//! 2026). It gives 1.1 V at the source and 14.4 V at the drain, from which the
//! transistor's `beta` follows once its pinch-off voltage is assumed to be -1.7 V.
//! Its gate conducts when driven far enough, like any silicon junction.
//!
//! The tape is silent here, so the original's echo volume, whose other end it is on,
//! becomes the volume of the dry sound. What the record amplifier takes beyond its
//! level control, a load of 500k, is left out. The taper is assumed to be linear.

use super::Junction;
use crate::drive::knob;
use crate::live::{self, Schematic, Stage};
use crate::part::Part::{self, Capacitor as C, Input, Jfet, Resistor as R, Supply};
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 1] = [knob("volume", "Volume", 7.0)];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "tarn",
    name: "Tarn",
    kind: Kind::Boost,
    about: "The preamp of a tape echo, with the tape left out. A gentle lift that rounds the \
            edges and makes everything sound a little fuller.",
    inspired_by: Some("Maestro Echoplex EP-3 (1970)"),
    params: &PARAMS,
    create: |rate| live::play(&SCHEMATIC, rate),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[Stage {
        parts: preamp,
        output: 11,
    }],
    gain: 0.677,
};

/// The junction of the gate. Assumed, as for any small one of silicon.
const GATE: Junction = Junction(1e-14, 1.0);

fn preamp(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(6, 22.0), R(6, 7, 1e3), C(7, 0, 35e-6)]);
    parts.extend([
        C(1, 2, 47e-9),
        R(2, 3, 100e3),
        C(3, 0, 100e-12),
        R(3, 0, 1e6),
    ]);
    parts.push(Jfet {
        drain: 5,
        gate: 3,
        source: 4,
        beta: 0.93e-3,
        pinch: -1.7,
        lambda: 0.0,
    });
    parts.extend([GATE.part(3, 4), GATE.part(3, 5)]);
    parts.extend([
        R(7, 5, 22e3),
        R(4, 0, 3.3e3),
        C(5, 8, 100e-9),
        R(8, 0, 500e3),
    ]);
    // The control grounds the dry sound at one end and the echo at the other.
    let [dry, echo] = [knobs[0], 10.0 - knobs[0]].map(|share| (50e3 * share).max(1.0));
    parts.extend([R(8, 9, 100e3), R(9, 0, dry), R(10, 0, echo)]);
    parts.extend([R(9, 11, 100e3), R(10, 11, 100e3)]);
    // The echo's side, with the amplifier for the tape at rest.
    parts.extend([R(10, 0, 100e3), C(10, 0, 470e-12), R(10, 12, 220e3)]);
    parts.extend([
        R(12, 0, 500e3),
        R(12, 0, 220e3),
        C(12, 13, 20e-9),
        R(13, 0, 10e3),
    ]);
}

#[cfg(test)]
mod tests {
    use super::super::testing::{gain, rest};
    use super::*;

    /// The drawing allows 20 %.
    #[test]
    fn it_rests_at_the_voltages_on_the_schematic() {
        let [source, drain] = [4, 5].map(|node| rest(&SCHEMATIC.stages[0], &[5.0], node));
        assert!((source - 1.1).abs() < 0.05, "{source}");
        assert!((drain - 14.4).abs() < 0.5, "{drain}");
    }

    #[test]
    fn it_is_flat_and_the_volume_fades_it_out() {
        let stage = &SCHEMATIC.stages[0];
        let [low, middle, high] = [100.0, 1000.0, 5000.0].map(|hz| gain(stage, &[10.0], hz));
        assert!((1.0..3.0).contains(&middle), "{middle}");
        assert!((low - middle).abs() < 0.5, "{low}");
        assert!((high - middle).abs() < 0.5, "{high}");
        assert!(gain(stage, &[0.0], 1000.0) < -60.0);
    }
}
