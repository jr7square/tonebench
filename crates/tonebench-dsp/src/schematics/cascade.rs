//! Overdrive after the Crowther Hot Cake as it was made in 2003.
//!
//! A single op-amp is driven into its rails. It gets its feedback behind a filter, so
//! that it plays clean notes straight but bends when it runs out of volts, and the
//! presence control mixes that signal with a brighter one from the op-amp itself.
//!
//! Source: the schematic of the 2003 pedal by Gottfried Divos
//! (<https://effectslayouts.blogspot.com/2017/02/crowther-audio-03-hot-cake.html>,
//! read in December 2026). The supply is the 8.2 V of its Zener diode, and the bias a
//! fixed voltage. Left out are 470 pF at the output of the op-amp and 10 kilohms at
//! its input, which change nothing for one without output resistance or input current.

use super::{Chip, TL072};
use crate::drive::knob;
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply};
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 3] = [
    knob("drive", "Drive", 6.0),
    knob("presence", "Presence", 5.0),
    knob("level", "Level", 5.5),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "cascade",
    name: "Cascade",
    kind: Kind::Overdrive,
    about: "Full-range drive without clipping diodes: clean when played softly, \
            grainy and loud when dug into. Loves an amp on the edge.",
    inspired_by: Some("Crowther Hot Cake (2003)"),
    params: &PARAMS,
    create: |rate| live::play_finely(&SCHEMATIC, rate, &[0]),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[Stage {
        parts: circuit,
        output: 11,
    }],
    gain: 1.207,
};

/// 8.2 V divided by 82 and 100 kilohms.
const BIAS: f64 = 4.505;

/// The TL071 on 8.2 V.
const TL071: Chip = Chip {
    reach: [1.5, 6.7],
    ..TL072
};

fn circuit(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, BIAS), C(1, 3, 10e-9), R(3, 2, 1e6)]);
    parts.extend([TL071.part(3, 4, 5), R(4, 6, 100e3), R(5, 6, 10e3)]);
    let drive = 50e3 * audio(10.0 - knobs[0]);
    parts.extend([C(4, 7, 10e-6), R(7, 0, 220.0 + drive)]);
    parts.extend([C(6, 8, 82e-9), R(8, 0, 1e3)]);
    parts.extend([R(5, 9, 10e3), C(9, 0, 22e-9)]);
    parts.extend(pot(9, 10, 6, 22e3, knobs[1] / 10.0));
    parts.push(C(10, 12, 56e-9));
    parts.extend(pot(12, 11, 0, 50e3, audio(knobs[2])));
}

#[cfg(test)]
mod tests {
    use super::super::testing::{gain_within, worst_alias};
    use super::*;

    /// 1 + 100 k / (220 + 50 k) to 1 + 100 k / 220, measured where the op-amp has gain to
    /// spare and the coupling capacitor takes little.
    #[test]
    fn drive_covers_the_range_of_the_schematic() {
        let least = gain_within(&SCHEMATIC, 0, &[0.0, 0.0, 10.0], 200.0);
        let most = gain_within(&SCHEMATIC, 0, &[10.0, 0.0, 10.0], 200.0);
        assert!((least - 9.5).abs() < 0.5, "{least}");
        assert!((most - 52.0).abs() < 3.0, "{most}");
    }

    #[test]
    fn presence_lifts_the_upper_middle() {
        let lift = |hz| gain_within(&SCHEMATIC, 0, &[5.0, 10.0, 5.0], hz) - gain_within(&SCHEMATIC, 0, &[5.0, 0.0, 5.0], hz);
        assert!(lift(2000.0) > 4.0 && lift(80.0) < 1.0);
    }

    #[test]
    fn high_notes_do_not_alias() {
        let level = worst_alias("cascade", &[("drive", 10.0), ("presence", 0.0)]);
        assert!(level < -60.0, "{level} dB");
    }
}
