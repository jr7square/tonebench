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
//! These filters peak around 1.5 kHz and cut steeply above it, and 0.1 µF on the way
//! back takes a little bass. So each repeat has less treble than the one before, but
//! also less body, until only the middle is left. How high that peak is decides both
//! how the repeats sound and from where on Intensity makes them go on for ever, so
//! the filters are computed with what surrounds them: the chip's output resistance,
//! from "Gi - RL" in the MN3005's data sheet (Panasonic, "MN3000 Series",
//! experimentalistsanonymous.com/diy/Datasheets/MN3005.pdf), the 6.7k of the
//! expander, and transistors that need some current. It fits what builders of a
//! copy say of the original, that it goes on by itself from around 12 o'clock on
//! (aionfx.com/app/files/docs/amethyst_documentation.pdf, page 9; both read in
//! December 2026).
//!
//! The chip neither adds nor takes level, which is typical in its data sheet.
//! Assumed: a current gain of 300, the middle of the range for these transistors.
//! Left out: the electronic switch and the noise.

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

/// Where the 0.1 µF before the 22k takes the bass from the repeats, in hertz.
fn thinning(knob: f32) -> f32 {
    let travel = knob / 10.0;
    let ohms = 22e3 + travel * (1.0 - travel) * 50e3;
    1.0 / (std::f32::consts::TAU * ohms * 0.1e-6)
}

fn coefficients([ms, intensity, echo]: [f32; 3], rate: f32) -> [f32; 5] {
    [
        1000.0 / (ms * rate),
        RETURN * wiper(intensity, 22.0),
        wiper(echo, 47.0),
        chip_loss(4096.0, ms, rate),
        OnePole::coefficient(thinning(intensity), rate),
    ]
}

struct Ridgeline {
    rate: f32,
    controls: Controls<3, 5>,
    emphasis: Analog,
    op_amp: Bend,
    compressor: Averager,
    before: Analog,
    chip: Medium,
    head: Head,
    loss: OnePole,
    after: [Analog; 3],
    expander: Averager,
    thinner: OnePole,
    relief: Analog,
}

/// 47k across 10k and 6.8 nF, over 47k.
fn emphasis() -> [[f64; 4]; 2] {
    let c = 6.8e-9;
    [[1.0, 57e3 * c, 0.0, 0.0], [1.0, 10e3 * c, 0.0, 0.0]]
}

/// What the chip's two outputs have together, on the way into its filter.
const CHIP_OHMS: f64 = 5e3;

impl Ridgeline {
    fn new(rate: f32) -> Self {
        let [boosted, flat] = emphasis();
        Self {
            rate,
            controls: Controls::new(&PARAMS, rate, |p| coefficients(p, rate)),
            emphasis: Analog::new(boosted, flat, rate),
            op_amp: Bend::new(rate, 12.0, clip(SWING)),
            compressor: Averager::new(0.22e-6, rate),
            before: Analog::follower([0.0, 100e3], Some(6.8e-9), [82e-9, 330e-12], rate),
            chip: Medium::new(LONGEST * rate / 1000.0),
            head: Head::default(),
            loss: OnePole::default(),
            after: [
                Analog::follower(
                    [CHIP_OHMS, f64::INFINITY],
                    Some(2.2e-9),
                    [33e-9, 1e-9],
                    rate,
                ),
                Analog::follower([0.0, 6.7e3], None, [39e-9, 330e-12], rate),
                // The coupling capacitors take out what the chip's curve shifts.
                Analog::high_pass(8.0, rate),
            ],
            expander: Averager::new(0.22e-6, rate),
            thinner: OnePole::default(),
            relief: Analog::new(flat, boosted, rate),
        }
    }

    #[inline]
    fn frame(&mut self, input: Frame, [speed, intensity, echo, loss, thin]: [f32; 5]) -> Frame {
        self.chip.advance(speed);
        let out = self.chip.read(&mut self.head, 1.0);
        let mut wet = self.loss.low(loss, out);
        for filter in &mut self.after {
            wet = filter.tick(wet);
        }
        let wet = self.expander.expand(wet);

        let dry = self.op_amp.tick(self.emphasis.tick(input));
        let again = self.thinner.high(thin, wet);
        let sum = std::array::from_fn(|i| dry[i] + intensity * again[i]);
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
        self.thinner = OnePole::default();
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
    use crate::measure::{db, effect, loudness, noise, run, sine, tone_level};
    use crate::{Coefficients, Svf};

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
    /// below 2 kHz and 40 dB less at 5 kHz. The expander doubles both here.
    #[test]
    fn repeats_have_the_shape_of_those_measured() {
        let settings = [("time", 200.0), ("intensity", 0.0), ("echo", 10.0)];
        let level = |hz: f32| echo_response("ridgeline", &settings, 200.0, hz, 400.0);
        let [low, peak, far] = [150.0, 1500.0, 5000.0].map(level);
        println!("{low:.1} {peak:.1} {far:.1}");
        assert!(low.abs() < 1.5, "{low}");
        assert!((3.0..15.0).contains(&peak), "{peak}");
        assert!(far < -30.0, "{far}");
    }

    /// Every trip takes more of what is above 2 kHz, whether loud or soft.
    #[test]
    fn repeats_lose_their_treble() {
        for ms in [60.0, 150.0, 280.0] {
            for amplitude in [0.003, 0.3] {
                let spacing = (ms * RATE / 1000.0) as usize;
                let mut input = noise(amplitude, 1200);
                input.resize(5 * spacing, 0.0);
                let settings = [("time", ms), ("intensity", 5.0)];
                let output = run(&mut *effect("ridgeline", RATE, &settings), &input);
                let shares: Vec<f32> = (1..=3)
                    .map(|n| {
                        let repeat = &output[n * spacing..(n + 1) * spacing];
                        let cut = [0.51, 0.6, 0.9, 2.56]
                            .map(|q| Coefficients::high_pass(2300.0, q, RATE));
                        let mut filters = [Svf::default(); 4];
                        let treble = repeat.iter().map(|x| {
                            filters
                                .iter_mut()
                                .zip(&cut)
                                .fold(*x, |x, (f, cut)| f.tick(cut, x))
                        });
                        let whole: f32 = repeat.iter().map(|x| x * x).sum();
                        10.0 * (treble.map(|x| x * x).sum::<f32>() / whole).log10()
                    })
                    .collect();
                println!("{ms} ms, {amplitude}: {shares:.1?} dB");
                assert!(shares.windows(2).all(|w| w[1] < w[0] - 1.5), "{shares:?}");
            }
        }
    }

    /// The original goes on by itself from around 12 o'clock on.
    #[test]
    fn endless_repeats_start_past_the_middle() {
        let grows = |intensity: f32| {
            let settings = [("intensity", intensity), ("time", 60.0)];
            let mut input = noise(0.01, 4800);
            input.resize(48_000 * 8, 0.0);
            let output = run(&mut *effect("ridgeline", RATE, &settings), &input);
            let level = |second: usize| loudness(&output[48_000 * second..][..48_000], RATE);
            level(7) > level(5)
        };
        assert!(!grows(4.7) && grows(7.0));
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
