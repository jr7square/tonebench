//! The "transparent" overdrive of 1994: one half of its double gain pot turns
//! the clean signal down while the other turns the clipped one up.
//!
//! Follows the schematic of the Klon Centaur as published by ElectroSmash,
//! "Klon Centaur Analysis", part by part; the values agree with the netlist of
//! J. Chowdhury, "A Comparison of Virtual Analog Modelling Techniques for
//! Desktop and Embedded Implementations", 2020. The equations are our own and
//! keep the paths between the stages that that paper leaves out: the diodes
//! also feed the summing amplifier through the clean network, and a little of
//! the clean signal leaks into the output.
//!
//! The capacitors, the diodes and the first amplifiers' range are not the printed
//! ones, which the comments give. They were found by comparing the model with
//! recordings of a real Klon KTR, the maker's own reissue with small parts (pOD-set,
//! <https://zenodo.org/records/15389653>). The error on guitar playing that was not
//! used for it went from 6.6 to 0.3 %. They stand for the tolerances of the parts and
//! for what the schematic leaves out, so a single one of them need not be what that
//! pedal has inside. The turn of the gain pot is also that of the recordings; the
//! schematic only says "dual 100 k". The other pots are linear.
//!
//! The model's op-amps are infinitely fast. Real ones of 3 MHz take 0.6 dB off
//! the top octaves at full gain.

use std::array::from_fn;

use super::parts::{Capacitor, Coupling, Pair, Rails};
use crate::control::Controls;
use crate::diode::Omega;
use crate::drive::{VOLTS, knob};
use crate::oversample::Oversampler;
use crate::{Descriptor, Effect, Kind, ParamSpec};

static PARAMS: [ParamSpec; 3] = [
    knob("gain", "Gain", 5.0),
    knob("treble", "Treble", 4.0),
    knob("output", "Output", 5.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "halcyon",
    name: "Halcyon",
    kind: Kind::Overdrive,
    about: "The \"transparent\" overdrive: as the gain goes up, clean signal stays underneath the clipped one. A favourite as an always-on boost.",
    inspired_by: Some("Klon Centaur (1994)"),
    params: &PARAMS,
    create: |rate| Box::new(Halcyon::new(rate)),
};

const R1: f64 = 10e3;
const R2: f64 = 1e6;
const R4: f64 = 560.0;
const R5: f64 = 5.1e3;
const R6: f64 = 10e3;
const R7: f64 = 1.5e3;
const R8: f64 = 1.5e3;
const R9: f64 = 1e3;
const R10: f64 = 2e3;
const R11: f64 = 15e3;
const R12: f64 = 422e3;
const R13: f64 = 1e3;
const R15: f64 = 22e3;
const R16: f64 = 47e3;
const R17: f64 = 27e3;
const R18: f64 = 12e3;
const R19: f64 = 15e3;
const R20: f64 = 392e3;
const R21: f64 = 1.8e3;
const R22: f64 = 100e3;
const R23: f64 = 4.7e3;
const R24: f64 = 100e3;
const R25: f64 = 560.0;
const R28: f64 = 100e3;
const R243: f64 = 68e3;
/// Each half of the gain pot.
const GAIN: f64 = 100e3;
const TREBLE: f64 = 10e3;
const OUTPUT: f64 = 10e3;
const C1: f64 = 100e-9;
/// Printed: 100 nF.
const C3: f64 = 123e-9;
/// Printed: 68 nF.
const C4: f64 = 55.4e-9;
/// Printed: 68 nF.
const C5: f64 = 51.3e-9;
/// Printed: 390 nF.
const C6: f64 = 735e-9;
/// Printed: 82 nF.
const C7: f64 = 150e-9;
/// Printed: 390 pF.
const C8: f64 = 366e-12;
const C9: f64 = 1e-6;
const C10: f64 = 1e-6;
/// Printed: 2.2 nF.
const C11: f64 = 2.28e-9;
/// Printed: 27 nF.
const C12: f64 = 39.1e-9;
/// Printed: 820 pF.
const C13: f64 = 696e-12;
const C14: f64 = 3.9e-9;
/// Printed: 4.7 uF.
const C15: f64 = 0.473e-6;
/// Printed: 1 uF.
const C16: f64 = 0.801e-6;

/// The germanium diodes: 0.25 V at 1 mA.
const SATURATION: f64 = 1.46e-6;
const IDEALITY: f64 = 1.5;
const THERMAL: f64 = IDEALITY * 0.02585;

/// Lowest and highest op-amp outputs, from the bias of 4.5 V. The first two
/// amplifiers run on 9 V.
const LOW_SUPPLY: Rails = Rails(-2.8, 3.0);
/// The last two run on the charge pump's -8.6 and 16.2 V.
const PUMPED_SUPPLY: Rails = Rails(-11.6, 10.2);

/// Makes a strummed chord as loud as the bypassed signal with the default
/// settings.
const OUTPUT_GAIN: f64 = 0.362;

/// What depends on the knobs, mostly weights with which known voltages add up
/// to an unknown one. The voltage behind a capacitor is called by its name.
#[derive(Clone, Copy, Debug)]
struct Settings {
    knobs: [f32; 3],
    /// The node behind C3: clean signal less C3, C16, C5.
    split: [f64; 3],
    /// Share of the voltage past C5 that the gain pot passes on.
    driven: f64,
    /// Gain leg with C7: its conductance, the same times the impedance of C8 with
    /// R12, and the conductance of all three.
    leg: f64,
    gain: f64,
    whole: f64,
    /// Wiper of the second half of the gain pot: clean signal less C4, C6, C11,
    /// C10, C12, the diodes.
    wiper: [f64; 6],
    /// The node behind C10: the same.
    mixed: [f64; 6],
    /// Around C4, C6 and the pot: clean signal less C4, C6, the wiper.
    clean: [f64; 3],
    /// The diodes with everything around them, as in `DiodePair`, and scaled
    /// conductances from C9 and C10.
    diode_offset: f64,
    diode_leak: f64,
    diode_feed: [f64; 2],
    /// Output of the last op-amp: C14, input.
    treble: [f64; 2],
    /// The treble pot's wiper: input, output, C14.
    treble_wiper: [f64; 3],
    /// Output: voltage past C15, clean signal.
    output: [f64; 2],
    output_top: f64,
}

struct Halcyon {
    controls: Controls<3, 3>,
    oversampler: Oversampler,
    circuit: Circuit,
}

impl Halcyon {
    fn new(rate: f32) -> Self {
        let oversampler = Oversampler::new(rate);
        let controls = Controls::new(&PARAMS, rate, |p| p);
        Self {
            circuit: Circuit::new(*controls.current(), rate * oversampler.factor()),
            controls,
            oversampler,
        }
    }
}

/// The diode pair to ground, fed through a resistance.
///
/// The voltage is solved as in `diode.rs`, then averaged over the step from the
/// last feed to this one against aliasing (see `shaper.rs`). With the feed j and
/// the voltage u scaled by the thermal voltage, the curve is
/// j = u + leak (e^u - 1), so u has the integral
/// j u - u²/2 + leak u - leak e^u over j.
#[derive(Clone, Copy, Debug)]
struct Diodes {
    /// The last feed, voltage and integral.
    j: [f64; 2],
    u: [f64; 2],
    integral: [f64; 2],
}

impl Diodes {
    /// At rest.
    fn new(s: &Settings) -> Self {
        Self {
            j: [0.0; 2],
            u: [0.0; 2],
            integral: [-s.diode_leak; 2],
        }
    }

    /// Takes the scaled current that feeds everything around the diodes.
    #[inline(always)]
    fn tick(&mut self, omega: &Omega, s: &Settings, Pair(j): Pair) -> Pair {
        let p = j.map(|j| j.abs() + s.diode_leak);
        let w = omega.get(p.map(|p| s.diode_offset + p));
        let u: [f64; 2] = from_fn(|n| p[n] - w[n]);
        let next = Self {
            j,
            u: from_fn(|n| u[n].copysign(j[n])),
            integral: from_fn(|n| (p[n] - 0.5 * u[n]) * u[n] - w[n]),
        };
        let last = std::mem::replace(self, next);
        Pair(from_fn(|n| {
            let step = next.j[n] - last.j[n];
            let mean = (next.integral[n] - last.integral[n]) / step;
            // Dividing by a small step would magnify the errors of the table.
            let near = 0.5 * (next.u[n] + last.u[n]);
            THERMAL * if step.abs() > 0.25 { mean } else { near }
        }))
    }
}

struct Circuit {
    settings: Settings,
    fixed: Fixed,
    omega: Omega,
    diodes: Diodes,
    /// Inputs of the three limiters at the last step.
    limits: [Pair; 3],
    /// On their way to the next stage: clean signal and bass with the first
    /// op-amp's input, the same with its output, and clean signal and mix.
    first: [Pair; 3],
    second: [Pair; 3],
    third: [Pair; 2],
    caps: Caps,
}

/// Capacitors with the resistors that are across or in series with them.
#[derive(Clone, Copy, Debug)]
struct Caps {
    c3: Capacitor,
    c4: Capacitor,
    c5: Capacitor,
    c7: Capacitor,
    c8: Capacitor,
    c10: Capacitor,
    c13: Capacitor,
    c14: Capacitor,
    c15: Capacitor,
    c16: Capacitor,
    c1: Coupling,
    c6: Coupling,
    c9: Coupling,
    c11: Coupling,
    c12: Coupling,
}

impl Caps {
    fn new(rate: f32) -> Self {
        let alone = |farads| Capacitor::new(farads, rate);
        let across = |farads, ohms| Capacitor::with_resistor(farads, ohms, rate);
        let series = |farads, ohms| Coupling::new(farads, ohms, rate);
        Self {
            c3: alone(C3),
            c4: across(C4, R5),
            c5: across(C5, R6),
            c7: across(C7, R11),
            c8: across(C8, R12),
            c10: alone(C10),
            c13: across(C13, R20),
            c14: alone(C14),
            c15: alone(C15),
            c16: across(C16, R19),
            c1: series(C1, R1 + R2),
            c6: series(C6, R9),
            c9: series(C9, R13),
            c11: series(C11, R15),
            c12: series(C12, R18),
        }
    }

    #[inline(always)]
    fn all(&mut self) -> ([&mut Capacitor; 10], [&mut Coupling; 5]) {
        let Self {
            c3,
            c4,
            c5,
            c7,
            c8,
            c10,
            c13,
            c14,
            c15,
            c16,
            c1,
            c6,
            c9,
            c11,
            c12,
        } = self;
        (
            [c3, c4, c5, c7, c8, c10, c13, c14, c15, c16],
            [c1, c6, c9, c11, c12],
        )
    }
}

/// Weights that no knob changes.
#[derive(Clone, Copy, Debug)]
struct Fixed {
    /// Conductance of R7 with C16 and R19 behind it, and the share of the voltage
    /// that C16 and R19 get.
    bass_branch: f64,
    bass: f64,
    /// Summing amplifier: bass, the node behind C10, the wiper, and the voltage
    /// past C12.
    sum: [f64; 4],
}

impl Fixed {
    fn new(caps: &Caps) -> Self {
        let bass_branch = 1.0 / (R7 + caps.c16.z);
        Self {
            bass_branch,
            bass: bass_branch * caps.c16.z,
            sum: [1.0 / R19, 1.0 / R16, 1.0 / R17, caps.c12.y].map(|y| y * caps.c13.z),
        }
    }
}

/// Where the gain pot's wipers are: close to an end for the first and the last fifth of
/// the turn, and quick in between.
fn gain_taper(knob: f64) -> f64 {
    /// At every second mark of the knob.
    const TRAVEL: [f64; 6] = [0.0, 0.035, 0.39, 0.73, 0.96, 1.0];
    let place = (knob / 2.0).clamp(0.0, 5.0);
    let index = (place as usize).min(4);
    let [from, to] = [TRAVEL[index], TRAVEL[index + 1]];
    from + (to - from) * (place - index as f64)
}

fn settings(knobs: [f32; 3], caps: &Caps, fixed: &Fixed) -> Settings {
    let [_, treble, output] = knobs.map(|knob| f64::from(knob) / 10.0);
    let gain = gain_taper(f64::from(knobs[0]));
    // Never quite zero ohms, like the ends of real pots.
    let end = 1.0;

    let before = GAIN * gain + end;
    let driven = 1.0 / (caps.c5.z + before);
    let node_split = 1.0 / (1.0 / caps.c3.z + fixed.bass_branch + driven);
    let leg = GAIN * (1.0 - gain) + R10 + caps.c7.z;

    // The clean network, solved from its outer nodes to the wiper.
    let (y6, y11, y12) = (caps.c6.y, caps.c11.y, caps.c12.y);
    let y10 = 1.0 / caps.c10.z;
    let node_mixed = 1.0 / (y10 + 1.0 / R16 + y11);
    let clean = 1.0 / (GAIN * gain + end);
    let to_bias = 1.0 / (GAIN * (1.0 - gain) + end);
    let node_clean = 1.0 / (1.0 / caps.c4.z + 1.0 / R8 + y6 + clean);
    let node_wiper = 1.0
        / (clean + y11 + to_bias + 1.0 / R17 + y12
            - clean * clean * node_clean
            - y11 * y11 * node_mixed);
    let from_clean = node_wiper * clean * node_clean;
    let from_mixed = node_wiper * y11 * node_mixed;
    let wiper = [
        from_clean / caps.c4.z,
        from_clean * y6,
        from_mixed * y11 - node_wiper * y11,
        -from_mixed * y10,
        node_wiper * y12,
        from_mixed * y10,
    ];
    let past_c11 = node_mixed * y11;
    let mut mixed = wiper.map(|weight| weight * past_c11);
    mixed[2] += past_c11;
    mixed[3] -= node_mixed * y10;
    mixed[5] += node_mixed * y10;
    // Around the diodes; the last term is the small-signal conductance of the
    // one that does not conduct.
    let load = caps.c9.y + (1.0 - mixed[5]) * y10 + SATURATION / THERMAL;
    let diode_scale = 1.0 / (load * THERMAL);

    let into_treble = 1.0 / (R21 + TREBLE * (1.0 - treble));
    let from_treble = 1.0 / (R23 + TREBLE * treble);
    let past = 1.0 / caps.c14.z;
    let node_treble = 1.0 / (into_treble + from_treble + past);
    let feedback = 1.0 / (1.0 / R24 + past * from_treble * node_treble);

    let output_top = 1.0 / (caps.c15.z + R25 + OUTPUT * (1.0 - output));
    let output_bottom = 1.0 / (OUTPUT * output + end) + 1.0 / R28;
    let leak = 1.0 / (R4 + R243);
    let node_output = 1.0 / (output_top + output_bottom + leak);

    Settings {
        knobs,
        split: [1.0 / caps.c3.z, fixed.bass_branch, driven].map(|y| y * node_split),
        driven: driven * before,
        leg: 1.0 / leg,
        gain: caps.c8.z / leg,
        whole: 1.0 / (leg + caps.c8.z),
        wiper,
        mixed,
        clean: [1.0 / caps.c4.z, y6, clean].map(|y| y * node_clean),
        diode_offset: (SATURATION * diode_scale).ln(),
        diode_leak: SATURATION * diode_scale,
        diode_feed: [caps.c9.y * diode_scale, diode_scale * y10],
        treble: [
            past * (1.0 - past * node_treble) * feedback,
            -(1.0 / R22 + past * into_treble * node_treble) * feedback,
        ],
        treble_wiper: [into_treble, from_treble, past].map(|y| y * node_treble),
        output: [output_top * node_output, leak * node_output],
        output_top,
    }
}

impl Circuit {
    fn new(knobs: [f32; 3], rate: f32) -> Self {
        let caps = Caps::new(rate);
        let fixed = Fixed::new(&caps);
        let settings = settings(knobs, &caps, &fixed);
        Self {
            diodes: Diodes::new(&settings),
            settings,
            fixed,
            omega: Omega::new(),
            limits: Default::default(),
            first: Default::default(),
            second: Default::default(),
            third: Default::default(),
            caps,
        }
    }

    fn turn(&mut self, knobs: [f32; 3]) {
        if knobs != self.settings.knobs {
            self.settings = settings(knobs, &self.caps, &self.fixed);
        }
    }

    fn reset(&mut self) {
        let (capacitors, couplings) = self.caps.all();
        capacitors.into_iter().for_each(Capacitor::reset);
        couplings.into_iter().for_each(Coupling::reset);
        self.diodes = Diodes::new(&self.settings);
        self.limits = Default::default();
        self.first = Default::default();
        self.second = Default::default();
        self.third = Default::default();
    }

    #[inline(always)]
    fn flush(&mut self) {
        let (capacitors, couplings) = self.caps.all();
        capacitors.into_iter().for_each(Capacitor::flush);
        couplings.into_iter().for_each(Coupling::flush);
    }

    /// One time step of the whole circuit, in volts from the resting points.
    ///
    /// Each of the four stages works on what the one before it made of the last
    /// sample. The delay of a few microseconds is inaudible, and the processor
    /// can work on all of them at once.
    #[inline(always)]
    fn tick(&mut self, x: Pair) -> Pair {
        let [clean, mixed] = self.third;
        let out = self.voice(clean, mixed);
        let [clean, bass, amplified] = self.second;
        self.third = [clean, self.clip_and_mix(clean, bass, amplified)];
        let [clean, bass, driven] = self.first;
        self.second = [clean, bass, self.amplify(driven)];
        let c1 = &mut self.caps.c1;
        let clean = c1.voltage(x) * (c1.y * R2);
        let (bass, driven) = self.split(clean);
        self.first = [clean, bass, driven];
        out
    }

    /// The treble control, and the output pot with the leak from the bypass path
    /// through R243.
    #[inline(always)]
    fn voice(&mut self, clean: Pair, mixed: Pair) -> Pair {
        let mixed = PUMPED_SUPPLY.tick(&mut self.limits[1], mixed);
        let toned = self.treble(mixed);
        let toned = PUMPED_SUPPLY.tick(&mut self.limits[2], toned);
        let (s, c15) = (&self.settings, &mut self.caps.c15);
        let [a, b] = s.output;
        let past = toned - c15.e;
        let out = past * a + clean * b;
        c15.current((past - out) * s.output_top);
        out
    }

    /// The network behind C3. Returns the bass that goes around the clipping,
    /// and the first op-amp's input.
    #[inline(always)]
    fn split(&mut self, clean: Pair) -> (Pair, Pair) {
        let Caps { c3, c5, c16, .. } = &mut self.caps;
        let [a, b, c] = self.settings.split;
        let split = (clean - c3.e) * a + c16.e * b + c5.e * c;
        let bass = c16.e + (split - c16.e) * self.fixed.bass;
        let driven = (split - c5.e) * self.settings.driven;
        c3.voltage(clean - split);
        c16.voltage(bass);
        c5.voltage(split - driven);
        (bass, driven)
    }

    /// The first op-amp. When its output stops at a rail, the feedback network
    /// is charged from there.
    #[inline(always)]
    fn amplify(&mut self, plus: Pair) -> Pair {
        let s = &self.settings;
        let Caps { c7, c8, .. } = &mut self.caps;
        let across = plus - c7.e;
        let wanted = plus + across * s.gain + c8.e;
        let Pair(free) = across * s.leg;
        let out = Pair(wanted.0.map(|v| LOW_SUPPLY.clamp(v)));
        let Pair(held) = (out - c7.e - c8.e) * s.whole;
        let current = Pair(from_fn(|n| {
            if out.0[n] == wanted.0[n] {
                free[n]
            } else {
                held[n]
            }
        }));
        c7.current(current);
        c8.current(current);
        LOW_SUPPLY.tick(&mut self.limits[0], wanted)
    }

    /// The diodes, the clean network with the second half of the gain pot, and
    /// the summing amplifier. All are connected and solved together.
    #[inline(always)]
    fn clip_and_mix(&mut self, clean: Pair, bass: Pair, amplified: Pair) -> Pair {
        let (s, f) = (&self.settings, &self.fixed);
        let Caps {
            c4,
            c6,
            c9,
            c10,
            c11,
            c12,
            c13,
            ..
        } = &mut self.caps;
        // All that is known before the diodes' voltage.
        let past_c4 = clean - c4.e;
        let known = |[a, b, c, d, e, _]: [f64; 6]| {
            (past_c4 * a + c6.e * b) + (c11.e * c + c10.e * d) + c12.e * e
        };
        let (mixed, wiper) = (known(s.mixed), known(s.wiper));

        let [a, b] = s.diode_feed;
        let feed = (amplified - c9.e) * a + (mixed + c10.e) * b;
        let diodes = self.diodes.tick(&self.omega, s, feed);
        let mixed = mixed + diodes * s.mixed[5];
        let wiper = wiper + diodes * s.wiper[5];

        let [a, b, c] = s.clean;
        let network = past_c4 * a + c6.e * b + wiper * c;
        c4.voltage(clean - network);
        c6.voltage(network);
        c9.voltage(amplified - diodes);
        c10.voltage(diodes - mixed);
        c11.voltage(mixed - wiper);
        let treble = c12.voltage(wiper);

        let [a, b, c, d] = f.sum;
        let sum = c13.e - (bass * a + mixed * b) - (wiper * c + treble * d);
        c13.voltage(sum);
        sum
    }

    /// The treble shelf around the last op-amp.
    #[inline(always)]
    fn treble(&mut self, x: Pair) -> Pair {
        let (s, c14) = (&self.settings, &mut self.caps.c14);
        let [a, b] = s.treble;
        let out = c14.e * a + x * b;
        let [a, b, c] = s.treble_wiper;
        c14.voltage(x * a + out * b + c14.e * c);
        out
    }
}

impl Effect for Halcyon {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap(|p| p);
        self.oversampler.reset();
        self.circuit.reset();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            self.circuit.turn(*self.controls.tick(|p| p));
            self.circuit.flush();
            [*l, *r] = self.oversampler.process([*l, *r], |x| {
                let volts = Pair(x.map(|x| f64::from(x * VOLTS)));
                self.circuit
                    .tick(volts)
                    .0
                    .map(|v| (v * OUTPUT_GAIN) as f32 / VOLTS)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit::Part::{self, Capacitor as C, Diode, OpAmp, Resistor as R};
    use crate::classic::reference::{Comparison, gain_between};

    /// The whole schematic, and the node of its output.
    fn schematic(knobs: [f32; 3]) -> (Vec<Part>, usize) {
        let [_, treble, output] = knobs.map(|knob| f64::from(knob) / 10.0);
        let gain = gain_taper(f64::from(knobs[0]));
        let pot = |a, b, ohms: f64| R(a, b, ohms.max(1.0));
        let op_amp = |plus, minus, out, Rails(low, high)| OpAmp {
            plus,
            minus,
            out,
            bandwidth: 3e6,
            slew: 13e6,
            low: 4.5 + low,
            high: 4.5 + high,
        };
        let diode = |from, to| Diode {
            from,
            to,
            saturation: SATURATION,
            ideality: IDEALITY,
        };
        // Node 2 is the bias of 4.5 V, 5 the input buffer's output.
        let parts = vec![
            Part::Input(1),
            Part::Supply(2, 4.5),
            R(1, 3, R1),
            C(3, 4, C1),
            R(4, 2, R2),
            op_amp(4, 5, 5, LOW_SUPPLY),
            // Behind C3: the bass, and the way to the op-amp.
            C(5, 6, C3),
            R(6, 7, R7),
            C(7, 0, C16),
            R(7, 20, R19),
            R(6, 8, R6),
            C(6, 8, C5),
            pot(8, 2, GAIN * gain),
            pot(2, 9, GAIN * (1.0 - gain)),
            R(9, 10, R10),
            R(10, 11, R11),
            C(10, 11, C7),
            R(11, 12, R12),
            C(11, 12, C8),
            op_amp(8, 11, 12, LOW_SUPPLY),
            C(12, 13, C9),
            R(13, 14, R13),
            diode(14, 0),
            diode(0, 14),
            C(14, 15, C10),
            R(15, 20, R16),
            C(15, 16, C11),
            R(16, 17, R15),
            // The clean network, with its wiper at 17.
            R(5, 18, R5),
            C(5, 18, C4),
            R(18, 2, R8),
            C(18, 19, C6),
            R(19, 2, R9),
            pot(18, 17, GAIN * gain),
            pot(17, 2, GAIN * (1.0 - gain)),
            R(17, 20, R17),
            C(17, 21, C12),
            R(21, 20, R18),
            op_amp(2, 20, 22, PUMPED_SUPPLY),
            R(20, 22, R20),
            C(20, 22, C13),
            R(22, 23, R22),
            R(23, 24, R24),
            R(22, 25, R21),
            pot(25, 26, TREBLE * (1.0 - treble)),
            pot(26, 27, TREBLE * treble),
            R(27, 24, R23),
            C(26, 23, C14),
            op_amp(2, 23, 24, PUMPED_SUPPLY),
            C(24, 28, C15),
            R(28, 29, R25),
            pot(29, 30, OUTPUT * (1.0 - output)),
            pot(30, 0, OUTPUT * output),
            R(30, 0, R28),
            // From the bypass path.
            C(5, 31, 4.7e-6),
            R(31, 0, 100e3),
            R(31, 30, R4 + R243),
        ];
        (parts, 30)
    }

    fn compare(knobs: [f32; 3], test: impl Fn(&Comparison)) {
        let (parts, output) = schematic(knobs);
        test(&Comparison {
            id: "halcyon",
            settings: &[
                ("gain", knobs[0]),
                ("treble", knobs[1]),
                ("output", knobs[2]),
            ],
            gain: OUTPUT_GAIN,
            parts: &parts,
            output,
        });
    }

    #[test]
    fn matches_the_schematic() {
        let notes = [(110.0, 0.6), (220.0, 0.15), (440.0, 0.03)];
        for (knobs, notes) in [
            ([0.0, 5.0, 5.0], &notes[..1]),
            ([4.0, 4.0, 5.0], &notes[..]),
            ([7.0, 0.0, 10.0], &notes[1..2]),
            ([10.0, 10.0, 2.0], &notes[..]),
        ] {
            compare(knobs, |c| c.check(notes));
        }
    }

    /// The published analysis has 40 dB around 1 kHz at full gain, and the fitted
    /// capacitors add 2.
    #[test]
    fn schematic_has_about_the_published_gain() {
        let gain = |hz| {
            let (parts, _) = schematic([10.0, 5.0, 5.0]);
            // First op-amp only.
            gain_between(&parts, (8, 12), hz)
        };
        assert!((gain(960.0) - 42.0).abs() < 1.0, "{} dB", gain(960.0));
        assert!(gain(80.0) < gain(960.0) - 6.0);
        assert!(gain(8000.0) < gain(960.0) - 6.0);
    }

    #[test]
    #[ignore = "slow and only prints"]
    fn survey() {
        for knobs in [
            [0.0, 5.0, 5.0],
            [2.0, 7.0, 3.0],
            [4.0, 4.0, 5.0],
            [7.0, 0.0, 10.0],
            [10.0, 10.0, 5.0],
        ] {
            compare(knobs, |c| c.survey());
        }
    }
}
