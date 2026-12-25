//! Octave fuzz after the Tycobrahe Octavia of the mid-1970s, itself after the
//! pedal that Roger Mayer built for Jimi Hendrix in 1967.
//!
//! Three transistors drive a small transformer backwards. Its tapped winding and
//! two germanium diodes fold the lower half of the wave up, which doubles the note.
//!
//! Sources, read in December 2026: the schematic, parts list and layout at Fuzz
//! Central (<https://fuzzcentral.ssguitar.com/octavia.php>), and the data sheet of
//! the Xicon 42TM022 transformer it names
//! (<https://static.chipdip.ru/lib/561/DOC012561984.pdf>), for its turns and
//! resistances.
//!
//! The transformer's inductance is not published. Its data sheet promises 300 Hz at
//! -3 dB between matched loads, for which 0.4 H would do; 2 H are assumed, or the
//! low strings would vanish. Its stray inductance and capacitance are left out. The
//! gains of the transistors are assumed: typical ones for these types. The circuit
//! is played with its positive ground.

use super::{Bipolar, GERMANIUM};
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Part::{
    self, Capacitor as C, Inductor, Input, Resistor as R, Supply, Transformer,
};
use crate::drive::knob;
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 2] = [
    knob("volume", "Volume", 5.25),
    knob("boost", "Boost", 4.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "comet",
    name: "Comet",
    kind: Kind::Fuzz,
    about: "Screaming fuzz with a note an octave higher soaring on top. \
            Play single notes high up the neck, with the neck pickup.",
    inspired_by: Some("Tycobrahe Octavia (1975)"),
    params: &PARAMS,
    create: |rate| live::play_fuzz(&SCHEMATIC, rate),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[
        Stage {
            parts: circuit,
            output: 19,
        },
    ],
    gain: 1.069,
};

/// The MPSA18, a transistor of very high gain.
const FIRST: Bipolar = Bipolar {
    saturation: 1e-14,
    forward: 800.0,
    reverse: 4.0,
    pnp: false,
};
/// The 2N6519.
const OTHERS: Bipolar = Bipolar {
    saturation: 1e-14,
    forward: 120.0,
    reverse: 4.0,
    pnp: true,
};
/// From the whole tapped winding, which is meant as the primary, to the other.
const TURNS: f64 = 1.725;
const PRIMARY_INDUCTANCE: f64 = 2.0;

fn circuit(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, -9.0)]);
    parts.extend([C(1, 3, 100e-9), C(3, 0, 150e-12), R(3, 0, 680e3)]);
    parts.extend([R(3, 4, 820e3), R(4, 2, 180e3), C(4, 0, 33e-6)]);
    parts.extend([FIRST.part(5, 3, 6), R(6, 7, 1e3), R(7, 8, 47e3)]);
    parts.extend([C(7, 9, 100e-6), R(9, 0, 100.0 * (10.0 - knobs[1]) + 1.0)]);
    parts.extend([R(5, 0, 220e3), R(5, 10, 220.0), C(10, 0, 1e-9)]);
    parts.extend([OTHERS.part(2, 5, 11), R(11, 0, 22e3)]);
    parts.extend([OTHERS.part(8, 11, 12), R(8, 2, 1.2e3)]);
    parts.extend([R(12, 0, 470.0), C(12, 0, 220e-6)]);
    parts.extend([C(8, 13, 33e-6), R(13, 14, 45.0)]);
    parts.push(Inductor(14, 0, PRIMARY_INDUCTANCE / (TURNS * TURNS)));
    for (far, end) in [([15, 0], 17), ([0, 16], 18)] {
        parts.push(Transformer {
            near: [14, 0],
            far,
            ratio: TURNS / 2.0,
        });
        let winding = far[0].max(far[1]);
        parts.extend([R(winding, end, 32.5), GERMANIUM.part(end, 20)]);
    }
    parts.extend(pot(20, 19, 0, 500e3, audio(knobs[0])));
}

#[cfg(test)]
mod tests {
    use crate::measure::{db, effect, run, sine, tone_level};

    /// A clean note is all but gone, and comes back as the pedal clips.
    #[test]
    fn a_soft_note_comes_out_an_octave_higher() {
        let levels = |peak| {
            let input = sine(440.0, peak, 48_000.0, 48_000);
            let output = run(&mut *effect("comet", 48_000.0, &[]), &input);
            [440.0, 880.0].map(|hz| db(tone_level(&output, hz, 48_000.0)))
        };
        let [note, octave] = levels(0.005);
        assert!(octave > note + 30.0, "{note} and {octave} dB");
        let [note, octave] = levels(0.3);
        assert!(note > octave, "{note} and {octave} dB");
    }
}
