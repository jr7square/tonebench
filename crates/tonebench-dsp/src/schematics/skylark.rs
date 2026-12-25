//! Clean boost after the Electro-Harmonix LPB-1 of 1969.
//!
//! One transistor and four resistors. It has gain to spare and clips softly at the
//! bottom of its range and hard at the top.
//!
//! Sources, which agree: the circuit guide by Coda Effects
//! (<https://www.coda-effects.com/p/lpb1-circuit-analysis.html>) and the schematic
//! by General Guitar Gadgets
//! (<https://generalguitargadgets.com/effects-projects/boosters/lpb2/>), both read
//! in December 2026. The current gain of the 2N5088 is assumed to be 400; the
//! resistor at the emitter makes it matter little.

use super::npn;
use crate::drive::knob;
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply};
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 1] = [knob("boost", "Boost", 5.0)];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "skylark",
    name: "Skylark",
    kind: Kind::Boost,
    about: "A bright, simple one-transistor boost. Clean at first, then it pushes the amp \
            into singing breakup and adds a little grit of its own.",
    inspired_by: Some("Electro-Harmonix LPB-1 (1969)"),
    params: &PARAMS,
    create: |rate| live::play(&SCHEMATIC, rate),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[Stage {
        parts: booster,
        output: 7,
    }],
    gain: 1.0,
};

fn booster(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 9.0)]);
    parts.extend([C(1, 3, 100e-9), R(2, 3, 430e3), R(3, 0, 43e3)]);
    parts.extend([npn([4, 3, 5], 400.0), R(2, 4, 10e3), R(5, 0, 390.0)]);
    parts.push(C(4, 6, 100e-9));
    parts.extend(pot(6, 7, 0, 100e3, audio(knobs[0])));
}

#[cfg(test)]
mod tests {
    use super::super::testing::{gain, rest};
    use super::*;

    /// 10k and the pot side by side over 390 ohms and what the transistor adds
    /// to them, from the current that flows at rest.
    #[test]
    fn its_gain_follows_from_the_resistors() {
        let stage = &SCHEMATIC.stages[0];
        let current = (9.0 - rest(stage, &[10.0], 4)) / 10e3;
        assert!((0.3e-3..0.7e-3).contains(&current), "{current}");
        let load = 1.0 / (1.0 / 10e3 + 1.0 / 100e3);
        let expected = 20.0 * (load / (390.0 + crate::part::VT / current)).log10();
        let gain = f64::from(gain(stage, &[10.0], 1000.0));
        assert!((gain - expected).abs() < 0.3, "{gain}, not {expected}");
    }
}
