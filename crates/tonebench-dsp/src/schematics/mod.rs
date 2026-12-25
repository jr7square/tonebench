//! Well-known pedals, played straight from their schematics by [`crate::live`].
//!
//! Each module lists the parts of one pedal and cites where they come from.
//! Everything that goes for all of them is tested here; a module tests the
//! figures published about its pedal. Names and looks are our own.

use crate::Descriptor;
#[cfg(test)]
use crate::live;
use crate::part::{Node, Part};

macro_rules! pedals {
    ($($id:ident),* $(,)?) => {
        $(mod $id;)*

        pub(crate) static EFFECTS: &[Descriptor] = &[$($id::DESCRIPTOR),*];

        #[cfg(test)]
        static SCHEMATICS: &[(&str, &live::Schematic)] =
            &[$((stringify!($id), &$id::SCHEMATIC)),*];
    };
}

#[cfg(test)]
mod testing;

// One per line and in order, so that additions rarely collide.
pedals!(
    beacon, branchline, breaker, cascade, clerestory, clipper, diapason, escapement, evergreen,
    express, metropolis, narrows, nautilus, sandstone, skylark, tarn, turbine, updraft,
);

/// A diode by its saturation current and ideality factor.
#[derive(Clone, Copy)]
struct Junction(f64, f64);

/// The 1N34A and its like. Data sheets only bound the voltage, and makers differ.
/// This has 0.35 V at 3 mA and an assumed ideality, the same as in Halcyon.
const GERMANIUM: Junction = Junction(90e-9, 1.3);

/// 1N914, 1N4148 and other small silicon diodes, as in `diode.rs`.
const SILICON: Junction = Junction(2.52e-9, 1.752);

impl Junction {
    /// Two equal diodes in series, which behave exactly like one with twice the
    /// voltage.
    const fn twice(self) -> Self {
        Self(self.0, 2.0 * self.1)
    }

    fn part(self, from: Node, to: Node) -> Part {
        Part::Diode {
            from,
            to,
            saturation: self.0,
            ideality: self.1,
        }
    }

    /// Two of them, one in each direction.
    fn pair(self, a: Node, b: Node) -> [Part; 2] {
        [self.part(a, b), self.part(b, a)]
    }
}

/// An op-amp by its bandwidth in hertz, its slew rate in volts per second and how
/// far its output reaches from ground on the pedal's supply.
#[derive(Clone, Copy)]
struct Chip {
    bandwidth: f64,
    slew: f64,
    reach: [f64; 2],
}

/// The 741 on 9 V, after its data sheet.
const UA741: Chip = Chip {
    bandwidth: 1e6,
    slew: 0.5e6,
    reach: [1.5, 8.0],
};

/// The M5218 on 9 V: 7 MHz and 3 V/us (<https://www.datasheetcafe.com/m5218-pdf-11270/>,
/// as quoted in December 2026). Its reach on so low a supply is assumed.
const M5218: Chip = Chip {
    bandwidth: 7e6,
    slew: 3e6,
    reach: [1.0, 8.0],
};

/// Half a 4558 on 9 V. Bandwidth and slew rate are the same as in Emerald; how close
/// it gets to the rails is assumed.
const RC4558: Chip = Chip {
    bandwidth: 3e6,
    slew: 1.7e6,
    reach: [1.5, 7.5],
};

/// Half a TL072 on 9 V, after its data sheet from the years before 2020: outputs
/// end about 1.5 V from the rails. The TL071 and TL082 are the same in this.
const TL072: Chip = Chip {
    bandwidth: 3e6,
    slew: 13e6,
    reach: [1.5, 7.5],
};

/// Half a 4559 on 9 V, after the data sheet of the RC4559.
const JRC4559: Chip = Chip {
    bandwidth: 4e6,
    slew: 2e6,
    reach: [1.2, 7.8],
};

impl Chip {
    fn part(self, plus: Node, minus: Node, out: Node) -> Part {
        Part::OpAmp {
            plus,
            minus,
            out,
            bandwidth: self.bandwidth,
            slew: self.slew,
            low: self.reach[0],
            high: self.reach[1],
        }
    }
}

/// A small transistor of silicon by its current gain. The saturation current is
/// assumed: it gives the usual 0.65 V at 1 mA.
fn transistor([collector, base, emitter]: [Node; 3], gain: f64, pnp: bool) -> Part {
    Part::Transistor {
        collector,
        base,
        emitter,
        saturation: 1.2e-14,
        forward: gain,
        reverse: 4.0,
        pnp,
    }
}

fn npn(nodes: [Node; 3], gain: f64) -> Part {
    transistor(nodes, gain, false)
}

/// A series resonance to ground at `node`, which takes the numbers from `next` on for
/// itself: a capacitor, and an op-amp that turns another one into a coil.
struct Gyrator {
    node: Node,
    next: Node,
    /// Holds the op-amp half way up its supply.
    reference: Node,
    chip: Chip,
}

impl Gyrator {
    fn parts(self, outer: f64, series: f64, inner: f64, shunt: f64) -> [Part; 5] {
        let [a, b, out] = [self.next, self.next + 1, self.next + 2];
        [
            Part::Capacitor(self.node, a, outer),
            Part::Resistor(a, out, series),
            Part::Capacitor(a, b, inner),
            Part::Resistor(b, self.reference, shunt),
            self.chip.part(b, out, out),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::distance_from_simulator;
    use crate::measure::{
        alias_level, chord, db, effect, loudness, roughness_while_moving, run, sine,
    };

    /// Runs a check for every pedal at the same time and reports all that fail.
    fn for_all(check: impl Fn(&str, &'static live::Schematic) -> Result<(), String> + Sync) {
        let check = &check;
        let failures: Vec<String> = std::thread::scope(|scope| {
            let threads: Vec<_> = SCHEMATICS
                .iter()
                .map(|(id, schematic)| scope.spawn(move || check(id, schematic)))
                .collect();
            let results = threads.into_iter().map(|thread| thread.join().unwrap());
            results.filter_map(Result::err).collect()
        });
        assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    }

    fn expect(holds: bool, message: impl FnOnce() -> String) -> Result<(), String> {
        holds.then_some(()).ok_or_else(message)
    }

    #[test]
    fn all_agree_with_the_simulator() {
        for_all(|id, schematic| {
            let params = schematic.params.iter();
            let at = |share: f32| -> Vec<f64> {
                let value = |p: &crate::ParamSpec| p.min + share * (p.max - p.min);
                params.clone().map(|p| f64::from(value(p))).collect()
            };
            for values in [at(0.1), at(0.5), at(1.0)] {
                let error = distance_from_simulator(schematic, &values);
                expect(error < 0.03, || format!("{id} at {values:?}: {error}"))?;
            }
            Ok(())
        });
    }

    #[test]
    fn all_are_as_loud_as_the_input_by_default() {
        let input = chord(0.3, 48_000.0);
        for_all(|id, schematic| {
            let output = run(&mut *effect(id, 48_000.0, &[]), &input);
            let change = loudness(&output, 48_000.0) - loudness(&input, 48_000.0);
            let gain = schematic.gain * 10.0_f64.powf(f64::from(-change) / 20.0);
            expect(change.abs() < 0.5, || {
                format!("{id}: {change} dB, so its gain should be {gain:.3}")
            })
        });
    }

    /// Full-scale input with everything turned up, at the top of the neck.
    #[test]
    fn none_alias() {
        for_all(|id, schematic| {
            let all_up: Vec<_> = schematic.params.iter().map(|p| (p.id, p.max)).collect();
            for (rate, hz) in [(44_100.0, 1318.5), (48_000.0, 659.3)] {
                let input = sine(hz, 1.0, rate, 40_000);
                let output = run(&mut *effect(id, rate, &all_up), &input);
                let level = alias_level(&output, hz, rate);
                expect(level < -60.0, || {
                    format!("{id}: {level} dB, {hz} Hz at {rate}")
                })?;
            }
            Ok(())
        });
    }

    #[test]
    fn all_are_quiet_and_smooth() {
        for_all(|id, _| {
            let silence = run(&mut *effect(id, 48_000.0, &[]), &[0.0; 4800]);
            let peak = silence.iter().fold(0.0_f32, |m, x| m.max(x.abs()));
            expect(db(peak) < -100.0, || format!("{id}: {} dB", db(peak)))?;
            // So quiet that no pedal distorts, whose harmonics would count too.
            let level = roughness_while_moving(id, 1e-5);
            expect(level < -70.0, || format!("{id}: {level} dB"))
        });
    }

    /// Prints the share of one core at 48 kHz, for release builds.
    #[test]
    #[ignore = "a measurement"]
    fn cost() {
        let input = chord(0.3, 48_000.0);
        for (id, _) in SCHEMATICS {
            // The best of a few for every hundredth of a second, because other programs
            // get in the way.
            let mut best = vec![f32::MAX; input.len().div_ceil(480)];
            for _ in 0..12 {
                let mut fx = effect(id, 48_000.0, &[]);
                for (block, best) in input.chunks(480).zip(&mut best) {
                    let start = std::time::Instant::now();
                    run(&mut *fx, block);
                    *best = best.min(start.elapsed().as_secs_f32());
                }
            }
            let share = best.iter().sum::<f32>() * 48_000.0 / input.len() as f32;
            println!("{id}: {:.1} % of a core", share * 100.0);
        }
    }
}
