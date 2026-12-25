//! Graphic equalizer after the Boss GE-7.
//!
//! Six op-amps act as coils and make resonances an octave apart. Each hangs on a pot
//! that puts it into the feedback of one more op-amp, where it raises its band, or
//! against ground in front of it, where it cuts. The treble is lifted at the input and
//! lowered again at the output, which keeps noise down.
//!
//! Source: N. Reilly, "Simulating the Boss GE-7 Graphic Equalizer in LTSpice", and the
//! values in its pictures
//! (<https://cushychicken.github.io/ltspice-boss-ge7-equalizer/>, read in December
//! 2026). The sliders are knobs here and run from -15 to 15 like the original's scale.
//!
//! Left out are the last buffer and the electronic switch, whose gain is one, so that
//! what follows is 1M to ground. Assumed are the chips' bandwidths, those usual for
//! the 4558 and for low-power op-amps like the TL022; the input chip, which is hardly
//! documented, is taken to be like a 4558.

use super::{Chip, Gyrator};
use crate::live::{self, Schematic, Stage, pot};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply};
use crate::{Descriptor, Kind, ParamSpec, Taper};

const fn slider(id: &'static str, name: &'static str) -> ParamSpec {
    ParamSpec {
        id,
        name,
        unit: "",
        min: -15.0,
        max: 15.0,
        default: 0.0,
        taper: Taper::Linear,
    }
}

static PARAMS: [ParamSpec; 8] = [
    slider("hz100", "100"),
    slider("hz200", "200"),
    slider("hz400", "400"),
    slider("hz800", "800"),
    slider("hz1600", "1.6k"),
    slider("hz3200", "3.2k"),
    slider("hz6400", "6.4k"),
    slider("level", "Level"),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "diapason",
    name: "Diapason",
    kind: Kind::Equalizer,
    about: "Seven bands an octave apart and a level control. Scoop, sweeten or fix a tone, or \
            push the mids and the level for solos.",
    inspired_by: Some("Boss GE-7 Equalizer (1981)"),
    params: &PARAMS,
    create: |rate| live::play(&SCHEMATIC, rate),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[
        Stage {
            parts: input,
            output: 5,
        },
        Stage {
            parts: level,
            output: 5,
        },
        Stage {
            parts: bands,
            output: 5,
        },
        Stage {
            parts: output,
            output: 5,
        },
    ],
    gain: 1.0,
};

const RC4558: Chip = Chip {
    bandwidth: 3e6,
    slew: 1.5e6,
    reach: [1.0, 8.0],
};
const TL022: Chip = Chip {
    bandwidth: 0.5e6,
    slew: 0.5e6,
    reach: [1.0, 8.0],
};

/// Travel of a slider on its scale.
fn travel(value: f64) -> f64 {
    (value + 15.0) / 30.0
}

fn input(_: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 4.5), R(1, 3, 10e3), C(3, 4, 47e-9)]);
    parts.extend([R(4, 2, 470e3), RC4558.part(4, 6, 5), R(6, 5, 4.7e3)]);
    parts.extend([R(6, 7, 470.0), C(7, 2, 15e-9)]);
}

fn level(sliders: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), R(1, 3, 10e3), RC4558.part(3, 4, 5), R(4, 5, 10e3)]);
    parts.extend(pot(4, 6, 3, 10e3, travel(sliders[7])));
    parts.extend([R(6, 7, 2.2e3), C(7, 0, 10e-6)]);
}

/// The capacitors and the resistor of each band.
const BANDS: [[f64; 3]; 6] = [
    [1.5e-6, 56e-9, 100e3],
    [0.68e-6, 33e-9, 82e3],
    [0.33e-6, 15e-9, 100e3],
    [0.15e-6, 8.2e-9, 100e3],
    [0.1e-6, 3.9e-9, 82e3],
    [39e-9, 2.2e-9, 82e3],
];

fn bands(sliders: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 4.5), R(1, 3, 3.3e3)]);
    parts.extend([RC4558.part(3, 4, 5), R(4, 5, 3.3e3)]);
    let mut node = 6;
    for ([outer, inner, shunt], slider) in BANDS.into_iter().zip(sliders) {
        parts.extend(pot(4, node, 3, 10e3, travel(*slider)));
        let gyrator = Gyrator {
            node,
            next: node + 1,
            reference: 2,
            chip: TL022,
        };
        parts.extend(gyrator.parts(outer, 330.0, inner, shunt));
        node += 4;
    }
    parts.extend(pot(4, node, 3, 10e3, travel(sliders[6])));
    parts.extend([C(node, node + 1, 47e-9), R(node + 1, 2, 820.0)]);
}

fn output(_: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 4.5), R(1, 3, 4.7e3)]);
    parts.extend([C(3, 4, 15e-9), R(4, 2, 470.0), C(3, 5, 47e-9), R(5, 0, 1e6)]);
}

#[cfg(test)]
mod tests {
    use super::super::testing::{gain, gain_around};
    use super::*;

    /// About 15 dB either way where the scale says so.
    #[test]
    fn every_band_moves_its_own_frequency() {
        let hz = [100.0, 200.0, 400.0, 800.0, 1600.0, 3200.0];
        std::thread::scope(|scope| {
            for (band, hz) in hz.into_iter().enumerate() {
                scope.spawn(move || {
                    let end = if band % 2 == 0 { 15.0 } else { -15.0 };
                    let mut sliders = [0.0; 8];
                    sliders[band] = end;
                    let level = gain_around(&SCHEMATIC.stages[2], &sliders, 4.5, hz);
                    assert!((level - end as f32).abs() < 1.6, "{hz} Hz: {level} dB");
                });
            }
        });
    }

    #[test]
    fn it_is_flat_in_the_middle() {
        let [input, output] = [&SCHEMATIC.stages[0], &SCHEMATIC.stages[3]];
        for hz in [80.0, 1000.0, 8000.0] {
            // The treble that the input adds goes away again.
            let both = gain(input, &[0.0; 8], hz) + gain_around(output, &[0.0; 8], 4.5, hz);
            assert!(both.abs() < 0.5, "{hz} Hz: {both} dB");
        }
        let level = |end: f64| gain_around(&SCHEMATIC.stages[1], &[end; 8], 4.5, 1000.0);
        assert!((level(15.0) - 15.0).abs() < 0.3 && (level(-15.0) + 15.0).abs() < 0.3);
    }
}
