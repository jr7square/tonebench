//! Tape echo with three heads and a spring reverb, after the Roland RE-201 Space
//! Echo of 1974.
//!
//! What is known about it and used here, all read in December 2026:
//! - J. Downing and C. Terjesen, "Real-Time Digital Modeling of the Roland Space
//!   Echo" (hajim.rochester.edu/ece/sites/zduan/teaching/ece472/projects/2016/
//!   Downing_Terjesen_paper.pdf), measured one: a new speed is reached with a time
//!   constant of 1.89 s when the delay gets longer and 1.07 s when it gets shorter,
//!   the speed drifts below 1 Hz, tape saturates like the error function, and Bass
//!   and Treble meet at 750 Hz.
//! - The heads' delays, 69 to 177, 131 to 337 and 189 to 489 ms, as a user quotes
//!   them in kvraudio.com/forum/viewtopic.php?p=6803813.
//! - Which heads the modes combine, from the guide of Roland's own successor,
//!   static.roland.com/assets/media/pdf/RE-202_startup_guide_eng01_W.pdf.
//!
//! Repeat Rate shows the delay of the last head, so that it can follow the tempo.
//! Mode fades from one combination to the next, where the original has a switch:
//! 1 to 3 are single heads, 4 is 1 and 2, 5 is 2 and 3, 6 is 1 and 3, and 7 is all.
//!
//! Assumed, because no figures were found: the size of drift, wow and flutter, the
//! loss of treble on the tape, 12 dB for the tone controls, and that the springs are
//! those of `springs.rs`. Left out: tape noise, the preamp, and the bias.

use super::analog::Analog;
use super::compander::Bend;
use super::medium::{Flutter, Head, Medium, magnetise};
use super::springs::Springs;
use super::time;
use crate::control::Controls;
use crate::drive::{VOLTS, knob};
use crate::one_pole::OnePole;
use crate::oversample::Frame;
use crate::{Descriptor, Effect, Kind, ParamSpec, Taper};

/// Delay of the last head.
const RANGE: [f32; 2] = [189.0, 489.0];
/// Where the others sit on the way to it.
const HEADS: [f32; 3] = [69.0 / 189.0, 131.0 / 189.0, 1.0];
/// Seconds for the motor to follow, when the delay gets longer and shorter.
const INERTIA: [f32; 2] = [1.89, 1.07];

static PARAMS: [ParamSpec; 7] = [
    ParamSpec {
        id: "mode",
        name: "Mode",
        unit: "",
        min: 1.0,
        max: 7.0,
        default: 5.0,
        taper: Taper::Linear,
    },
    time("Repeat Rate", [RANGE[0], 420.0, RANGE[1]]),
    knob("intensity", "Intensity", 6.0),
    knob("echo", "Echo Volume", 2.0),
    knob("bass", "Bass", 5.0),
    knob("treble", "Treble", 5.0),
    knob("reverb", "Reverb Volume", 1.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "parabola",
    name: "Parabola",
    kind: Kind::Delay,
    about: "Three tape heads in seven combinations, from slapback to galloping patterns, with a \
            spring reverb beside them. Turn Repeat Rate and the motor takes its time.",
    inspired_by: Some("Roland RE-201 Space Echo (1974)"),
    params: &PARAMS,
    create: |rate| Box::new(Parabola::new(rate)),
};

const MODES: [[f32; 3]; 7] = [
    [1.0, 0.0, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, 0.0, 1.0],
    [1.0, 1.0, 0.0],
    [0.0, 1.0, 1.0],
    [1.0, 0.0, 1.0],
    [1.0, 1.0, 1.0],
];

const DRIFT: f32 = 0.0012;
/// The capstan and the pinch wheel.
const WHEELS: [(f32, f32); 2] = [(1.8, 0.0006), (14.0, 0.0004)];
const PIVOT_HZ: f32 = 750.0;
/// The loop's gain for a single head with Intensity all the way up. Several share it,
/// so that echoes only build up by themselves in the last part of the knob in any mode.
const LOOP: f32 = 1.1;
/// Volts that almost saturate the tape.
const TAPE: f32 = 0.9;
/// The tank is driven gently and made loud again.
const TANK: [f32; 2] = [2.0, 0.2];

/// Of everything, so that the pedal's default is as loud as none.
const TRIM: f32 = 0.77;

/// Gain at the end of a tone control, 12 dB either way.
fn tone(knob: f32) -> f32 {
    10.0_f32.powf((knob - 5.0) / 5.0 * 12.0 / 20.0)
}

fn coefficients(p: [f32; 7]) -> [f32; 8] {
    let [mode, _, intensity, echo, bass, treble, reverb] = p;
    let before = ((mode - 1.0) as usize).min(5);
    let share = mode - 1.0 - before as f32;
    let heads: [f32; 3] =
        std::array::from_fn(|i| MODES[before][i] * (1.0 - share) + MODES[before + 1][i] * share);
    let sum: f32 = heads.iter().sum();
    [
        heads[0],
        heads[1],
        heads[2],
        LOOP * intensity / 10.0 / sum.max(1.0),
        echo / 5.0,
        tone(bass),
        tone(treble),
        reverb / 5.0,
    ]
}

struct Parabola {
    controls: Controls<7, 8>,
    rate: f32,
    /// Delay of the last head in milliseconds, wanted and reached.
    delay: [f32; 2],
    inertia: [f32; 2],
    magnet: Bend,
    tape: Medium,
    heads: [Head; 3],
    flutter: Flutter,
    playback: [Analog; 3],
    pivot: (f32, OnePole),
    drive: Bend,
    springs: Springs,
    tank: Analog,
}

impl Parabola {
    fn new(rate: f32) -> Self {
        let longest = RANGE[1] * rate / 1000.0 * 1.05;
        let default = PARAMS[1].default;
        Self {
            controls: Controls::new(&PARAMS, rate, coefficients),
            rate,
            delay: [default; 2],
            inertia: INERTIA.map(|seconds| 1.0 / (seconds * rate)),
            magnet: Bend::new(rate, 24.0, |x| {
                f64::from(TAPE) * magnetise(x / f64::from(TAPE))
            }),
            tape: Medium::new(longest),
            heads: [Head::default(); 3],
            flutter: Flutter::new(rate, DRIFT, WHEELS),
            playback: [
                Analog::high_pass(80.0, rate),
                Analog::low_pass(4000.0, rate),
                Analog::resonant(6500.0, 0.7, rate),
            ],
            pivot: (OnePole::coefficient(PIVOT_HZ, rate), OnePole::default()),
            drive: Bend::new(rate, 40.0, |x| x / (1.0 + x * x).sqrt()),
            springs: Springs::new(rate),
            tank: Analog::high_pass(900.0, rate),
        }
    }

    #[inline]
    fn frame(&mut self, input: Frame, values: [f32; 8]) -> Frame {
        let [first, second, third, intensity, echo, bass, treble, reverb] = values;
        let [wanted, delay] = &mut self.delay;
        let inertia = self.inertia[usize::from(*wanted < *delay)];
        *delay += inertia * (*wanted - *delay);
        let speed = 1000.0 / (*delay * self.rate) * (1.0 + self.flutter.tick());
        self.tape.advance(speed);

        let mut wet = [0.0; 2];
        for ((head, place), gain) in self.heads.iter_mut().zip(HEADS).zip([first, second, third]) {
            let out = self.tape.read(head, place);
            wet = std::array::from_fn(|i| wet[i] + gain * out[i]);
        }
        for filter in &mut self.playback {
            wet = filter.tick(wet);
        }
        let sum = std::array::from_fn(|i| input[i] + intensity * wet[i]);
        self.tape.write(0.0, self.magnet.tick(sum));

        let low = self.pivot.1.low(self.pivot.0, wet);
        let into = self.tank.tick(input).map(|x| x * TANK[0]);
        let splash = self.springs.tick(self.drive.tick(into));
        std::array::from_fn(|i| {
            let toned = bass * low[i] + treble * (wet[i] - low[i]);
            TRIM * (input[i] + echo * toned + TANK[1] * reverb * splash[i])
        })
    }
}

impl Effect for Parabola {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
        if index == 1 {
            self.delay[0] = value.clamp(RANGE[0], RANGE[1]);
        }
    }

    fn reset(&mut self) {
        self.controls.snap(coefficients);
        self.delay[1] = self.delay[0];
        self.tape.clear();
        self.heads = [Head::default(); 3];
        self.flutter.reset();
        self.magnet.reset();
        self.drive.reset();
        self.springs.reset();
        self.tank.reset();
        self.pivot.1 = OnePole::default();
        self.playback.iter_mut().for_each(Analog::reset);
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            let values = *self.controls.tick(coefficients);
            [*l, *r] = self
                .frame([*l * VOLTS, *r * VOLTS], values)
                .map(|y| y / VOLTS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{HEADS, MODES, coefficients};
    use crate::classic::checks::{echo_response, echo_times};
    use crate::find_effect;
    use crate::measure::{db, effect, run, sine, tone_level};

    const RATE: f32 = 48_000.0;

    #[test]
    fn heads_play_where_they_sit() {
        for rate in [44_100.0, 96_000.0] {
            for ms in [189.0, 489.0] {
                for (mode, place) in [(1.0, HEADS[0]), (2.0, HEADS[1]), (3.0, HEADS[2])] {
                    let settings = [
                        ("time", ms),
                        ("mode", mode),
                        ("intensity", 6.0),
                        ("reverb", 0.0),
                    ];
                    let delay = ms * place;
                    for (n, late) in echo_times("parabola", rate, &settings, delay, 2) {
                        let most = (0.8 + 0.004 * delay) * n as f32;
                        assert!(late.abs() < most, "{mode}, {delay} ms: {late}");
                    }
                }
            }
        }
    }

    #[test]
    fn modes_combine_heads_as_in_the_guide() {
        for (i, heads) in MODES.iter().enumerate() {
            let mut values = [5.0; 7];
            values[0] = i as f32 + 1.0;
            assert_eq!(coefficients(values)[..3], heads[..]);
        }
    }

    /// Pitch while the motor speeds up or slows down, against the measured constants.
    #[test]
    fn the_motor_takes_its_time() {
        let index = find_effect("parabola")
            .unwrap()
            .params
            .iter()
            .position(|p| p.id == "time")
            .unwrap();
        for (from, to, seconds) in [(200.0, 400.0, 1.89), (400.0, 200.0, 1.07)] {
            let settings = [
                ("time", from),
                ("mode", 3.0),
                ("intensity", 0.0),
                ("reverb", 0.0),
            ];
            let mut fx = effect("parabola", RATE, &settings);
            let mut clicks = vec![0.0; 48_000 * 5];
            for n in (0..clicks.len()).step_by(24_000) {
                clicks[n] = 0.5;
            }
            fx.set_param(index, to);
            let output = run(&mut *fx, &clicks);
            // The echo of the click at 2 s: tape that has moved by one since.
            let window = &output[2 * 48_000 + 4000..2 * 48_000 + 23_000];
            let at = (0..window.len())
                .max_by(|a, b| window[*a].abs().total_cmp(&window[*b].abs()))
                .unwrap();
            let found = (at + 4000) as f32 / RATE;
            let mut moved = 0.0;
            let mut t = 2.0_f32;
            while moved < 1.0 {
                moved += 1e-4 * 1000.0 / (to + (from - to) * (-t / seconds).exp());
                t += 1e-4;
            }
            println!("{found:.4} s, {:.4} s calculated", t - 2.0);
            assert!((found - (t - 2.0)).abs() < 0.003);
        }
    }

    #[test]
    fn tone_controls_turn_around_their_pivot() {
        let level = |bass: f32, treble: f32| {
            let settings = [
                ("mode", 3.0),
                ("time", 400.0),
                ("intensity", 0.0),
                ("reverb", 0.0),
                ("bass", bass),
                ("treble", treble),
            ];
            echo_response("parabola", &settings, 400.0, 150.0, 3000.0)
        };
        let flat = level(5.0, 5.0);
        for (bass, treble, change) in [(10.0, 5.0, 10.0), (5.0, 0.0, 10.0), (0.0, 5.0, -10.0)] {
            let found = level(bass, treble) - flat;
            println!("{found:.1} dB");
            assert!((found - change).abs() < 2.0, "{bass}, {treble}: {found}");
        }
    }

    #[test]
    fn full_intensity_runs_away_but_stays_bounded() {
        for mode in [1.0, 7.0] {
            let settings = [("mode", mode), ("intensity", 10.0), ("time", 200.0)];
            let mut input = sine(700.0, 0.3, RATE, 4800);
            input.resize(48_000 * 8, 0.0);
            let output = run(&mut *effect("parabola", RATE, &settings), &input);
            let end = db(tone_level(&output[48_000 * 7..], 700.0, RATE).max(
                output[48_000 * 7..]
                    .iter()
                    .fold(0.0_f32, |m, x| m.max(x.abs())),
            ));
            assert!((-30.0..12.0).contains(&end), "{mode}: {end}");
        }
    }
}
