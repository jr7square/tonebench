//! Models of well-known pedal circuits, with the controls of the originals.
//!
//! Each follows a published analysis of the schematic, cited in its module, and
//! is measured in its tests against a simulation of the whole circuit (see
//! `circuit.rs`). Names and looks are our own; descriptions say which pedal each
//! was inspired by.

mod analog;
mod bucket;
mod candela;
mod capstan;
#[cfg(test)]
mod checks;
mod compander;
mod cremona;
mod emerald;
mod firefly;
mod galilean;
mod glasshouse;
mod governor;
mod grotto;
mod halcyon;
mod honeycomb;
mod keystone;
mod mammoth;
mod medium;
mod monolith;
mod moonrise;
mod odeon;
mod orrery;
mod parabola;
mod parts;
#[cfg(test)]
mod reference;
mod regatta;
mod ridgeline;
#[cfg(test)]
mod schematic;
mod springs;
mod stages;
mod stillwater;
mod summit;
#[cfg(test)]
mod testing;
mod toucan;
mod waterlily;

use crate::{Descriptor, ParamSpec, Taper};

pub(crate) static EFFECTS: &[Descriptor] = &[
    keystone::DESCRIPTOR,
    emerald::DESCRIPTOR,
    halcyon::DESCRIPTOR,
    monolith::DESCRIPTOR,
    summit::DESCRIPTOR,
    toucan::DESCRIPTOR,
    mammoth::DESCRIPTOR,
    honeycomb::DESCRIPTOR,
    orrery::DESCRIPTOR,
    moonrise::DESCRIPTOR,
    glasshouse::DESCRIPTOR,
    waterlily::DESCRIPTOR,
    regatta::DESCRIPTOR,
    firefly::DESCRIPTOR,
    galilean::DESCRIPTOR,
    cremona::DESCRIPTOR,
    capstan::DESCRIPTOR,
    parabola::DESCRIPTOR,
    ridgeline::DESCRIPTOR,
    candela::DESCRIPTOR,
    governor::DESCRIPTOR,
    odeon::DESCRIPTOR,
    grotto::DESCRIPTOR,
    stillwater::DESCRIPTOR,
];

/// The time between repeats: smallest, default and largest, in milliseconds. By its
/// identifier the app knows that it can follow the tempo.
const fn time(name: &'static str, [min, default, max]: [f32; 3]) -> ParamSpec {
    ParamSpec {
        id: "time",
        name,
        unit: "ms",
        min,
        max,
        default,
        taper: Taper::Log,
    }
}

/// Share of an audio-taper pot at a 0 to 10 knob: a tenth of it half way up.
fn audio_taper(knob: f32) -> f32 {
    (81.0_f32.powf(knob / 10.0) - 1.0) / 80.0
}

#[cfg(test)]
mod tests {
    use crate::measure::{
        alias_level, chord, db, effect, loudness, roughness_while_moving, run, sine,
    };

    const RATE: f32 = 48_000.0;

    /// Full-scale input with everything turned up, at the top of the neck.
    #[test]
    fn overdrives_do_not_alias() {
        for (id, settings) in [
            ("emerald", [("drive", 10.0), ("tone", 10.0)]),
            ("halcyon", [("gain", 10.0), ("treble", 10.0)]),
        ] {
            for (rate, hz) in [(44_100.0, 1318.5), (48_000.0, 659.3)] {
                let input = sine(hz, 1.0, rate, 40_000);
                let output = run(&mut *effect(id, rate, &settings), &input);
                let level = alias_level(&output, hz, rate);
                assert!(level < -60.0, "{id}: {level} dB, {hz} Hz at {rate}");
            }
        }
    }

    #[test]
    fn overdrives_are_as_loud_as_the_input_by_default() {
        let input = chord(0.3, RATE);
        for id in ["emerald", "halcyon"] {
            let output = run(&mut *effect(id, RATE, &[]), &input);
            let change = loudness(&output, RATE) - loudness(&input, RATE);
            assert!(change.abs() < 0.5, "{id}: {change} dB");
        }
    }

    #[test]
    fn overdrives_are_quiet_and_smooth() {
        for id in ["emerald", "halcyon"] {
            let silence = run(&mut *effect(id, RATE, &[]), &[0.0; 4800]);
            let peak = silence.iter().fold(0.0_f32, |m, x| m.max(x.abs()));
            assert!(db(peak) < -120.0, "{id}: {peak}");
            // The treble shelf adds 18 dB to what little there is.
            let level = roughness_while_moving(id, 3e-4);
            assert!(level < -75.0, "{id}: {level} dB");
        }
    }
}
