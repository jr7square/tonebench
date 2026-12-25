//! Stereo chorus and vibrato after the Boss CE-1 "Chorus Ensemble" of 1976.
//!
//! An amplifier with a gain of 48 behind the Level control, which clips when it
//! is turned up, feeds two ways. One goes straight to the first output. The other
//! lifts the treble, goes through a 512-stage bucket brigade between two low-pass
//! filters, and to the second output. For chorus a triangle bends the clock as
//! far as it goes, and Intensity is its speed. For vibrato another oscillator
//! takes over, with Depth and Rate. Roland's drawing of March 1978, with
//! voltages at fourteen points: generalguitargadgets.com/wp-content/uploads/
//! BossCE-1v2.gif, and the later board at BossCE-1v1.gif (both read December
//! 2026).
//!
//! The clock's period runs from 5 to 16 us, as printed, for control voltages
//! from 0 to 11 V. In between it bends as 250 pF discharging through 47k would
//! have it, whose calculated ends of 3.3 and 17 us confirm the law.
//!
//! In the original the dry signal stays at its output for vibrato too. Here both
//! sides then get the delayed signal, as if one listened to that output alone.
//! Assumed: that the brigade bends as the MN3007 of the CE-2 does, see
//! `regatta.rs`, and that the amplifier swings to its supply of 13 V, close to the
//! 26 V that the drawing has for one like it. Left out: the noise gate, the
//! microphone amplifier behind the High input, and the peak light.

use crate::control::Controls;
use crate::drive::{VOLTS, knob};
use crate::lfo::Lfo;
use crate::{Descriptor, Effect, Kind, ParamSpec, Taper};

use super::audio_taper;
use super::bucket::{Brigade, Corner, INTERVAL, Link, Response, triangle};
use super::compander::{Bend, clip};
use super::regatta::MN3007_LIMIT;

static PARAMS: [ParamSpec; 5] = [
    knob("level", "Level", 4.0),
    // A square wave of 27 V through 100k, the 10k control over 1.5k, and 118k
    // into 82 nF, between turning points 23 V apart.
    ParamSpec {
        id: "intensity",
        name: "Intensity",
        unit: "Hz",
        min: 0.41,
        max: 3.13,
        default: 0.8,
        taper: Taper::Linear,
    },
    knob("depth", "Depth", 6.0),
    // Where 2.2k with the control, 10 uF, 3.9k and 4.7 uF shift the phase by a
    // quarter turn, into the 18k of an integrator.
    ParamSpec {
        id: "rate",
        name: "Rate",
        unit: "Hz",
        min: 3.17,
        max: 9.17,
        default: 5.5,
        taper: Taper::Log,
    },
    ParamSpec {
        id: "vibrato",
        name: "Vibrato",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        taper: Taper::Linear,
    },
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "cremona",
    name: "Cremona",
    kind: Kind::Chorus,
    about: "The first chorus: your guitar on one side and its slowly bending twin on the other, \
            behind a warm preamp. Also a singing vibrato.",
    inspired_by: Some("Boss CE-1 (1976)"),
    params: &PARAMS,
    create: |rate| Box::new(Cremona::new(rate)),
};

const STAGES: usize = 512;
/// A cycle of the clock moves the signal by two stages.
const CYCLES: f64 = STAGES as f64 / 2.0;
/// Twice 250 pF through 47k.
const CLOCK_SECONDS: f64 = 2.0 * 250e-12 * 47e3;
/// Shortest and longest period, and the control voltage for the longest.
const PERIODS: [f64; 2] = [5e-6, 16e-6];
const CONTROL: f64 = 11.0;

/// Swing of the amplifier around the middle.
const SWING: f64 = 13.0;
/// 470k over 10k, with 0.47 uF.
const PREAMP: [f64; 2] = [0.47e-6 * 480e3, 0.47e-6 * 10e3];

/// What the brigade and the control that cancels its clock let through. The
/// drawing has 4 V in front of them and 2 V behind.
const THROUGH: f64 = 0.5;

/// Makes the pedal as loud as the bypassed signal, on average of both sides.
const MAKEUP: f64 = 5.27;

/// Peak voltage of the vibrato's oscillator.
const VIBRATO_PEAK: f64 = 3.25;

/// Control voltage of the clock for vibrato, resting and swinging, and what it
/// passes on its way to 1 uF, for the wiper's place on the Depth control.
fn vibrato(depth: f64) -> ([f64; 2], f64) {
    // 4.7k from the oscillator and 8.2k from 14 V into 50k over 4.7k.
    let load = 1.0 / 54.7 + 1.0 / 4.7 + 1.0 / 8.2;
    let lower = 4.7 + 50.0 * depth;
    let share = lower / 54.7;
    let source = 54.7 - lower + 1.0 / (1.0 / 4.7 + 1.0 / 8.2);
    (
        [share * 14.0 / 8.2 / load, share * VIBRATO_PEAK / 4.7 / load],
        1e3 * (1.0 + lower * source / (lower + source)),
    )
}

/// Seconds in the brigade for a control voltage.
fn delay(volts: f64) -> f64 {
    let [short, long] = PERIODS.map(|period| (period / CLOCK_SECONDS).exp());
    let charge = short + (long - short) * (volts / CONTROL).clamp(0.0, 1.0);
    CYCLES * CLOCK_SECONDS * charge.ln()
}

fn before() -> Response {
    Response::chain(&[
        Link::Bridged(22e3, 6.8e-9),
        Link::Load(10e3),
        Link::Series(10e3),
        Link::Output(4.7e-9),
        Link::Series(10e3),
        Link::Ground(1e-9),
    ])
}

fn after() -> Response {
    Response::chain(&[
        Link::Series(22e3),
        Link::Ground(4.7e-9),
        Link::Series(6.8e3),
        Link::Output(1e-9),
        Link::Series(15e3),
        Link::Output(1e-9),
        Link::Series(15e3),
        Link::Ground(470e-12),
    ])
}

/// 0.47 uF and a resistor into `load`, of which `share` gets out.
fn output(series: f64, load: f64, share: f64, rate: f32) -> Corner {
    let c = 0.47e-6;
    Corner::new([0.0, c * load * share], [1.0, c * (series + load)], rate)
}

struct Cremona {
    rate: f32,
    controls: Controls<5, 5>,
    chorus: Lfo,
    vibrato: Lfo,
    volts: f64,
    lift: Corner,
    amplifier: Bend,
    /// 0.1 uF and 100k in front of the brigade.
    coupling: Corner,
    brigade: Brigade,
    wet: Corner,
    dry: Corner,
}

fn map([level, intensity, depth, rate, vibrato]: [f32; 5]) -> [f32; 5] {
    [audio_taper(level), intensity, depth / 10.0, rate, vibrato]
}

impl Cremona {
    fn new(rate: f32) -> Self {
        let [above, below] = PREAMP;
        Self {
            rate,
            controls: Controls::new(&PARAMS, rate, map),
            chorus: Lfo::default(),
            vibrato: Lfo::default(),
            volts: 0.5 * CONTROL,
            lift: Corner::new([1.0, above], [1.0, below], rate),
            amplifier: Bend::fine(rate, 160.0, clip(SWING)),
            coupling: Corner::high_pass(0.1e-6 * 100e3, rate),
            brigade: Brigade::new(STAGES, &before(), &after(), MN3007_LIMIT, rate),
            // 2.2k, and 2.2k into 4.7k beside 100k.
            wet: output(2.2e3, 6.455e3, 4.7 / 6.9, rate),
            // 12k, and 3.3k into 4.7k beside 1.5k.
            dry: output(12e3, 1.263e3, 4.7 / 8.0, rate),
        }
    }

    /// Volts at the dry and at the delayed output for volts at the Level
    /// control's wiper.
    #[inline(always)]
    fn frame(&mut self, input: [f64; 2]) -> [[f64; 2]; 2] {
        let lifted = self.lift.tick(input).map(|x| x as f32);
        let loud = self.amplifier.tick(lifted).map(f64::from);
        let late = self.brigade.tick(self.coupling.tick(loud));
        [
            self.dry.tick(loud),
            self.wet.tick(late.map(|x| x * THROUGH)),
        ]
    }

    /// Moves the clock.
    fn sweep(&mut self, [intensity, depth, rate, share]: [f32; 4]) {
        let block = self.rate / INTERVAL as f32;
        self.chorus.tick(intensity, block);
        self.vibrato.tick(rate, block);
        let share = f64::from(share);
        // Starts in the middle of the sweep.
        let chorus = CONTROL * (0.5 + 0.5 * triangle(self.chorus.position() + 0.25));
        let ([rest, swing], ohms) = vibrato(f64::from(depth));
        let sine = rest + swing * f64::from(self.vibrato.sine(0.0));
        let goal = chorus + (sine - chorus) * share;
        // Into 1 uF.
        let seconds = 1e-6 * (4.0e3 + (ohms - 4.0e3) * share);
        let coefficient = 1.0 - (-1.0 / (seconds * f64::from(block))).exp();
        self.volts += (goal - self.volts) * coefficient;
        self.brigade.set_delay(delay(self.volts));
    }
}

impl Effect for Cremona {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap(map);
        self.chorus = Lfo::default();
        self.vibrato = Lfo::default();
        self.volts = 0.5 * CONTROL;
        self.lift.reset();
        self.amplifier.reset();
        self.coupling.reset();
        self.brigade.reset();
        self.wet.reset();
        self.dry.reset();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            let &[level, intensity, depth, rate, share] = self.controls.tick(map);
            if self.brigade.is_due() {
                self.sweep([intensity, depth, rate, share]);
            }
            let [dry, wet] = self.frame([*l, *r].map(|x| f64::from(x * VOLTS * level)));
            let share = f64::from(share);
            let near = dry[0] * (1.0 - share) + wet[0] * share;
            [*l, *r] = [near, wet[1]].map(|y| (y * MAKEUP) as f32 / VOLTS);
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

    fn follower(plus: Node, out: Node) -> Part {
        Part::OpAmp {
            plus,
            minus: out,
            out,
            bandwidth: 1e7,
            slew: 1e8,
            low: -13.0,
            high: 13.0,
        }
    }

    const BEFORE: Node = 5;
    const AFTER: Node = 13;
    const WET: Node = 16;
    const DRY: Node = 19;

    /// From the amplifier's output to both jacks, with a follower for the brigade.
    fn schematic() -> Vec<Part> {
        vec![
            Part::Input(1),
            Part::Resistor(1, 2, 22e3),
            Part::Capacitor(1, 2, 6.8e-9),
            Part::Resistor(2, 0, 10e3),
            Part::Resistor(2, 3, 10e3),
            Part::Capacitor(3, 5, 4.7e-9),
            Part::Resistor(3, 4, 10e3),
            Part::Capacitor(4, 0, 1e-9),
            follower(4, 5),
            Part::Capacitor(5, 6, 0.1e-6),
            Part::Resistor(6, 0, 100e3),
            Part::Resistor(7, 0, 100e3),
            // Half of it goes on.
            follower(6, 8),
            Part::Resistor(8, 7, 100e3),
            follower(7, 9),
            Part::Resistor(9, 10, 22e3),
            Part::Capacitor(10, 0, 4.7e-9),
            Part::Resistor(10, 11, 6.8e3),
            Part::Capacitor(11, 13, 1e-9),
            Part::Resistor(11, 12, 15e3),
            Part::Capacitor(12, 13, 1e-9),
            Part::Resistor(12, 20, 15e3),
            Part::Capacitor(20, 0, 470e-12),
            follower(20, 13),
            Part::Capacitor(13, 14, 0.47e-6),
            Part::Resistor(14, 15, 2.2e3),
            Part::Resistor(15, 0, 100e3),
            Part::Resistor(15, 16, 2.2e3),
            Part::Resistor(16, 0, 4.7e3),
            Part::Resistor(1, 17, 12e3),
            Part::Capacitor(17, 18, 0.47e-6),
            Part::Resistor(18, 0, 1.5e3),
            Part::Resistor(18, 19, 3.3e3),
            Part::Resistor(19, 0, 4.7e3),
        ]
    }

    /// The square wave of 440 Hz and 4 V that the drawing's voltages are for.
    #[test]
    fn voltages_are_those_on_the_drawing() {
        let input: Vec<f32> = (0..38_400)
            .map(|n| {
                if (n as f32 * 440.0 / FINE).fract() < 0.5 {
                    2.0
                } else {
                    -2.0
                }
            })
            .collect();
        let swing = |node: Node| {
            let y = Circuit::new(&schematic(), f64::from(FINE)).run(&input, node);
            let y = &y[19_200..];
            let high = y.iter().copied().fold(f32::MIN, f32::max);
            high - y.iter().copied().fold(f32::MAX, f32::min)
        };
        for (node, printed) in [(BEFORE, 4.0), (AFTER, 0.75), (WET, 0.35), (DRY, 0.24)] {
            let volts = swing(node);
            println!("{node}: {volts:.3} V for {printed}");
            // The last switch on the way out, which takes a little, is left out.
            assert!(
                (0.9..1.35).contains(&(volts / printed)),
                "{node}: {volts} V"
            );
        }
    }

    #[test]
    fn response_follows_the_schematic() {
        let gain = |node: Node, hz: f32| {
            let input = sine(hz, 0.05, FINE, 48_000);
            let output = Circuit::new(&schematic(), f64::from(FINE)).run(&input, node);
            db(tone_level(&output, hz, FINE) / 0.05)
        };
        for hz in [
            50.0, 110.0, 250.0, 600.0, 1_300.0, 2_600.0, 4_200.0, 6_500.0,
        ] {
            let mut fx = Cremona::new(RATE);
            let mut outputs = [Vec::new(), Vec::new()];
            for x in sine(hz, 1e-3, RATE, 48_000) {
                if fx.brigade.is_due() {
                    fx.brigade.set_delay(delay(3.0));
                }
                let frame = fx.frame([f64::from(x); 2]);
                for (all, y) in outputs.iter_mut().zip(frame) {
                    all.push(y[0] as f32);
                }
            }
            // The amplifier by its formula.
            let w = std::f64::consts::TAU * f64::from(hz);
            let boost = ((PREAMP[0] * w).hypot(1.0) / (PREAMP[1] * w).hypot(1.0)) as f32;
            for (y, node) in outputs.iter().zip([DRY, WET]) {
                let ours = db(tone_level(y, hz, RATE) / 1e-3 / boost);
                let real = gain(node, hz);
                println!("{hz} at {node}: {ours:.2} for {real:.2}");
                assert!(
                    (ours - real).abs() < 0.2,
                    "{hz} at {node}: {ours} for {real}"
                );
            }
        }
    }

    #[test]
    fn delays_are_those_of_the_printed_clock() {
        // 5 to 16 us for each of 256 cycles.
        assert!((delay(0.0) - 1.28e-3).abs() < 1e-6);
        assert!((delay(CONTROL) - 4.096e-3).abs() < 1e-6);
        let range = |settings: [f32; 4]| {
            let mut fx = Cremona::new(RATE);
            let mut seen = [f64::MAX, 0.0_f64];
            for n in 0..RATE as usize {
                fx.sweep(settings);
                if n > 6_000 {
                    let now = delay(fx.volts) * 1e3;
                    seen = [seen[0].min(now), seen[1].max(now)];
                }
            }
            seen
        };
        let [low, high] = range([0.41, 1.0, 5.0, 0.0]);
        println!("chorus {low} to {high} ms");
        assert!(low < 1.4 && high > 4.0, "{low} to {high}");
        let [low, high] = range([0.41, 1.0, 5.0, 1.0]);
        println!("vibrato {low} to {high} ms");
        assert!((0.7..1.1).contains(&(high - low)), "{low} to {high}");
        let [low, high] = range([0.41, 0.0, 5.0, 1.0]);
        println!("without depth {low} to {high} ms");
        assert!(high - low < 0.12, "{low} to {high}");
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
    fn chorus_is_dry_on_one_side_and_wet_on_the_other() {
        let input = chord(0.3, RATE).repeat(8);
        for (vibrato, apart) in [(0.0, true), (1.0, false)] {
            let mut fx = effect("cremona", RATE, &[("vibrato", vibrato)]);
            fx.reset();
            let (mut left, mut right) = (input.clone(), input.clone());
            fx.process(&mut left, &mut right);
            assert_eq!(left != right, apart);
            let sum: Vec<f32> = left
                .iter()
                .zip(&right)
                .map(|(l, r)| 0.5 * (l + r))
                .collect();
            let [l, r, mono] = [&left, &right, &sum].map(|x| loudness(x, RATE));
            let dry = loudness(&input, RATE);
            println!("{:.2} {:.2} mono {:.2}", l - dry, r - dry, mono - dry);
            assert!((l - r).abs() < 3.5, "{l} and {r}");
            assert!(mono - dry > -5.5, "{mono}");
            // Two sides that have nothing to do with each other add up to 3 dB less.
            // No octave may lose much more than that.
            for hz in [150.0, 300.0, 600.0, 1_200.0, 2_400.0] {
                let [l, r, mono] = [&left, &right, &sum].map(|x| octave(x, hz));
                let sides = 0.5 * (10.0_f32.powf(l / 10.0) + 10.0_f32.powf(r / 10.0));
                let loss = 10.0 * sides.log10() - mono;
                println!("{hz} Hz: {loss:.1} dB");
                assert!(loss < 6.0, "{loss} dB at {hz} Hz");
            }
        }
    }

    #[test]
    fn behaves_well() {
        let strum = chord(0.3, RATE).repeat(8);
        let mut fx = effect("cremona", RATE, &[]);
        let (mut left, mut right) = (strum.clone(), strum.clone());
        fx.process(&mut left, &mut right);
        let dry = loudness(&strum, RATE);
        let power = |x: &[f32]| 10.0_f32.powf((loudness(x, RATE) - dry) / 10.0);
        let change = 10.0 * (0.5 * (power(&left) + power(&right))).log10();
        println!("{change} dB");
        assert!(change.abs() < 0.5, "{change} dB");

        let silence = run(&mut *effect("cremona", RATE, &[]), &[0.0; 4800]);
        assert!(silence.iter().all(|x| x.abs() < 1e-7));

        let level = roughness_while_moving("cremona", 3e-3);
        println!("rough {level}");
        assert!(level < -60.0, "{level} dB");
    }

    #[test]
    fn sounds_the_same_at_every_rate_without_aliases() {
        let level = |rate: f32| {
            let input = sine(1_100.0, 0.1, rate, (2.0 * rate) as usize);
            loudness(&run(&mut *effect("cremona", rate, &[]), &input), rate)
        };
        let expected = level(48_000.0);
        for rate in [44_100.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0] {
            assert!((level(rate) - expected).abs() < 0.2, "{rate}");
        }
        for rate in [44_100.0, 48_000.0] {
            // Far into clipping.
            let mut fx = Cremona::new(rate);
            let mut outputs = [Vec::new(), Vec::new()];
            for x in sine(1318.5, VOLTS, rate, 60_000) {
                if fx.brigade.is_due() {
                    fx.brigade.set_delay(2e-3);
                }
                for (all, y) in outputs.iter_mut().zip(fx.frame([f64::from(x); 2])) {
                    all.push(y[0] as f32);
                }
            }
            for y in outputs {
                let level = alias_level(&y[8_000..], 1318.5, rate);
                println!("alias {level} at {rate}");
                assert!(level < -55.0, "{level} dB at {rate}");
            }
        }
    }

    #[test]
    #[ignore = "a measurement"]
    fn cost() {
        print_cost("cremona", &[]);
    }
}
