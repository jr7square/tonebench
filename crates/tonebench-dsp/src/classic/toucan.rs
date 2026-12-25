//! Envelope filter after the Musitronics Mu-Tron III of 1972.
//!
//! An amplifier drives a state-variable filter, whose two integrators get their
//! resistance from light-dependent resistors. The lamp that shines on them follows
//! how loud the amplifier's output is, so every note opens the filter, or closes it.
//!
//! Source: the schematic, parts list and notes of Aion FX's Lumitron, a copy of the
//! pedal (<https://aionfx.com/app/files/docs/lumitron_documentation.pdf>, version read
//! in December 2026). Its volume control is kept and its extra range left out. The
//! light-dependent resistors follow the VTL5C3 it recommends, of which the data sheet
//! gives 30k at 1 mA, a twentieth of the resistance for ten times the current, and
//! 2.5 ms to light up
//! (<https://www.qsl.net/wa1ion/vactrol/vactrol.pdf>, read in December 2026).
//!
//! Assumed: the trimmer that sets the lamp's current stands in its middle, 1.6 V over
//! each of the two lamps, op-amps that reach 1.5 V from the 9 V supplies, and an even
//! darkening, for which the data sheet only has a longest time. Both channels share
//! one lamp, driven by the louder one, so that the stereo image stands still.
//!
//! The filter is solved exactly for the trapezoidal rule in every step, clipping
//! included, because each op-amp only depends on those before it once one clips.

use std::array::from_fn;

use crate::control::Controls;
use crate::drive::{VOLTS, knob};
use crate::live::audio;
use crate::one_pole::OnePole;
use crate::oversample::{Frame, Oversampler, flush};
use crate::{Descriptor, Effect, Kind, ParamSpec, Taper};

const fn switch(id: &'static str, name: &'static str, default: f32) -> ParamSpec {
    ParamSpec {
        id,
        name,
        unit: "",
        min: 0.0,
        max: 1.0,
        default,
        taper: Taper::Linear,
    }
}

static PARAMS: [ParamSpec; 6] = [
    knob("gain", "Gain", 3.0),
    knob("peak", "Peak", 6.0),
    ParamSpec {
        id: "mode",
        name: "Mode",
        unit: "",
        // Low, band and high pass. Between them the outputs are mixed.
        min: 1.0,
        max: 3.0,
        default: 1.0,
        taper: Taper::Linear,
    },
    switch("range_high", "High Range", 0.0),
    switch("drive_down", "Drive Down", 0.0),
    knob("volume", "Volume", 6.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "toucan",
    name: "Toucan",
    kind: Kind::Wah,
    about: "A funky auto-wah that quacks with every note, further the harder you pick. Great \
            for clean rhythm playing and for bass.",
    inspired_by: Some("Musitronics Mu-Tron III (1972)"),
    params: &PARAMS,
    create: |rate| Box::new(Toucan::new(rate)),
};

/// How far the op-amps reach.
const RAIL: f64 = 7.5;
const SUPPLY: f64 = 9.0;

const INPUT_RESISTOR: f64 = 3.3e3;
const INPUT_CAPACITOR: f64 = 1e-6;
const GAIN_POT: f64 = 1e6;
const FEEDBACK: f64 = 120e3;

/// Into the filter, and from its band-pass output back to the same place.
const ENTRY: f64 = 4.7e3;
const DAMPING: f64 = 12e3;
/// The 150k of the original; the copy puts 390k across 250k for it.
const PEAK_POT: f64 = 150e3;
/// Across each light-dependent resistor.
const DARKEST: f64 = 220e3;
const HIGH_CAPACITOR: f64 = 1.8e-9;
const LOW_CAPACITOR: f64 = 1.8e-9 + 2.2e-9;

/// The rectifier's gain, more of it when it drives the filter down.
const RECTIFIER_UP: f64 = 1e6 / 22e3;
const RECTIFIER_DOWN: f64 = 1e6 / 22e3 + 1e6 / 12e3;
/// What the diode in its output takes away.
const DIODE: f64 = 0.6;
const HOLD: f64 = 4.7e-6;
const CHARGE: f64 = 330.0;
const DISCHARGE: f64 = 47e3;
/// The rectifier's feedback and the next op-amp, both at zero volts.
const LEAK: f64 = 1.0 / (1.0 / 1e6 + 1.0 / 120e3);
/// Where the envelope hangs from when it drives the filter down.
const HANG: f64 = 2.0 * SUPPLY * 120.0 / (180.0 + 120.0);
/// Sets the current through the lamps.
const LAMP_RESISTOR: f64 = 680.0 + 2.5e3;
const LAMPS: f64 = 2.0 * 1.6;
const LIGHT_SECONDS: f64 = 2.5e-3;
const DARK_SECONDS: f64 = 12e-3;

/// Conductance of a lit resistor for the lamp's current in amps.
fn lit(current: f64) -> f64 {
    // A twentieth of the resistance for ten times the current.
    const SLOPE: f64 = 1.301;
    (current / 1e-3).max(0.0).powf(SLOPE) / 30e3
}

/// Everything the controls set.
struct Setting {
    gain: f32,
    input: f32,
    damping: f32,
    capacitor: f32,
    down: f32,
    mix: [f32; 3],
    volume: f32,
}

fn setting(rate: f32, [gain, peak, mode, high, down, volume]: [f32; 6]) -> [f32; 9] {
    let audio = |knob: f32| audio(f64::from(knob));
    let source = INPUT_RESISTOR + GAIN_POT * audio(10.0 - gain);
    let corner = 1.0 / (std::f64::consts::TAU * source * INPUT_CAPACITOR);
    let damping = ENTRY / (ENTRY + DAMPING + PEAK_POT * audio(peak));
    let high = f64::from(high);
    // In nanofarads.
    let capacitor = 1e9 * (LOW_CAPACITOR + high * (HIGH_CAPACITOR - LOW_CAPACITOR));
    [
        (FEEDBACK / source) as f32,
        OnePole::coefficient(corner as f32, rate),
        damping as f32,
        capacitor as f32,
        down,
        (2.0 - mode).max(0.0),
        1.0 - (mode - 2.0).abs(),
        (mode - 2.0).max(0.0),
        audio(volume) as f32,
    ]
}

impl From<&[f32; 9]> for Setting {
    fn from(
        &[
            gain,
            input,
            damping,
            capacitor,
            down,
            low,
            band,
            high,
            volume,
        ]: &[f32; 9],
    ) -> Self {
        Self {
            gain,
            input,
            damping,
            capacitor,
            down,
            mix: [low, band, high],
            volume,
        }
    }
}

/// From the amplifier's output to the conductance of the lit resistors.
#[derive(Clone, Copy, Debug, Default)]
struct Envelope {
    /// Voltage of the capacitor that holds it.
    held: f64,
    lit: f64,
}

impl Envelope {
    #[inline]
    fn tick(&mut self, peak: f64, down: f64, seconds: f64) -> f64 {
        let gain = RECTIFIER_UP + down * (RECTIFIER_DOWN - RECTIFIER_UP);
        let top = (gain * peak).min(RAIL - DIODE);
        // Trapezoidal, with the charging path only while it leads upwards.
        let mut flow = SUPPLY / DISCHARGE;
        let mut path = 1.0 / DISCHARGE + 1.0 / LEAK;
        if top > self.held {
            flow -= top / CHARGE;
            path += 1.0 / CHARGE;
        }
        let half = 0.5 * seconds / HOLD;
        self.held = (self.held * (1.0 - half * path) - 2.0 * half * flow) / (1.0 + half * path);
        let foot = self.held + down * (HANG - 2.0 * self.held);
        let current = foot.clamp(0.0, RAIL - LAMPS) / LAMP_RESISTOR;
        let goal = lit(current);
        let time = if goal > self.lit {
            LIGHT_SECONDS
        } else {
            DARK_SECONDS
        };
        self.lit += (goal - self.lit) * seconds / time;
        self.lit
    }
}

/// The two integrators' states for one channel.
#[derive(Clone, Copy, Debug, Default)]
struct Filter([f64; 2]);

impl Filter {
    /// Low, band and high pass. `g` is half a step over the integrators' time.
    #[inline(always)]
    fn tick(&mut self, input: f64, g: f64, damping: f64) -> [f64; 3] {
        let [one, two] = self.0;
        let known = 2.0 * (1.0 - damping) * input + (2.0 * damping + g) * one - two;
        let high = (known / (1.0 + 2.0 * damping * g + g * g)).clamp(-RAIL, RAIL);
        let band = (one - g * high).clamp(-RAIL, RAIL);
        let low = (two - g * band).clamp(-RAIL, RAIL);
        self.0 = [settle(2.0 * band - one), settle(2.0 * low - two)];
        [low, band, high]
    }
}

/// An integrator at its limit keeps its charge; tiny ones go to zero.
#[inline(always)]
fn settle(state: f64) -> f64 {
    const TINY: f64 = 1e-18;
    (state.clamp(-RAIL, RAIL) + TINY) - TINY
}

/// Makes a strummed chord as loud as the bypassed signal by default.
const MAKEUP: f32 = 7.49;

struct Toucan {
    rate: f32,
    controls: Controls<6, 9>,
    input: OnePole,
    envelope: Envelope,
    oversampler: Oversampler,
    filters: [Filter; 2],
}

impl Toucan {
    fn new(rate: f32) -> Self {
        let mut toucan = Self {
            rate,
            controls: Controls::new(&PARAMS, rate, |p| setting(rate, p)),
            input: OnePole::default(),
            envelope: Envelope::default(),
            oversampler: Oversampler::new(rate),
            filters: Default::default(),
        };
        toucan.reset();
        toucan
    }

    /// The amplifier, which turns the signal around, up to where it clips.
    #[inline(always)]
    fn amplify(gain: f32, x: Frame) -> Frame {
        x.map(|x| (-gain * x).clamp(-RAIL as f32, RAIL as f32))
    }
}

impl Effect for Toucan {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        let rate = self.rate;
        self.controls.snap(|p| setting(rate, p));
        self.input = OnePole::default();
        self.oversampler.reset();
        self.filters = Default::default();
        self.envelope = Envelope::default();
        // Lets the lamp find its rest.
        let down = f64::from(Setting::from(self.controls.current()).down);
        for _ in 0..1000 {
            self.envelope.tick(0.0, down, 1e-3);
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let rate = self.rate;
        let seconds = 1.0 / f64::from(rate);
        let half = 0.5 * seconds / f64::from(self.oversampler.factor());
        for (l, r) in left.iter_mut().zip(right) {
            let now = Setting::from(self.controls.tick(|p| setting(rate, p)));
            let input = self.input.high(now.input, [*l * VOLTS, *r * VOLTS]);
            // The rectifier hears what the amplifier makes negative.
            let peak = Self::amplify(now.gain, input)
                .iter()
                .fold(0.0, |m, x| f32::max(m, -x));
            let lit = self
                .envelope
                .tick(f64::from(peak), f64::from(now.down), seconds);
            let g = half * (lit + 1.0 / DARKEST) / (f64::from(now.capacitor) * 1e-9);
            let damping = f64::from(now.damping);
            let filters = &mut self.filters;
            let output = self.oversampler.process(input, |x| {
                let x = Self::amplify(now.gain, x);
                from_fn(|i| {
                    let outputs = filters[i].tick(f64::from(x[i]), g, damping);
                    (0..3).map(|k| now.mix[k] * outputs[k] as f32).sum()
                })
            });
            [*l, *r] = output.map(|y| flush(y * now.volume * MAKEUP / VOLTS));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit::Circuit;
    use crate::measure::{
        alias_level, chord, db, effect, loudness, roughness_while_moving, run, sine, tone_level,
    };
    use crate::part::Part;

    const RATE: f32 = 48_000.0;

    /// Gain in dB of the model's filter, and of its schematic with resistors in place
    /// of the light-dependent ones, for the three outputs.
    fn filters(ohms: f64, peak: f32, high_range: f32, hz: f32) -> [[f32; 3]; 2] {
        const FINE: f32 = 384_000.0;
        let now = Setting::from(&setting(FINE, [5.0, peak, 1.0, high_range, 0.0, 5.0]));
        let farads = f64::from(now.capacitor) * 1e-9;
        let g = 0.5 / (f64::from(FINE) * ohms * farads);
        let tone = sine(hz, 1e-3, FINE, 76_800);
        let mut filter = Filter::default();
        let ours: Vec<[f64; 3]> = tone
            .iter()
            .map(|x| filter.tick(f64::from(*x), g, f64::from(now.damping)))
            .collect();

        let op_amp = |plus, minus, out| Part::OpAmp {
            plus,
            minus,
            out,
            bandwidth: 3e6,
            slew: 1.5e6,
            low: -RAIL,
            high: RAIL,
        };
        let damping = DAMPING + PEAK_POT * audio(f64::from(peak));
        let parts = [
            Part::Input(1),
            Part::Resistor(1, 2, ENTRY),
            Part::Resistor(2, 6, damping),
            op_amp(2, 3, 4),
            Part::Resistor(3, 4, 22e3),
            Part::Resistor(3, 8, 22e3),
            Part::Resistor(4, 5, ohms),
            Part::Capacitor(5, 6, farads),
            op_amp(0, 5, 6),
            Part::Resistor(6, 7, ohms),
            Part::Capacitor(7, 8, farads),
            op_amp(0, 7, 8),
        ];
        let mut circuit = Circuit::new(&parts, f64::from(FINE));
        let real: Vec<[f64; 3]> = tone
            .iter()
            .map(|x| {
                circuit.tick(f64::from(*x), 8);
                [8, 6, 4].map(|node| circuit.voltage(node))
            })
            .collect();
        [ours, real].map(|y| {
            from_fn(|k| {
                let one: Vec<f32> = y.iter().map(|y| y[k] as f32).collect();
                db(tone_level(&one, hz, FINE) / 1e-3)
            })
        })
    }

    #[test]
    fn the_filter_follows_the_schematic() {
        for (ohms, peak, high_range) in [(220e3, 6.0, 0.0), (40e3, 0.0, 0.0), (20e3, 6.0, 1.0)] {
            let farads = if high_range > 0.5 {
                HIGH_CAPACITOR
            } else {
                LOW_CAPACITOR
            };
            let corner = 1.0 / (std::f64::consts::TAU * ohms * farads);
            for ratio in [0.4, 1.0, 2.0] {
                let [ours, real] = filters(ohms, peak, high_range, (corner * ratio) as f32);
                for (ours, real) in ours.iter().zip(&real) {
                    let error = (ours - real).abs();
                    assert!(error < 0.6, "{ohms}, {ratio}: {ours} for {real} dB");
                }
            }
        }
    }

    /// Follows the rectifier and the capacitor behind it.
    #[test]
    fn the_envelope_follows_the_schematic() {
        const FINE: f32 = 192_000.0;
        for (down, volts) in [(0.0, 0.05), (0.0, 0.3), (1.0, 0.03)] {
            // The op-amp's input sees 22k, or 22k with 12k beside it.
            let source = 1e6 / (RECTIFIER_UP + down * (RECTIFIER_DOWN - RECTIFIER_UP));
            let diode = |from, to| Part::Diode {
                from,
                to,
                saturation: 2.52e-9,
                ideality: 1.752,
            };
            let parts = [
                Part::Input(1),
                Part::Resistor(1, 2, source),
                Part::OpAmp {
                    plus: 0,
                    minus: 2,
                    out: 3,
                    bandwidth: 3e6,
                    slew: 1.5e6,
                    low: -RAIL,
                    high: RAIL,
                },
                diode(2, 3),
                diode(3, 4),
                Part::Resistor(4, 2, 1e6),
                Part::Resistor(4, 5, CHARGE),
                Part::Capacitor(5, 0, HOLD),
                Part::Supply(6, -SUPPLY),
                Part::Resistor(5, 6, DISCHARGE),
                Part::Resistor(5, 0, 120e3),
            ];
            let mut circuit = Circuit::new(&parts, f64::from(FINE));
            let mut envelope = Envelope::default();
            let burst = |n: usize, rate: f32| {
                let t = n as f32 / rate;
                let on = if t < 0.1 { volts } else { 0.0 };
                f64::from(on * (std::f32::consts::TAU * 220.0 * t).sin())
            };
            let mut worst = 0.0_f64;
            for n in 0..48_000 * 3 / 10 {
                envelope.tick((-burst(n, RATE)).max(0.0), down, 1.0 / f64::from(RATE));
                let mut real = 0.0;
                for k in 0..4 {
                    real = circuit.tick(burst(4 * n + k, FINE), 5);
                }
                if n > 48 * 20 {
                    worst = worst.max((envelope.held - real).abs());
                }
            }
            assert!(worst < 0.06, "{down}, {volts}: {worst} V");
        }
    }

    /// 30k at 1 mA, a twentieth of the resistance at 5 mA of that at 0.5 mA.
    #[test]
    fn the_resistors_light_up_like_the_data_sheet_says() {
        assert!((1.0 / lit(1e-3) - 30e3).abs() < 1.0);
        assert!((lit(5e-3) / lit(0.5e-3) - 20.0).abs() < 0.1);
    }

    /// The level at the end of a note of a high harmonic, against its beginning.
    #[test]
    fn notes_open_the_filter_or_close_it() {
        let brightness = |down: f32, volts: f32| {
            let settings = [("drive_down", down), ("peak", 3.0)];
            let mut fx = effect("toucan", RATE, &settings);
            let mix = |n: usize| {
                let low = sine(110.0, volts, RATE, n);
                let high = sine(1760.0, volts * 0.05, RATE, n);
                low.iter()
                    .zip(&high)
                    .map(|(a, b)| a + b)
                    .collect::<Vec<_>>()
            };
            let output = run(&mut *fx, &mix(24_000));
            db(tone_level(&output, 1760.0, RATE) / tone_level(&output, 110.0, RATE))
        };
        assert!(brightness(0.0, 0.2) > brightness(0.0, 0.002) + 20.0);
        assert!(brightness(1.0, 0.2) < brightness(1.0, 0.002) - 20.0);
    }

    #[test]
    fn is_as_loud_as_the_input_by_default() {
        let input = chord(0.3, RATE);
        let output = run(&mut *effect("toucan", RATE, &[]), &input);
        let change = loudness(&output, RATE) - loudness(&input, RATE);
        assert!(change.abs() < 0.5, "{change} dB");
    }

    #[test]
    fn is_quiet_and_smooth() {
        for down in [0.0, 1.0] {
            let mut fx = effect("toucan", RATE, &[("drive_down", down)]);
            let silence = run(&mut *fx, &[0.0; 4800]);
            assert!(silence.iter().all(|x| *x == 0.0));
        }
        let level = roughness_while_moving("toucan", 3e-4);
        assert!(level < -70.0, "{level} dB");
    }

    /// Full scale with everything turned up, so that every op-amp clips.
    #[test]
    fn aliases_are_60_db_below_the_note() {
        for rate in [44_100.0, 48_000.0] {
            for mode in [1.0, 2.0, 3.0] {
                let settings = [("gain", 10.0), ("peak", 10.0), ("mode", mode)];
                let output = run(
                    &mut *effect("toucan", rate, &settings),
                    &sine(1318.5, 1.0, rate, 40_000),
                );
                let level = alias_level(&output, 1318.5, rate);
                assert!(level < -60.0, "{mode}: {level} dB at {rate}");
            }
        }
    }

    #[test]
    fn sounds_the_same_at_every_rate() {
        let level = |rate: f32| {
            let tone = sine(440.0, 0.1, rate, (rate * 0.5) as usize);
            let output = run(&mut *effect("toucan", rate, &[]), &tone);
            db(tone_level(&output, 440.0, rate))
        };
        let expected = level(48_000.0);
        for rate in [44_100.0, 96_000.0, 192_000.0] {
            assert!((level(rate) - expected).abs() < 0.2, "{rate}");
        }
    }

    #[test]
    #[ignore = "a measurement"]
    fn cost() {
        crate::classic::testing::print_cost("toucan", &[]);
    }
}
