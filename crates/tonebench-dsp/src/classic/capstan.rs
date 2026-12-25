//! Tape echo after the Maestro Echoplex EP-3 of 1970.
//!
//! Schematic: the factory's drawing for serial numbers 12961 to 28591,
//! music-electronics-forum.com/filedata/fetch?id=912886, read in December 2026.
//! Everything passes a field-effect transistor on 22 V, whose gain and curve many
//! guitarists love the unit for. Echo Volume is a pot with its wiper at ground
//! between echo and dry signal, so at the end of its travel only echoes are left.
//! Echo Sustain sends the playback head's signal back to the record head through
//! 1.5 nF and 470k, which costs some bass on every repeat.
//!
//! The tape runs at a constant speed and Echo Delay slides the record head along
//! it. The pitch bends while it moves, and no more once it stands still. The range
//! of 80 to 800 ms is from guitarworld.com/features/maestro-echoplex-ep3, read in
//! the same month.
//!
//! The transistor's curve follows from the voltages in the drawing, 1.1 V at the
//! source and 14.4 V at the drain, once 4 mA is assumed for it fully open. The level
//! on the tape was set inside the unit; here a strong note just begins to saturate
//! it. No figures were found for wow, flutter and the treble that is lost between
//! the heads. S. Arnardottir, J. Abel and J. Smith, "A Digital Model of the Echoplex
//! Tape Delay" (AES 125, 2008, only its abstract was open), hear the capstan, the
//! pinch wheel and a drift. Their sizes are assumed, and so is the corner of the
//! treble. Left out: tape noise, splices, the erase head's bias and
//! Sound-on-Sound.

use super::analog::Analog;
use super::compander::Bend;
use super::medium::{Flutter, Head, Medium, magnetise};
use super::time;
use crate::control::Controls;
use crate::drive::{VOLTS, knob};
use crate::oversample::Frame;
use crate::{Descriptor, Effect, Kind, ParamSpec};

const RANGE: [f32; 2] = [80.0, 800.0];

static PARAMS: [ParamSpec; 3] = [
    time("Echo Delay", [RANGE[0], 375.0, RANGE[1]]),
    knob("sustain", "Echo Sustain", 4.0),
    knob("volume", "Echo Volume", 2.5),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "capstan",
    name: "Capstan",
    kind: Kind::Delay,
    about: "Warm tape echoes that wander a little and lose some bass with every repeat, behind \
            a preamp that adds body even to the dry sound.",
    inspired_by: Some("Maestro Echoplex EP-3 (1970)"),
    params: &PARAMS,
    create: |rate| Box::new(Capstan::new(rate)),
};

/// How far the record head slides per distance of tape. Assumed; it is a lever moved
/// by hand.
const SLIDE: f32 = 0.5;
/// Share of the speed: drift, then once around for the pinch wheel, assumed to be an
/// inch thick, and for the capstan, an eighth of that. The tape runs at 8 ips.
const DRIFT: f32 = 0.0012;
const WHEELS: [(f32, f32); 2] = [(2.5, 0.0008), (20.0, 0.0004)];
/// The loop's gain with Echo Sustain all the way up, beyond which it runs away.
const LOOP: f32 = 1.4;
/// Volts from the transistor that almost saturate the tape.
const TAPE: f32 = 2.5;
/// Takes back the preamp's gain, so that switching the pedal does not change level.
const TRIM: f32 = 0.48;

/// Volts at the gate to volts at the drain, as a change from rest, upside down.
fn preamp() -> impl Fn(f64) -> f64 {
    const OPEN: f64 = 4e-3;
    const PINCH: f64 = 1.55;
    const SOURCE: f64 = 3300.0;
    const DRAIN: f64 = 22e3;
    let current = |gate: f64| {
        let (mut low, mut high) = (0.0, 22.0 / (SOURCE + DRAIN));
        for _ in 0..60 {
            let i = 0.5 * (low + high);
            let source = SOURCE * i;
            let across = 22.0 - (SOURCE + DRAIN) * i;
            // Its gate conducts above the source by 0.6 V.
            let drive = 1.0 + (gate - source).min(0.6) / PINCH;
            // Below pinch-off it is a resistor, with a smooth change in between.
            let bend = across / (PINCH * drive.max(1e-6));
            let share = bend / (1.0 + bend.powi(4)).powf(0.25);
            let wants = if drive > 0.0 {
                OPEN * drive * drive * share
            } else {
                0.0
            };
            if wants > i { low = i } else { high = i }
        }
        0.5 * (low + high)
    };
    let rest = current(0.0);
    move |x| DRAIN * (current(x) - rest)
}

/// Shares of the echo and of the dry signal at the output.
///
/// The echo comes through 220k to 100k at ground, the dry signal through 100k. Both
/// ends of the 500k pot lead to the output through 100k each, which sees 1M of the
/// next input.
fn blend(volume: f32) -> [f32; 2] {
    let travel = volume / 10.0;
    let [near, far] = [500.0 * travel, 500.0 * (1.0 - travel)];
    // One end of the pot, as resistance to ground, seen with its source.
    let end = |source: f32, ground: f32| {
        let load = 1.0 / ground.max(1e-3);
        let conductance = 1.0 / source + load;
        // Open voltage and resistance towards the output.
        (1.0 / source / conductance, 100.0 + 1.0 / conductance)
    };
    let echo = end(220.0, near * 100.0 / (near + 100.0));
    let dry = end(100.0, far);
    let sum = 1.0 / echo.1 + 1.0 / dry.1 + 1.0 / 1000.0;
    [echo, dry].map(|(open, ohms)| open / ohms / sum)
}

/// What the playback amplifier makes up for the 220k and 100k behind it. Assumed so
/// that at noon the first repeat is a little quieter than the note.
const PLAYBACK: f32 = 3.2;

fn coefficients([ms, sustain, volume]: [f32; 3], rate: f32) -> [f32; 4] {
    let [echo, dry] = blend(volume);
    [
        ms * rate / 1000.0,
        LOOP * sustain / 10.0,
        PLAYBACK * echo * TRIM,
        dry * TRIM,
    ]
}

struct Capstan {
    controls: Controls<3, 4>,
    rate: f32,
    input: Analog,
    preamp: Bend,
    sustain: Analog,
    magnet: Bend,
    tape: Medium,
    head: Head,
    /// Where the record head is.
    place: f32,
    flutter: Flutter,
    playback: [Analog; 3],
    output: Analog,
}

impl Capstan {
    fn new(rate: f32) -> Self {
        let longest = RANGE[1] * rate / 1000.0 * 1.05;
        let controls = Controls::new(&PARAMS, rate, |p| coefficients(p, rate));
        Self {
            place: controls.current()[0],
            controls,
            rate,
            // 47 nF into 1.1M.
            input: Analog::high_pass(3.1, rate),
            preamp: Bend::new(rate, 12.0, preamp()),
            // 1.5 nF into 520k.
            sustain: Analog::high_pass(204.0, rate),
            magnet: Bend::new(rate, 24.0, |x| {
                f64::from(TAPE) * magnetise(x / f64::from(TAPE))
            }),
            tape: Medium::new(longest),
            head: Head::default(),
            flutter: Flutter::new(rate, DRIFT, WHEELS),
            playback: [
                Analog::high_pass(60.0, rate),
                Analog::low_pass(4500.0, rate),
                Analog::resonant(7000.0, 0.7, rate),
            ],
            // 0.1 µF into the volume pot and what lies beside it.
            output: Analog::high_pass(10.0, rate),
        }
    }

    #[inline]
    fn frame(&mut self, input: Frame, [place, sustain, echo, dry]: [f32; 4]) -> Frame {
        let speed = 1.0 + self.flutter.tick();
        self.place += (place - self.place).clamp(-SLIDE, SLIDE);
        self.tape.advance(speed);
        let mut wet = self.tape.read(&mut self.head, 0.0);
        for filter in &mut self.playback {
            wet = filter.tick(wet);
        }
        let clean = self.output.tick(self.preamp.tick(self.input.tick(input)));
        let back = self.sustain.tick(wet);
        let sum = std::array::from_fn(|i| clean[i] + sustain * back[i]);
        self.tape.write(self.place, self.magnet.tick(sum));
        std::array::from_fn(|i| dry * clean[i] + echo * wet[i])
    }
}

impl Effect for Capstan {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        let rate = self.rate;
        self.controls.snap(|p| coefficients(p, rate));
        self.place = self.controls.current()[0];
        self.tape.clear();
        self.head = Head::default();
        self.flutter.reset();
        self.preamp.reset();
        self.magnet.reset();
        let filters = [&mut self.input, &mut self.sustain, &mut self.output];
        for filter in filters.into_iter().chain(&mut self.playback) {
            filter.reset();
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let rate = self.rate;
        for (l, r) in left.iter_mut().zip(right) {
            let values = *self.controls.tick(|p| coefficients(p, rate));
            [*l, *r] = self
                .frame([*l * VOLTS, *r * VOLTS], values)
                .map(|y| y / VOLTS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{blend, preamp};
    use crate::classic::checks::{echo_response, echo_times, pitch_range};
    use crate::measure::{db, effect, run, sine, tone_level};

    /// The drawing gives 14.4 V at the drain, which is 7.6 V across 22k.
    #[test]
    fn the_transistor_rests_and_clips_where_it_should() {
        let curve = preamp();
        let gain = (curve(0.01) - curve(-0.01)) / 0.02;
        assert!((5.0..6.0).contains(&gain), "{gain}");
        // From rest to cut-off, all of the 7.6 V go away.
        let down = curve(-5.0);
        assert!((down + 7.6).abs() < 0.4, "{down}");
        assert!((9.0..13.0).contains(&curve(5.0)), "{}", curve(5.0));
    }

    /// The end of the travel shorts the dry signal to ground.
    #[test]
    fn volume_fades_from_dry_to_echo() {
        assert!(blend(0.0)[0] < 0.001 && blend(0.0)[1] > 0.25);
        assert!(blend(10.0)[1] < 0.001 && blend(10.0)[0] > 0.05);
        assert!(blend(5.0).iter().all(|x| *x > 0.04));
    }

    #[test]
    fn repeats_come_on_time_over_the_whole_range() {
        for rate in [44_100.0, 96_000.0] {
            for ms in [80.0, 300.0, 800.0] {
                let settings = [("time", ms), ("sustain", 6.0), ("volume", 10.0)];
                for (n, late) in echo_times("capstan", rate, &settings, ms, 2) {
                    // Drift alone makes up to 0.4 % of that.
                    let most = (0.8 + 0.004 * ms) * n as f32;
                    assert!(late.abs() < most, "{ms} ms: {late}");
                }
            }
        }
    }

    #[test]
    fn repeats_lose_treble_and_bass() {
        let settings = [("time", 300.0), ("sustain", 0.0), ("volume", 10.0)];
        let level = |hz: f32| echo_response("capstan", &settings, 300.0, hz, 700.0);
        let levels = [60.0, 3000.0, 8000.0].map(level);
        println!("{levels:.1?}");
        assert!((-5.0..-1.0).contains(&levels[0]));
        assert!((-6.0..-0.5).contains(&levels[1]));
        assert!((-20.0..-8.0).contains(&levels[2]));
    }

    /// Wow and flutter of a fair machine: a few cents.
    #[test]
    fn the_pitch_wanders_a_little() {
        let settings = [("time", 400.0), ("sustain", 0.0), ("volume", 10.0)];
        let [low, high] = pitch_range("capstan", &settings);
        println!("{low:.1} to {high:.1} cents");
        assert!(low < -1.0 && high > 1.0 && high - low < 20.0);
    }

    #[test]
    fn full_sustain_runs_away_but_stays_bounded() {
        let settings = [("time", 100.0), ("sustain", 10.0)];
        let mut input = sine(700.0, 0.3, 48_000.0, 4800);
        input.resize(48_000 * 8, 0.0);
        let output = run(&mut *effect("capstan", 48_000.0, &settings), &input);
        let end = output[48_000 * 7..]
            .iter()
            .fold(0.0_f32, |m, x| m.max(x.abs()));
        assert!((0.05..2.0).contains(&end), "{end}");
    }

    #[test]
    fn the_preamp_warms_the_dry_sound() {
        let settings = [("volume", 0.0)];
        let output = run(
            &mut *effect("capstan", 48_000.0, &settings),
            &sine(220.0, 0.3, 48_000.0, 24_000),
        );
        let level = |n: f32| tone_level(&output, 220.0 * n, 48_000.0);
        let second = db(level(2.0) / level(1.0));
        println!("{second:.1} dB");
        assert!((-45.0..-20.0).contains(&second), "{second}");
    }
}
