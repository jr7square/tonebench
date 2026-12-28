//! Preamp after the input stage of the Maestro Echoplex EP-3 of the 1970s.
//!
//! Guitarists left the tape machine on for this alone: one field-effect transistor
//! on 22 V.
//!
//! Source: the factory schematic for serial numbers 12961 to 28591
//! (<https://music-electronics-forum.com/filedata/fetch?id=912886>, read in December
//! 2026). It gives 1.1 V at the source and 14.4 V at the drain, from which the
//! transistor's `beta` follows once its pinch-off voltage is assumed to be -1.7 V.
//! Its gate conducts when driven far enough, like any silicon junction.
//!
//! Behind it, the machine has no volume control, only one that fades between the dry
//! sound and the echo by grounding one end or the other of a mixer. Without a tape that
//! mixer costs 6 dB or more, and its silent half loads the dry one the most just when
//! that is all the way up. So the echo's half is left out, and an ordinary volume pot of
//! the same 500k takes the place of the fader, as in the pedals that are made of this
//! preamp today. Its logarithmic taper is assumed.
//!
//! The transistor amplifies by 13 dB, of which 12 arrive with the volume all the way up.
//! Dunlop gives its own Echoplex Preamp up to 11 dB, and light overdrive near the top
//! (<https://r2.gear4music.com/media/8/88317/download_88317.pdf>, read in December
//! 2026). What the record amplifier takes beyond its level control, a load of 500k, is
//! left out.

use super::Junction;
use crate::drive::knob;
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Part::{self, Capacitor as C, Input, Jfet, Resistor as R, Supply};
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 1] = [knob("volume", "Volume", 8.5)];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "tarn",
    name: "Tarn",
    kind: Kind::Boost,
    about: "The preamp of a tape echo, with the tape left out. Rounds the edges and makes \
            everything a little fuller, with a real boost near the top.",
    inspired_by: Some("Maestro Echoplex EP-3 (1970)"),
    params: &PARAMS,
    create: |rate| live::play(&SCHEMATIC, rate),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[Stage {
        parts: preamp,
        output: 10,
    }],
    gain: 1.0,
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
    parts.push(R(8, 9, 100e3));
    parts.extend(pot(9, 10, 0, 500e3, audio(knobs[0])));
}

#[cfg(test)]
mod tests {
    use super::super::testing::{gain, rest};
    use super::*;
    use crate::measure::boost;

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
        assert!((11.0..13.0).contains(&middle), "{middle}");
        assert!((low - middle).abs() < 0.5, "{low}");
        assert!((high - middle).abs() < 0.5, "{high}");
        assert!(gain(stage, &[0.0], 1000.0) < -60.0);
    }

    /// A boost has to boost, and never gets quieter when it is turned up.
    #[test]
    fn the_volume_rises_all_the_way_to_a_real_boost() {
        let levels: Vec<f32> = (1..=40)
            .map(|step| boost("tarn", &[("volume", step as f32 / 4.0)]))
            .collect();
        for (step, pair) in levels.windows(2).enumerate() {
            let rise = pair[1] - pair[0];
            assert!(rise > 0.5, "{rise} dB after {}", (step + 1) as f32 / 4.0);
        }
        assert!(levels[39] > 9.0, "{} dB at the top", levels[39]);
        assert!(levels[27].abs() < 1.0, "{} dB at 7", levels[27]);
        assert!(levels[33] > 4.0, "{} dB by default", levels[33]);
    }
}
