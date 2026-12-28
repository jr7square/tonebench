//! Tremolo by a neon lamp and a photocell after the "vibrato" channel of
//! Fender's amplifiers of 1963, the AB763 circuit.
//!
//! From Fender's schematic of the Twin Reverb (thetubestore.com/lib/thetubestore/
//! schematics/Fender/Fender-Twin-Reverb-AB763-Schematic.pdf, read in December
//! 2026). A triode with three capacitors in its feedback oscillates and drives a
//! second triode, which lights the neon lamp for a quarter to a third of each turn.
//! The photocell beside the lamp shunts the signal through the Intensity control, so
//! the sound is loud most of the time and dips shortly. The coupling capacitor in
//! front of it sees a changing load, so the dips are also a little thinner.
//!
//! Rate and light come from solving that circuit with Koren's equations for the
//! 12AX7 (normankoren.com/Audio/Tubemodspice_article.html, read in December 2026);
//! a test repeats it. Its plate and cathode voltages lie within the 20 % the drawing
//! allows, but for the lamp driver's cathode, which moves with the speed.
//!
//! Fender's drawing says nothing about the photocell. An owner measured 14k with the
//! lamp lit, an open circuit in the dark and readings between 17k and 84k at work
//! (music-electronics-forum.com, "Ampeg Jet J-12 tremolo problem", read in December
//! 2026). It loses its charge carriers in pairs, the law for such cells, at the speed
//! that makes 100k in 80 ms as Silonex says of the NSL-32SR2 (qsl.net/wa1ion/vactrol/
//! vactrol.pdf, read in December 2026). That data sheet has it light up in 5 ms, and
//! by the same law a cell does so if it goes down to 8k. This one does, rather than to
//! the 14k of the one that was measured: the original pulses behind its preamp, and a
//! pedal in front of an amplifier needs all the depth it can have.
//!
//! Assumed: that the resistance is that at about 1 mA, that the lamp strikes at 85 V
//! and holds 60 V, and controls with a usual reverse logarithmic taper, 10 % in the
//! middle. Left out: the tubes' distortion, the rest of the amplifier, and the ticking of the
//! lamp that Fender's 10M resistor is there to prevent. Left and right share the lamp.

use std::f64::consts::PI;

use super::audio_taper;
use crate::control::Controls;
use crate::drive::knob;
use crate::lfo::Lfo;
use crate::{Descriptor, Effect, Kind, ParamSpec};

static PARAMS: [ParamSpec; 2] = [
    knob("speed", "Speed", 3.5),
    knob("intensity", "Intensity", 9.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "firefly",
    name: "Firefly",
    kind: Kind::Tremolo,
    about: "A small lamp blinks beside a photocell and the volume pulses with it. The warm, \
            uneven throb of old American tube amplifiers.",
    inspired_by: Some("Fender Twin Reverb tremolo (1963)"),
    params: &PARAMS,
    create: |rate| Box::new(Firefly::new(rate)),
};

/// Frames between calculations of lamp and photocell.
const INTERVAL: u32 = 16;
/// Speed in hertz, the share of a turn for which the lamp is lit, and its highest current
/// in milliamperes, at every second mark of the Speed control.
const LAMP: [[f64; 3]; 6] = [
    [3.69, 0.196, 1.72],
    [4.69, 0.212, 1.61],
    [6.19, 0.232, 1.35],
    [7.99, 0.252, 1.05],
    [9.74, 0.265, 0.82],
    [11.08, 0.274, 0.68],
];

/// Where the Speed control of the Firefly has to be for a number of pulses per second.
/// Nothing if it cannot go that slow or fast.
#[must_use]
pub fn firefly_speed(hertz: f32) -> Option<f32> {
    let hertz = f64::from(hertz);
    let (index, pair) = (LAMP.windows(2).enumerate())
        .find(|(_, pair)| (pair[0][0]..=pair[1][0]).contains(&hertz))?;
    let part = (hertz - pair[0][0]) / (pair[1][0] - pair[0][0]);
    Some((2.0 * (index as f64 + part)) as f32)
}

/// Siemens at 1 mA and in the dark.
const LIT: f64 = 1.0 / 8e3;
const DARK: f64 = 1e-7;
/// Ohms per second by which the resistance rises in the dark.
const FADE: f64 = 100e3 / 80e-3;

/// The tube in front: 100k at its plate beside 47k of its own.
const SOURCE: f64 = 32e3;
const COUPLING: f64 = 0.1e-6;
const TRACK: f64 = 50e3;
/// Two mixing resistors and the plate of the other channel.
const LOAD: f64 = 440e3 + SOURCE;
const MAKEUP: f64 = 2.27;

/// The photocell's conductance.
#[derive(Clone, Copy, Debug)]
struct Cell(f64);

impl Cell {
    fn tick(&mut self, milliamperes: f64, seconds: f64) {
        // dg/dt = FADE (goal^2 - g^2), solved for a constant goal.
        let goal = (LIT * milliamperes.sqrt()).max(DARK);
        let share = (FADE * goal * seconds).tanh();
        self.0 = goal * (self.0 + goal * share) / (goal + self.0 * share);
    }
}

/// Hertz, and the lamp's current at a position in the turn.
fn lamp(speed: f64, position: f64) -> [f64; 2] {
    let place = (speed / 2.0).clamp(0.0, 5.0);
    let index = (place as usize).min(4);
    let part = place - index as f64;
    let [hz, lit, peak] =
        std::array::from_fn(|i| LAMP[index][i] + (LAMP[index + 1][i] - LAMP[index][i]) * part);
    let edge = (PI * lit).cos();
    let wave = -(2.0 * PI * position).cos();
    [hz, peak * ((wave - edge) / (1.0 - edge)).max(0.0)]
}

/// What the Intensity control and the cell at its wiper load the tube with.
fn load(wiper: f64, cell: f64) -> f64 {
    let lower = 1.0 / (cell + 1.0 / (TRACK * wiper).max(1.0));
    let track = TRACK * (1.0 - wiper) + lower;
    track * LOAD / (track + LOAD)
}

struct Firefly {
    seconds: f64,
    controls: Controls<2, 2>,
    lfo: Lfo,
    cell: Cell,
    until_update: u32,
    load: f64,
    step: f64,
    /// Volts per ampere that the capacitor gains in half a frame.
    half: f64,
    charge: [f64; 2],
}

fn map([speed, intensity]: [f32; 2]) -> [f32; 2] {
    [speed, 1.0 - audio_taper(10.0 - intensity)]
}

impl Firefly {
    fn new(rate: f32) -> Self {
        let mut fx = Self {
            seconds: f64::from(INTERVAL) / f64::from(rate),
            controls: Controls::new(&PARAMS, rate, map),
            lfo: Lfo::default(),
            cell: Cell(DARK),
            until_update: 0,
            load: 0.0,
            step: 0.0,
            half: 0.5 / (f64::from(rate) * COUPLING),
            charge: [0.0; 2],
        };
        fx.reset();
        fx
    }
}

impl Effect for Firefly {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap(map);
        self.lfo = Lfo::default();
        self.cell = Cell(1.0 / 200e3);
        self.until_update = 0;
        let &[_, wiper] = self.controls.tick(map);
        self.load = load(f64::from(wiper), self.cell.0);
        self.step = 0.0;
        self.charge = [0.0; 2];
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            let &[speed, wiper] = self.controls.tick(map);
            if self.until_update == 0 {
                self.until_update = INTERVAL;
                let [hz, light] = lamp(speed.into(), self.lfo.position());
                self.lfo.tick(hz as f32, (1.0 / self.seconds) as f32);
                self.cell.tick(light, self.seconds);
                let goal = load(f64::from(wiper), self.cell.0);
                self.step = (goal - self.load) / f64::from(INTERVAL);
            }
            self.until_update -= 1;
            self.load += self.step;
            let whole = 1.0 / (SOURCE + self.load + self.half);
            for (x, charge) in [l, r].into_iter().zip(&mut self.charge) {
                let current = (f64::from(*x) - *charge) * whole;
                *charge += 2.0 * self.half * current;
                // Far below hearing, and before numbers become slow.
                *charge = (*charge + 1e-12) - 1e-12;
                *x = (current * self.load * MAKEUP) as f32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classic::testing::print_cost;
    use crate::measure::{
        chord, db, effect, loudness, roughness_while_moving, run, sine, tone_level,
    };

    const RATE: f32 = 48_000.0;

    /// Plate current of a 12AX7 in Koren's equations.
    fn plate(grid: f64, volts: f64) -> f64 {
        if volts <= 0.0 {
            return 0.0;
        }
        let inner = 600.0 * (0.01 + grid / (300.0 + volts * volts).sqrt());
        2.0 * (volts / 600.0 * inner.min(300.0).exp().ln_1p()).powf(1.4) / 1060.0
    }

    /// The seven unknown voltages: plate, behind the first and second capacitor,
    /// grid and cathode of the oscillator, and cathode and plate of the lamp's driver.
    type Volts = [f64; 7];

    struct Oscillator {
        speed: f64,
        volts: Volts,
        held: [f64; 5],
        lit: bool,
    }

    impl Oscillator {
        const STEP: f64 = 2e-4;
        const SUPPLY: f64 = 458.0;

        fn held([p, x, y, g, k, k2, _]: Volts) -> [f64; 5] {
            [p - x, x - y, y - g, k, k2]
        }

        fn neon(&self, plate: f64) -> f64 {
            if self.lit {
                ((Self::SUPPLY - plate - 60.0) / 101e3).max(0.0)
            } else {
                0.0
            }
        }

        /// Currents that should add up to nothing at every node.
        fn errors(&self, volts: Volts) -> Volts {
            let [p, x, y, g, k, k2, p2] = volts;
            let now = Self::held(volts);
            let through = |i: usize, farads: f64| farads / Self::STEP * (now[i] - self.held[i]);
            let [a, b, c] = [
                through(0, 0.02e-6),
                through(1, 0.01e-6),
                through(2, 0.01e-6),
            ];
            let (one, two) = (plate(g - k, p - k), plate(y - k2, p2 - k2));
            let grid = |volts: f64| volts.max(0.0) / 2700.0;
            [
                (Self::SUPPLY - p) / 220e3 - one - a,
                a - x / self.speed - b,
                b - y / 1e6 - c - grid(y - k2),
                c - g / 1e6 - grid(g - k),
                one + grid(g - k) - k / 2700.0 - through(3, 25e-6),
                two + grid(y - k2) - k2 / 100e3 - through(4, 25e-6),
                (Self::SUPPLY - p2) / 10e6 + self.neon(p2) - two,
            ]
        }

        fn tick(&mut self) {
            for _ in 0..40 {
                let errors = self.errors(self.volts);
                if errors.iter().all(|x| x.abs() < 1e-10) {
                    break;
                }
                let mut rows = [[0.0; 8]; 7];
                for j in 0..7 {
                    let mut moved = self.volts;
                    moved[j] += 1e-4;
                    let moved = self.errors(moved);
                    for i in 0..7 {
                        rows[i][j] = (moved[i] - errors[i]) / 1e-4;
                        rows[i][7] = -errors[i];
                    }
                }
                for c in 0..7 {
                    let best =
                        (c..7).max_by(|a, b| rows[*a][c].abs().total_cmp(&rows[*b][c].abs()));
                    rows.swap(c, best.unwrap());
                    for r in (0..7).filter(|r| *r != c) {
                        let share = rows[r][c] / rows[c][c];
                        for k in c..8 {
                            rows[r][k] -= share * rows[c][k];
                        }
                    }
                }
                let change: Volts = std::array::from_fn(|i| rows[i][7] / rows[i][i]);
                let most = change.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
                for (volts, change) in self.volts.iter_mut().zip(change) {
                    *volts += change * (30.0 / most.max(1e-9)).min(1.0);
                }
            }
            self.held = Self::held(self.volts);
            let across = Self::SUPPLY - self.volts[6];
            self.lit = if self.lit {
                across > 61.0
            } else {
                across > 85.0
            };
        }
    }

    #[test]
    fn the_speed_for_a_tempo_is_the_one_that_is_played() {
        for hertz in [3.69, 4.0, 5.5, 7.99, 9.0, 11.08] {
            let speed = firefly_speed(hertz).unwrap();
            let [played, _] = lamp(speed.into(), 0.0);
            assert!(
                (played - f64::from(hertz)).abs() < 1e-4,
                "{hertz}: {played}"
            );
        }
        assert_eq!((firefly_speed(3.6), firefly_speed(11.2)), (None, None));
    }

    /// Lowest and highest resistance.
    fn range(cells: &[f64]) -> [f64; 2] {
        let most = cells.iter().fold(0.0_f64, |a, b| a.max(*b));
        let least = cells.iter().fold(1.0_f64, |a, b| a.min(*b));
        [1.0 / most, 1.0 / least]
    }

    #[test]
    fn lamp_follows_the_schematic() {
        for speed in [0.0, 5.0, 10.0] {
            let pot = 3e6 * (81.0_f64.powf(1.0 - speed / 10.0) - 1.0) / 80.0;
            let volts = [300.0, 0.0, 1.0, 0.0, 2.0, 17.0, 380.0];
            let mut circuit = Oscillator {
                speed: 100e3 + pot,
                volts,
                held: [300.0, 0.0, 0.0, 2.0, 17.0],
                lit: false,
            };
            let mut cell = Cell(DARK);
            let (mut cells, mut rises, mut sum, mut before) = (vec![], vec![], [0.0; 7], false);
            for i in 0..25_000 {
                circuit.tick();
                cell.tick(circuit.neon(circuit.volts[6]) * 1e3, Oscillator::STEP);
                if i >= 10_000 {
                    if circuit.lit && !before {
                        rises.push(i);
                    }
                    cells.push(cell.0);
                    for (sum, volts) in sum.iter_mut().zip(circuit.volts) {
                        *sum += volts / 15_000.0;
                    }
                }
                before = circuit.lit;
            }
            let turns = (rises.len() - 1) as f64;
            let real_hz = turns / ((rises[rises.len() - 1] - rises[0]) as f64 * Oscillator::STEP);

            let (mut cell, mut position, mut ours) = (Cell(DARK), 0.0, vec![]);
            let mut hz = 0.0;
            for i in 0..25_000 {
                let light;
                [hz, light] = lamp(speed, position);
                position = (position + hz * Oscillator::STEP).fract();
                cell.tick(light, Oscillator::STEP);
                if i >= 10_000 {
                    ours.push(cell.0);
                }
            }
            let (ours, real) = (range(&ours), range(&cells));
            println!("speed {speed}: {hz:.2} for {real_hz:.2} Hz, {ours:.0?} for {real:.0?} ohms");
            println!("mean volts {sum:.1?}");
            assert!((hz / real_hz - 1.0).abs() < 0.04, "{hz} for {real_hz} Hz");
            for (ours, real) in ours.iter().zip(real) {
                assert!((ours / real - 1.0).abs() < 0.10, "{ours} for {real} ohms");
            }
            // Printed: 300 and 380 V at the plates, 2 V at the first cathode.
            for (index, volts) in [(0, 300.0), (6, 380.0), (4, 2.0)] {
                assert!(
                    (sum[index] / volts - 1.0).abs() < 0.2,
                    "{} for {volts} V",
                    sum[index]
                );
            }
        }
    }

    #[test]
    fn photocell_is_as_quick_as_published() {
        // Dark from a bright light: 100k after 80 ms.
        let mut cell = Cell(1.0 / 40.0);
        for _ in 0..80 {
            cell.tick(0.0, 1e-3);
        }
        assert!((1e5 * cell.0 - 1.0).abs() < 0.02, "{}", 1.0 / cell.0);
        // Lit: 63 % of the conductance after about 5 ms.
        let mut cell = Cell(DARK);
        let mut steps = 0;
        while cell.0 < 0.63 * LIT {
            cell.tick(1.0, 1e-4);
            steps += 1;
        }
        assert!((40..60).contains(&steps), "{steps}");
        // Any size of step gives the same.
        let [mut one, mut many] = [Cell(1e-5); 2];
        one.tick(0.7, 0.01);
        (0..100).for_each(|_| many.tick(0.7, 1e-4));
        assert!((one.0 / many.0 - 1.0).abs() < 1e-9);
    }

    /// Level of a tone in short pieces, loudest and quietest, in decibels.
    fn swing(hz: f32, rate: f32, intensity: f32) -> [f32; 2] {
        let tone = sine(hz, 0.1, rate, (2.0 * rate) as usize);
        let set = [("speed", 2.0), ("intensity", intensity)];
        let output = run(&mut *effect("firefly", rate, &set), &tone);
        let levels: Vec<f32> = output[rate as usize..]
            .chunks_exact((rate / 100.0) as usize)
            .map(|x| db(tone_level(x, hz, rate)))
            .collect();
        [
            levels.iter().copied().fold(f32::MIN, f32::max),
            levels.iter().copied().fold(f32::MAX, f32::min),
        ]
    }

    #[test]
    fn dips_as_the_divider_says_at_every_rate() {
        let share = |ohms: f64| {
            let load = load(1.0, 1.0 / ohms);
            db((load / (load + SOURCE)) as f32)
        };
        let deepest = share(6.6e3) - share(200e3);
        for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            let [loud, quiet] = swing(1_000.0, rate, 10.0);
            println!("{rate}: {loud:.2} to {quiet:.2} dB, {deepest:.2} dB");
            assert!(
                (quiet - loud - deepest).abs() < 0.7,
                "{loud} {quiet} {deepest}"
            );
        }
        let [loud, quiet] = swing(1_000.0, RATE, 0.0);
        assert!(loud - quiet < 0.05, "{loud} {quiet}");
        // The capacitor takes more of the bass in the dips.
        let [low, high] = [100.0, 1_000.0].map(|hz| swing(hz, RATE, 10.0));
        let thinner = (low[0] - low[1]) - (high[0] - high[1]);
        println!("bass dips {thinner:.2} dB deeper");
        assert!((0.1..1.0).contains(&thinner), "{thinner}");
    }

    #[test]
    fn behaves_well() {
        let strum = chord(0.3, RATE).repeat(8);
        let output = run(&mut *effect("firefly", RATE, &[]), &strum);
        let change = loudness(&output, RATE) - loudness(&strum, RATE);
        println!("{change:.2} dB");
        assert!(change.abs() < 0.5, "{change} dB");

        let silence = run(&mut *effect("firefly", RATE, &[]), &[0.0; 4800]);
        assert!(silence.iter().all(|x| x.abs() < 1e-7));

        let level = roughness_while_moving("firefly", 3e-3);
        println!("roughness {level:.1} dB");
        assert!(level < -80.0, "{level} dB");

        // One lamp for both sides, so a centred sound stays centred.
        let mut left = strum;
        let mut right = left.clone();
        effect("firefly", RATE, &[]).process(&mut left, &mut right);
        assert!(left == right);
    }

    #[test]
    #[ignore = "a measurement"]
    fn cost() {
        print_cost("firefly", &[]);
    }
}
