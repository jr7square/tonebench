//! Analog delay after the Boss DM-2 of 1981, the version with the MN3005.
//!
//! Schematic: kimsmil.blogspot.com/2011/04/boss-dm-2-delay-pedal.html, read in
//! December 2026, which also gives the range of the delay. The input is boosted
//! above 400 Hz by 15 dB, compressed to half its range, filtered and sent through
//! a chip with 4096 buckets, then filtered again, expanded and mixed with the
//! boosted input, and the last op-amp takes the boost back. Repeats go around
//! between the two halves of the compander, so all of it colours each of them.
//! The filters are those that C. Raffel and J. Smith take as their example, see
//! `compander.rs`.
//!
//! Assumed, because nothing is published: that the chip neither adds nor takes
//! level, and how much its transistors lose, which decides from where on
//! Intensity makes the echoes go on for ever. Left out: the electronic switch and
//! the noise.

use super::analog::Analog;
use super::compander::{Averager, Bend, chip_loss, clip, distort};
use super::medium::{Head, Medium};
use super::time;
use crate::control::Controls;
use crate::drive::{VOLTS, knob};
use crate::one_pole::OnePole;
use crate::oversample::Frame;
use crate::{Descriptor, Effect, Kind, ParamSpec};

const LONGEST: f32 = 300.0;

static PARAMS: [ParamSpec; 3] = [
    time("Repeat Rate", [20.0, 280.0, LONGEST]),
    knob("intensity", "Intensity", 3.5),
    knob("echo", "Echo", 6.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "ridgeline",
    name: "Ridgeline",
    kind: Kind::Delay,
    about: "Dark, short analog echoes that sink behind the note as they repeat. \
            Good for slapback and for thickening a lead.",
    inspired_by: Some("Boss DM-2 (1981)"),
    params: &PARAMS,
    create: |rate| Box::new(Ridgeline::new(rate)),
};

/// How far the op-amps swing from the middle of 9 V. Assumed, 1 V short of it.
const SWING: f64 = 3.5;
/// Into the compressor: 22k for the repeats against 20k inside the chip.
const RETURN: f32 = 20.0 / 22.0;

/// What the wiper of a 50k pot gives into a load, both in kilohms.
fn wiper(knob: f32, load: f32) -> f32 {
    let travel = knob / 10.0;
    travel / (1.0 + travel * (1.0 - travel) * 50.0 / load)
}

fn coefficients([ms, intensity, echo]: [f32; 3], rate: f32) -> [f32; 4] {
    [
        1000.0 / (ms * rate),
        RETURN * wiper(intensity, 22.0),
        wiper(echo, 47.0),
        chip_loss(4096.0, ms, rate),
    ]
}

struct Ridgeline {
    rate: f32,
    controls: Controls<3, 4>,
    emphasis: Analog,
    op_amp: Bend,
    compressor: Averager,
    before: Analog,
    chip: Medium,
    head: Head,
    loss: OnePole,
    after: [Analog; 3],
    expander: Averager,
    relief: Analog,
}

/// 47k across 10k and 6.8 nF, over 47k.
fn emphasis() -> [[f64; 4]; 2] {
    let c = 6.8e-9;
    [[1.0, 57e3 * c, 0.0, 0.0], [1.0, 10e3 * c, 0.0, 0.0]]
}

impl Ridgeline {
    fn new(rate: f32) -> Self {
        let [boosted, flat] = emphasis();
        Self {
            rate,
            controls: Controls::new(&PARAMS, rate, |p| coefficients(p, rate)),
            emphasis: Analog::new(boosted, flat, rate),
            op_amp: Bend::new(rate, 12.0, clip(SWING)),
            compressor: Averager::new(0.22e-6, rate),
            before: Analog::sallen_key_3(10e3, [6.8e-9, 82e-9, 330e-12], rate),
            chip: Medium::new(LONGEST * rate / 1000.0),
            head: Head::default(),
            loss: OnePole::default(),
            after: [
                Analog::sallen_key_3(10e3, [2.2e-9, 33e-9, 1e-9], rate),
                Analog::sallen_key_2(10e3, [39e-9, 330e-12], rate),
                // The coupling capacitors take out what the chip's curve shifts.
                Analog::high_pass(8.0, rate),
            ],
            expander: Averager::new(0.22e-6, rate),
            relief: Analog::new(flat, boosted, rate),
        }
    }

    #[inline]
    fn frame(&mut self, input: Frame, [speed, intensity, echo, loss]: [f32; 4]) -> Frame {
        self.chip.advance(speed);
        let out = self.chip.read(&mut self.head, 1.0);
        let mut wet = self.loss.low(loss, out);
        for filter in &mut self.after {
            wet = filter.tick(wet);
        }
        let wet = self.expander.expand(wet);

        let dry = self.op_amp.tick(self.emphasis.tick(input));
        let sum = std::array::from_fn(|i| dry[i] + intensity * wet[i]);
        let into = self.before.tick(self.compressor.compress(sum));
        self.chip.write(0.0, distort(into));
        self.relief
            .tick(std::array::from_fn(|i| dry[i] + echo * wet[i]))
    }
}

impl Effect for Ridgeline {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        let rate = self.rate;
        self.controls.snap(|p| coefficients(p, rate));
        self.chip.clear();
        self.head = Head::default();
        self.loss = OnePole::default();
        self.op_amp.reset();
        self.compressor.reset();
        self.expander.reset();
        let filters = [&mut self.emphasis, &mut self.before, &mut self.relief];
        for filter in filters.into_iter().chain(&mut self.after) {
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
    use crate::classic::checks::{echo_response, echo_times};
    use crate::measure::{db, effect, run, sine, tone_level};

    const RATE: f32 = 48_000.0;

    #[test]
    fn repeats_come_on_time_over_the_whole_range() {
        for rate in [44_100.0, 96_000.0] {
            for ms in [20.0, 100.0, 300.0] {
                let settings = [("time", ms), ("intensity", 5.0), ("echo", 10.0)];
                for (n, late) in echo_times("ridgeline", rate, &settings, ms, 2) {
                    // The filters shift the peak a little in every repeat.
                    assert!(late.abs() < 0.8 * n as f32, "{ms} ms: {late}");
                }
            }
        }
    }

    /// Raffel and Smith measure the filters of such a pedal by themselves: a peak
    /// around 2 kHz and 40 dB less at 5 kHz. The expander doubles both here.
    #[test]
    fn repeats_have_the_shape_of_those_measured() {
        let settings = [("time", 200.0), ("intensity", 0.0), ("echo", 10.0)];
        let level = |hz: f32| echo_response("ridgeline", &settings, 200.0, hz, 400.0);
        let [low, peak, far] = [150.0, 1900.0, 5000.0].map(level);
        println!("{low:.1} {peak:.1} {far:.1}");
        assert!(low.abs() < 1.5, "{low}");
        assert!((3.0..15.0).contains(&peak), "{peak}");
        assert!(far < -30.0, "{far}");
    }

    #[test]
    fn the_dry_path_is_flat() {
        for hz in [82.0, 500.0, 3000.0, 8000.0] {
            let input = sine(hz, 0.05, RATE, 48_000);
            let output = run(&mut *effect("ridgeline", RATE, &[("echo", 0.0)]), &input);
            let change = db(tone_level(&output, hz, RATE) / 0.05);
            assert!(change.abs() < 0.2, "{hz} Hz: {change} dB");
        }
    }

    #[test]
    fn intensity_sets_how_long_it_lasts() {
        let input = sine(700.0, 0.2, RATE, 4800);
        let left = |intensity: f32| {
            let settings = [("intensity", intensity), ("time", 300.0)];
            let mut input = input.clone();
            input.resize(48_000 * 3, 0.0);
            let output = run(&mut *effect("ridgeline", RATE, &settings), &input);
            let end = output[48_000 * 2..].iter();
            db(end.fold(0.0, |m, x| m.max(x.abs())))
        };
        let levels = [2.0, 4.0, 6.0].map(left);
        println!("{levels:?}");
        assert!(levels[0] < levels[1] - 6.0 && levels[1] < levels[2] - 6.0);
        assert!(levels[1] < -40.0);
    }

    #[test]
    fn full_intensity_goes_on_by_itself_and_stays_bounded() {
        let mut fx = effect("ridgeline", RATE, &[("intensity", 10.0), ("time", 100.0)]);
        let mut input = sine(700.0, 0.3, RATE, 4800);
        input.resize(48_000 * 12, 0.0);
        let output = run(&mut *fx, &input);
        let peak = |x: &[f32]| x.iter().fold(0.0_f32, |m, x| m.max(x.abs()));
        let end = peak(&output[48_000 * 11..]);
        assert!((0.03..3.0).contains(&end), "{end}");
    }
}
