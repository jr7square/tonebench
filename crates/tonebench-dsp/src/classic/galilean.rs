//! Stereo chorus after the Roland SDD-320 "Dimension D" of 1979.
//!
//! Two delays sweep in opposite directions. Each output gets its own input, the
//! other side's delay, and a thin, inverted copy of its own delay, which widens
//! the picture without a wobble. Around each delay the treble is lifted and
//! taken back, and an NE570 halves and restores the range of levels. Roland's
//! service notes of 30 October 1979 give the schematic, the levels along the way,
//! the oscillator's periods and the range of both delays in every mode:
//! synthxl.com/wp-content/uploads/2019/06/Roland-Sdd-320-Service-note.pdf (read
//! December 2026). The compander's constants are from its data sheet,
//! onsemi.com/pdf/datasheet/ne570-d.pdf (read December 2026).
//!
//! The delays bend with the oscillator's voltage as 150 pF charging through 330k
//! would have it, between the times in the notes. The buttons are a knob here,
//! which passes smoothly from one mode to the next.
//!
//! Assumed: how far the compander's amplifier swings, and that the brigades bend
//! as the MN3007 of the CE-2 does, see `regatta.rs`. Left out: noise, the
//! balanced connections, and the stage at the output that inverts everything.

use crate::control::Controls;
use crate::drive::VOLTS;
use crate::lfo::Lfo;
use crate::{Descriptor, Effect, Kind, ParamSpec, Taper};

use super::bucket::{Brigade, Corner, INTERVAL, Link, Response, triangle};
use super::compander::Averager;
use super::parts::{Coupling, Pair};
use super::regatta::MN3007_LIMIT;

static PARAMS: [ParamSpec; 1] = [ParamSpec {
    id: "mode",
    name: "Dimension",
    unit: "",
    min: 1.0,
    max: 4.0,
    default: 2.0,
    taper: Taper::Linear,
}];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "galilean",
    name: "Galilean",
    kind: Kind::Chorus,
    about: "Makes a sound wide and deep without any wobble you could point at. Four settings, \
            from barely there to lush, for two speakers.",
    inspired_by: Some("Roland SDD-320 Dimension D (1979)"),
    params: &PARAMS,
    create: |rate| Box::new(Galilean::new(rate)),
};

/// For every mode: shortest and longest delay in seconds, sweeps a second, and
/// gain of the inverted copy, 6.8k or 6.8k and 15k over 22k.
const MODES: [[f32; 4]; 4] = [
    [8e-3, 12e-3, 0.25, 6.8 / 22.0],
    [5e-3, 10e-3, 0.25, 6.8 / 22.0],
    [6e-3, 9e-3, 0.5, 6.8 / 22.0],
    [6e-3, 9e-3, 0.5, 21.8 / 22.0],
];

const STAGES: usize = 1024;
/// 330k and 150 pF, for every stage.
const CLOCK_SECONDS: f64 = 330e3 * 150e-12 * STAGES as f64;
/// What the filters add to the delay of the brigade.
const FILTER_SECONDS: f64 = 0.093e-3;

/// 0.22 uF at both halves of the compander.
const AVERAGING: f32 = 0.22e-6;
/// Its amplifier on 14 V, 1 V short of either end.
const SWING: f32 = 6.0;
/// 10k and 4.7k around the amplifier after the brigade, and 0.5 dB for the brigade
/// itself. With that a tone of 1 kHz leaves both the dry and the delayed way at
/// +4 dBm, as in the notes.
const GAIN: f64 = 1.47 * 1.063;

/// Feedback of the output stage, 10k beside 22k.
const MIX: f64 = 6.875e3;

/// Makes the pedal as loud as the bypassed signal.
const MAKEUP: f64 = 1.09;

fn map([mode]: [f32; 1]) -> [f32; 4] {
    let place = (mode - 1.0).clamp(0.0, 3.0);
    let from = (place as usize).min(2);
    let share = place - from as f32;
    std::array::from_fn(|i| MODES[from][i] + share * (MODES[from + 1][i] - MODES[from][i]))
}

/// Seconds between the `short` and the `long` delay for an oscillator voltage
/// from -1 to 1.
fn delay([short, long]: [f32; 2], volts: f64) -> f64 {
    let charge = |seconds: f32| (f64::from(seconds) / CLOCK_SECONDS).exp();
    let share = 0.5 + 0.5 * volts;
    CLOCK_SECONDS * (charge(short) + share * (charge(long) - charge(short))).ln()
}

/// Two followers with a pair of 12k each, and the brigade's bias network.
fn before() -> Response {
    let pair = |output, ground| {
        Response::chain(&[
            Link::Series(12e3),
            Link::Output(output),
            Link::Series(12e3),
            Link::Ground(ground),
        ])
    };
    let bias = [Link::Series(4.7e3), Link::Ground(1e-9), Link::Load(100e3)];
    pair(4.7e-9, 330e-12)
        .then(&pair(1.8e-9, 1.2e-9))
        .then(&Response::chain(&bias))
}

fn after() -> Response {
    Response::chain(&[
        Link::Series(12e3),
        Link::Output(5.6e-9),
        Link::Series(12e3),
        Link::Ground(330e-12),
    ])
    .then(&Response::chain(&[
        Link::Series(12e3),
        Link::Ground(2.7e-9),
        Link::Series(12e3),
        Link::Output(4.7e-9),
        Link::Series(12e3),
        Link::Ground(330e-12),
    ]))
}

/// A capacitor and a resistor into an amplifier with so many ohms of feedback.
fn into(farads: f64, ohms: f64, feedback: f64, rate: f32) -> Corner {
    Corner::new([0.0, farads * feedback], [1.0, farads * ohms], rate)
}

/// The amplifier that takes the treble back after the delay.
struct Relief {
    input: Coupling,
    feedback: [Coupling; 3],
}

impl Relief {
    fn new(rate: f32) -> Self {
        Self {
            input: Coupling::new(47e-9, 47e3, rate),
            feedback: [
                Coupling::new(47e-9, 330e3, rate),
                Coupling::new(3.3e-9, 47e3, rate),
                Coupling::new(150e-12, 0.0, rate),
            ],
        }
    }

    #[inline(always)]
    fn tick(&mut self, x: Pair) -> Pair {
        let mut current = (x - self.input.e) * self.input.y;
        let mut conductance = 1.0 / 680e3;
        for part in &self.feedback {
            current = current + part.e * part.y;
            conductance += part.y;
        }
        let y = current * (1.0 / conductance);
        self.input.voltage(x);
        self.input.flush();
        for part in &mut self.feedback {
            part.voltage(y);
            part.flush();
        }
        y
    }

    fn reset(&mut self) {
        self.input.reset();
        self.feedback.iter_mut().for_each(Coupling::reset);
    }
}

struct Galilean {
    rate: f32,
    controls: Controls<1, 4>,
    lfo: Lfo,
    /// The two branches that lift the treble.
    lift: [Corner; 2],
    compressor: Averager,
    /// One for each side, as each has its own clock.
    brigades: [Brigade; 2],
    coupling: Corner,
    expander: Averager,
    relief: Relief,
    dry: Corner,
    bass: [Corner; 2],
    across: Corner,
    own: [Corner; 2],
}

impl Galilean {
    fn new(rate: f32) -> Self {
        let brigade = || Brigade::new(STAGES, &before(), &after(), MN3007_LIMIT, rate);
        Self {
            rate,
            controls: Controls::new(&PARAMS, rate, map),
            lfo: Lfo::default(),
            lift: [
                into(3.3e-9, 47e3, 22e3, rate),
                into(47e-9, 220e3, 22e3, rate),
            ],
            compressor: Averager::new(AVERAGING, rate),
            brigades: [brigade(), brigade()],
            coupling: Corner::high_pass(47e-9 * 101e3, rate),
            expander: Averager::new(AVERAGING, rate),
            relief: Relief::new(rate),
            dry: into(1e-6, 10e3, MIX, rate),
            bass: [
                Corner::new([1.0, 0.0], [1.0, 47e3 * 15e-9], rate),
                into(0.47e-6, 47e3, MIX, rate),
            ],
            across: into(0.1e-6, 10e3, MIX, rate),
            own: [
                Corner::high_pass(22e3 * 15e-9, rate),
                into(27e-9, 10e3, MIX, rate),
            ],
        }
    }

    /// Both delayed signals, with the delays in seconds when they are due.
    #[inline(always)]
    fn wet(&mut self, input: [f64; 2], delays: Option<[f64; 2]>) -> [f64; 2] {
        if let Some(delays) = delays {
            for (brigade, seconds) in self.brigades.iter_mut().zip(delays) {
                brigade.set_delay(seconds - FILTER_SECONDS);
            }
        }
        let [treble, rest] = self.lift.each_mut().map(|part| part.tick(input));
        let lifted = std::array::from_fn(|i| (treble[i] + rest[i]) as f32);
        let [l, r] = self.compressor.compress_within(SWING, lifted);
        let [left, right] = &mut self.brigades;
        let late = [
            left.tick([f64::from(l), 0.0])[0],
            right.tick([f64::from(r), 0.0])[0],
        ];
        let late = self.coupling.tick(late).map(|x| (x * GAIN) as f32);
        self.relief
            .tick(Pair(self.expander.expand(late).map(f64::from)))
            .0
    }

    /// What the output stages add up.
    #[inline(always)]
    fn mix(&mut self, input: [f64; 2], wet: [f64; 2], inverted: f64) -> [f64; 2] {
        let dry = self.dry.tick(input);
        let [low, coupling] = &mut self.bass;
        let bass = coupling.tick(low.tick(input));
        let [other_right, other_left] = self.across.tick(wet);
        let [thin, output] = &mut self.own;
        let own = output.tick(thin.tick(wet));
        [
            dry[0] + bass[0] + other_left - inverted * own[0],
            dry[1] + bass[1] + other_right - inverted * own[1],
        ]
    }
}

impl Effect for Galilean {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap(map);
        self.lfo = Lfo::default();
        self.compressor.reset();
        self.expander.reset();
        self.relief.reset();
        self.brigades.iter_mut().for_each(Brigade::reset);
        let single = [&mut self.coupling, &mut self.dry, &mut self.across];
        let pairs = [&mut self.lift, &mut self.bass, &mut self.own];
        for corner in single.into_iter().chain(pairs.into_iter().flatten()) {
            corner.reset();
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            let &[short, long, hz, inverted] = self.controls.tick(map);
            let delays = self.brigades[0].is_due().then(|| {
                self.lfo.tick(hz, self.rate / INTERVAL as f32);
                // Starts in the middle of the sweep.
                let volts = triangle(self.lfo.position() + 0.25);
                [volts, -volts].map(|v| delay([short, long], v))
            });
            let input = [*l, *r].map(|x| f64::from(x * VOLTS));
            let wet = self.wet(input, delays);
            let output = self.mix(input, wet, f64::from(inverted));
            [*l, *r] = output.map(|y| (y * MAKEUP) as f32 / VOLTS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit::{Circuit, Node, Part};
    use crate::classic::testing::print_cost;
    use crate::measure::{
        alias_level, chord, db, effect, loudness, roughness_while_moving, run, sine, tone_level,
    };
    use crate::{Coefficients, Svf};

    const RATE: f32 = 48_000.0;
    const FINE: f32 = 192_000.0;
    /// Volts of a tone at +4 dBm.
    const PLUS_4: f32 = 1.228 * std::f32::consts::SQRT_2;

    fn op_amp(plus: Node, minus: Node, out: Node) -> Part {
        Part::OpAmp {
            plus,
            minus,
            out,
            bandwidth: 1e7,
            slew: 1e8,
            low: -13.0,
            high: 13.0,
        }
    }

    /// Gain of a circuit from its input to a node.
    fn gain(parts: &[Part], node: Node, hz: f32) -> f32 {
        let input = sine(hz, 0.1, FINE, 48_000);
        let output = Circuit::new(parts, f64::from(FINE)).run(&input, node);
        db(tone_level(&output, hz, FINE) / 0.1)
    }

    fn lift() -> Vec<Part> {
        vec![
            Part::Input(1),
            Part::Capacitor(1, 2, 3.3e-9),
            Part::Resistor(2, 4, 47e3),
            Part::Capacitor(1, 3, 47e-9),
            Part::Resistor(3, 4, 220e3),
            Part::Resistor(4, 5, 22e3),
            Part::Capacitor(4, 5, 47e-12),
            op_amp(0, 4, 5),
        ]
    }

    fn relief() -> Vec<Part> {
        vec![
            Part::Input(1),
            Part::Capacitor(1, 2, 47e-9),
            Part::Resistor(2, 3, 47e3),
            Part::Resistor(3, 4, 680e3),
            Part::Resistor(3, 5, 330e3),
            Part::Capacitor(5, 4, 47e-9),
            Part::Resistor(3, 6, 47e3),
            Part::Capacitor(6, 4, 3.3e-9),
            Part::Capacitor(3, 4, 150e-12),
            op_amp(0, 3, 4),
        ]
    }

    /// From the compressor to the expander, without the brigade.
    fn ladders() -> Vec<Part> {
        let r = |a, b| Part::Resistor(a, b, 12e3);
        vec![
            Part::Input(1),
            r(1, 2),
            Part::Capacitor(2, 4, 4.7e-9),
            r(2, 3),
            Part::Capacitor(3, 0, 330e-12),
            op_amp(3, 4, 4),
            r(4, 5),
            Part::Capacitor(5, 7, 1.8e-9),
            r(5, 6),
            Part::Capacitor(6, 0, 1.2e-9),
            op_amp(6, 7, 7),
            Part::Resistor(7, 8, 4.7e3),
            Part::Capacitor(8, 0, 1e-9),
            Part::Resistor(8, 0, 100e3),
            // The brigade, as a follower.
            op_amp(8, 9, 9),
            Part::Capacitor(9, 10, 47e-9),
            Part::Resistor(10, 11, 1e3),
            Part::Resistor(11, 0, 100e3),
            Part::Capacitor(11, 0, 220e-12),
            op_amp(11, 12, 12),
            r(12, 13),
            Part::Capacitor(13, 15, 5.6e-9),
            r(13, 14),
            Part::Capacitor(14, 0, 330e-12),
            op_amp(14, 15, 15),
            r(15, 16),
            Part::Capacitor(16, 0, 2.7e-9),
            r(16, 17),
            Part::Capacitor(17, 19, 4.7e-9),
            r(17, 18),
            Part::Capacitor(18, 0, 330e-12),
            op_amp(18, 19, 19),
        ]
    }

    /// A tone through one of the delays, held still.
    fn delayed(hz: f32, volts: f32) -> Vec<f32> {
        let mut fx = Galilean::new(RATE);
        sine(hz, volts, RATE, 48_000)
            .iter()
            .map(|x| {
                let due = fx.brigades[0].is_due().then_some([7e-3; 2]);
                fx.wet([f64::from(*x); 2], due)[0] as f32
            })
            .collect()
    }

    #[test]
    fn the_delayed_signal_follows_the_schematic() {
        let level = |hz: f32| db(tone_level(&delayed(hz, PLUS_4), hz, RATE) / PLUS_4);
        // The compander makes what is between its halves count twice: the filters,
        // and the little that the brigade's steps lose.
        let real = |hz: f32| {
            let step = std::f32::consts::PI * hz * 7e-3 / 512.0;
            let between = gain(&ladders(), 19, hz) + db(step.sin() / step);
            gain(&lift(), 5, hz) + gain(&relief(), 4, hz) + 2.0 * between
        };
        let middle = real(1_000.0);
        // As the notes print them: -4 dBm in front of the compressor.
        let lifted = gain(&lift(), 5, 1_000.0);
        println!("lifted {lifted}, delayed {}", level(1_000.0));
        assert!((lifted + 8.0).abs() < 0.5, "{lifted}");
        assert!(level(1_000.0).abs() < 0.2, "{}", level(1_000.0));
        for hz in [
            60.0, 110.0, 250.0, 500.0, 2_000.0, 3_500.0, 5_500.0, 8_000.0,
        ] {
            let (ours, real) = (level(hz), real(hz) - middle);
            println!("{hz}: {ours:.2} for {real:.2}");
            assert!((ours - real).abs() < 0.5, "{hz}: {ours} for {real}");
        }
    }

    #[test]
    fn the_output_stage_follows_the_schematic() {
        // Dry signal, own delay, other delay.
        for source in 0..3 {
            for inverted in [6.8e3, 21.8e3] {
                let mut parts = vec![Part::Input(1)];
                let mut from = [0; 3];
                from[source] = 1;
                let [dry, own, other] = from;
                parts.extend([
                    Part::Capacitor(dry, 2, 1e-6),
                    Part::Resistor(2, 3, 10e3),
                    Part::Resistor(dry, 4, 47e3),
                    Part::Capacitor(4, 0, 15e-9),
                    op_amp(4, 5, 5),
                    Part::Capacitor(5, 6, 0.47e-6),
                    Part::Resistor(6, 3, 47e3),
                    Part::Resistor(own, 7, 22e3),
                    Part::Capacitor(7, 8, 15e-9),
                    Part::Resistor(8, 9, inverted),
                    op_amp(0, 8, 9),
                    Part::Capacitor(9, 10, 27e-9),
                    Part::Resistor(10, 3, 10e3),
                    Part::Capacitor(other, 11, 0.1e-6),
                    Part::Resistor(11, 3, 10e3),
                    Part::Resistor(3, 12, 10e3),
                    Part::Resistor(3, 12, 22e3),
                    Part::Capacitor(3, 12, 47e-12),
                    op_amp(0, 3, 12),
                ]);
                for hz in [50.0, 150.0, 400.0, 1_500.0, 6_000.0] {
                    let mut fx = Galilean::new(RATE);
                    let output: Vec<f32> = sine(hz, 0.1, RATE, 24_000)
                        .iter()
                        .map(|x| {
                            let x = f64::from(*x);
                            let on = |n: usize| if n == source { x } else { 0.0 };
                            let gain = inverted / 22e3;
                            fx.mix([on(0); 2], [on(1), on(2)], gain)[0] as f32
                        })
                        .collect();
                    let ours = db(tone_level(&output, hz, RATE) / 0.1);
                    let real = gain(&parts, 12, hz);
                    assert!((ours - real).abs() < 0.15, "{hz}: {ours} for {real}");
                }
            }
        }
    }

    /// The check in Roland's notes: a square wave of 40 Hz and 1 V, and when its
    /// edges come back.
    #[test]
    fn delays_sweep_as_far_as_in_the_service_notes() {
        for (mode, [low, high]) in [(1.0, [8.0, 12.0]), (2.0, [5.0, 10.0]), (4.0, [6.0, 9.0])] {
            let values = map([mode]);
            let mut fx = Galilean::new(RATE);
            let mut lfo = Lfo::default();
            let mut wet = [Vec::new(), Vec::new()];
            let len = (RATE / values[2]) as usize + 4_800;
            for n in 0..len {
                let due = fx.brigades[0].is_due().then(|| {
                    lfo.tick(values[2], RATE / 16.0);
                    let volts = triangle(lfo.position() + 0.25);
                    [volts, -volts].map(|v| delay([values[0], values[1]], v))
                });
                let x = if n % 1200 < 600 { 0.5 } else { -0.5 };
                for (all, y) in wet.iter_mut().zip(fx.wet([x; 2], due)) {
                    all.push(y);
                }
            }
            let mut seen = [[f32::MAX, 0.0_f32]; 2];
            let mut sums = Vec::new();
            for edge in (1200..len - 1200).step_by(1200) {
                let late = wet.each_ref().map(|y| {
                    // The steepest rise.
                    let part = &y[edge + 100..edge + 599];
                    let at = (1..part.len())
                        .max_by(|a, b| {
                            let rise = |n: usize| part[n] - part[n - 1];
                            rise(*a).total_cmp(&rise(*b))
                        })
                        .unwrap();
                    (at + 100) as f32 * 1000.0 / RATE
                });
                for (seen, late) in seen.iter_mut().zip(late) {
                    *seen = [seen[0].min(late), seen[1].max(late)];
                }
                sums.push(late[0] + late[1]);
            }
            println!("mode {mode}: {seen:?}");
            for [least, most] in seen {
                assert!((least - low).abs() < 0.2, "mode {mode}: {least}");
                assert!((most - high).abs() < 0.2, "mode {mode}: {most}");
            }
            // In opposite directions.
            let middle = low + high;
            assert!(sums.iter().all(|s| (s - middle).abs() < 0.8), "{sums:?}");
        }
    }

    /// Level of the octave around a frequency.
    fn octave(x: &[f32], hz: f32) -> f32 {
        let high = Coefficients::high_pass(hz * 0.707, 0.707, RATE);
        let low = Coefficients::low_pass(hz * 1.414, 0.707, RATE);
        let (mut a, mut b) = (Svf::default(), Svf::default());
        let y = x.iter().map(|x| b.tick(&low, a.tick(&high, *x)).powi(2));
        db((y.sum::<f32>() / x.len() as f32).sqrt())
    }

    #[test]
    fn is_wide_and_leaves_no_holes_in_mono() {
        let input = chord(0.3, RATE).repeat(8);
        for mode in [1.0, 2.0, 3.0, 4.0] {
            let mut fx = effect("galilean", RATE, &[("mode", mode)]);
            fx.reset();
            let (mut left, mut right) = (input.clone(), input.clone());
            fx.process(&mut left, &mut right);
            let mix = |sign: f32| -> Vec<f32> {
                let pairs = left.iter().zip(&right);
                pairs.map(|(l, r)| 0.5 * (l + sign * r)).collect()
            };
            let dry = loudness(&input, RATE);
            let [mono, sides] = [1.0, -1.0].map(|s| loudness(&mix(s), RATE) - dry);
            let each = [&left, &right].map(|x| loudness(x, RATE) - dry);
            println!("mode {mode}: mono {mono:.2}, sides {sides:.2}, each {each:.2?}");
            assert!((each[0] - each[1]).abs() < 0.5, "{each:?}");
            // No octave gets lost.
            for hz in [150.0, 300.0, 600.0, 1_200.0, 2_400.0] {
                let level = |x: &[f32]| octave(x, hz);
                let loss = level(&input) - level(&mix(1.0));
                print!("{loss:.1} ");
                assert!(loss < 3.0, "mode {mode}: {loss} dB at {hz} Hz");
            }
            assert!((-20.0..-4.0).contains(&sides), "{sides}");
            assert!(mono > each[0] - 1.5 && mono.abs() < 2.0, "{mono}");
        }
    }

    #[test]
    fn behaves_well() {
        let strum = chord(0.3, RATE).repeat(8);
        let output = run(&mut *effect("galilean", RATE, &[]), &strum);
        let change = loudness(&output, RATE) - loudness(&strum, RATE);
        println!("{change} dB");
        assert!(change.abs() < 0.5, "{change} dB");

        let silence = run(&mut *effect("galilean", RATE, &[]), &[0.0; 4800]);
        assert!(silence.iter().all(|x| x.abs() < 1e-7));

        let level = roughness_while_moving("galilean", 3e-3);
        println!("rough {level}");
        assert!(level < -60.0, "{level} dB");

        let output = delayed(1318.5, 1.5);
        let level = alias_level(&output[8_000..], 1318.5, RATE);
        println!("alias {level}");
        assert!(level < -60.0, "{level} dB");
    }

    #[test]
    fn sounds_the_same_at_every_rate_and_stays_bounded() {
        let level = |rate: f32| {
            let input = sine(1_100.0, 0.2, rate, (2.0 * rate) as usize);
            loudness(&run(&mut *effect("galilean", rate, &[]), &input), rate)
        };
        let expected = level(48_000.0);
        for rate in [44_100.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0] {
            assert!((level(rate) - expected).abs() < 0.2, "{rate}");
            let mut loud = sine(130.0, 1.0, rate, (0.5 * rate) as usize);
            loud.extend(vec![0.0; rate as usize]);
            let output = run(&mut *effect("galilean", rate, &[("mode", 4.0)]), &loud);
            assert!(output.iter().all(|x| x.abs() < 4.0));
            let end = output[output.len() - 100..].iter();
            assert!(end.fold(0.0_f32, |m, x| m.max(x.abs())) < 1e-4);
        }
    }

    #[test]
    #[ignore = "a measurement"]
    fn cost() {
        print_cost("galilean", &[]);
    }
}
