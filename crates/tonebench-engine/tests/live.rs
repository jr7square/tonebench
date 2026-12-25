//! Gains, meters, the safety stage and tails.

#![allow(clippy::unwrap_used)]

mod common;

use common::{ECHO, Folder, Rig};
use tonebench_engine::Preset;

#[test]
fn meters_catch_every_peak_between_readings() {
    let mut rig = Rig::new();
    rig.controller.set_input_gain(-6.0206).unwrap();
    rig.processor.settle();
    let (mut left, mut right) = ([0.0; 1000], [0.0; 1000]);
    left[137] = -0.8;
    right[731] = 0.4;
    rig.processor.process(&mut left, &mut right);
    rig.amplitude = 0.0;
    rig.run(4800);
    for level in [rig.controller.take_levels()]
        .iter()
        .flat_map(|l| [l.input, l.output])
    {
        assert!((level.peak[0] - 0.4).abs() < 1e-5, "{level:?}");
        assert!((level.peak[1] - 0.2).abs() < 1e-5);
        assert!(!level.clipped);
    }
    rig.run(100);
    assert_eq!(rig.controller.take_levels().input.peak, [0.0; 2]);
}

#[test]
fn meters_show_rms_and_clipping_at_both_ends() {
    let mut rig = Rig::new();
    rig.run(96_000);
    let levels = rig.controller.take_levels();
    for rms in levels.input.rms.iter().chain(&levels.output.rms) {
        assert!((rms - 0.25 / 2.0_f32.sqrt()).abs() < 0.002, "{rms}");
    }
    rig.controller.set_output_gain(18.0).unwrap();
    rig.run(4800);
    let levels = rig.controller.take_levels();
    assert!(!levels.input.clipped && levels.output.clipped);
    // The input meter must reveal clipping in the interface, before any gain.
    rig.controller.set_output_gain(-20.0).unwrap();
    rig.controller.set_input_gain(-20.0).unwrap();
    rig.amplitude = 1.0;
    rig.run(4800);
    rig.controller.take_levels();
    rig.run(4800);
    let levels = rig.controller.take_levels();
    assert!(levels.input.clipped && !levels.output.clipped);
}

#[test]
fn each_block_reports_its_own_output() {
    let mut rig = Rig::new();
    let quiet = rig.add("gain", &[("gain", -6.0206)]);
    let loud = rig.add("gain", &[("gain", 12.0412)]);
    rig.processor.settle();
    rig.run(4800);
    let mut read = |id| rig.controller.take_block_peak(id).unwrap();
    assert!((read(quiet) - 0.125).abs() < 1e-3);
    assert!((read(loud) - 0.5).abs() < 1e-3);
    assert_eq!(read(loud), 0.0);
    // A bypassed block shows what passes through it.
    rig.controller.set_bypassed(loud, true).unwrap();
    rig.run(4800);
    rig.controller.take_block_peak(loud);
    rig.run(4800);
    let peak = rig.controller.take_block_peak(loud).unwrap();
    assert!((peak - 0.125).abs() < 1e-3);
}

#[test]
fn gain_changes_are_click_free_and_clamped() {
    let mut rig = Rig::new();
    rig.run(4800);
    let start = rig.output.len();
    rig.controller.set_input_gain(6.0).unwrap();
    rig.controller.set_output_gain(f32::INFINITY).unwrap();
    assert_eq!(rig.controller.output_gain(), 24.0);
    rig.controller.set_output_gain(-6.0).unwrap();
    rig.run(4800);
    assert!(rig.largest_step(start) < 0.01);
    assert!((rig.peak(2400) - 0.25).abs() < 1e-3);
}

#[test]
fn safety_stage_is_transparent_until_needed_and_can_be_turned_off() {
    let ramp: Vec<f32> = (-4000..=4000).map(|i| i as f32 / 1000.0).collect();
    let run = |safety| {
        let mut rig = Rig::new();
        rig.processor.set_safety(safety);
        let (mut left, mut right) = (ramp.clone(), ramp.clone());
        rig.processor.process(&mut left, &mut right);
        assert_eq!(left, right);
        left
    };
    assert_eq!(run(false), ramp);
    let safe = run(true);
    for (x, y) in ramp.iter().zip(&safe) {
        assert!(y.abs() <= 1.0);
        if x.abs() <= 0.89 {
            assert_eq!(x, y);
        }
    }
    assert!(safe.is_sorted() && safe[8000] > 0.999);
    // No corner at the knee, which would be heard as a buzz.
    for w in safe.windows(3) {
        assert!((w[2] - 2.0 * w[1] + w[0]).abs() < 2e-5);
    }
}

/// A rig with a feedback echo and a flat gain after it, playing for a second.
fn echo_rig(folder: &Folder, kind: &str, feedback: &str) -> (Rig, tonebench_engine::BlockId) {
    let mut rig = Rig::new();
    let echo = rig.add_file(kind, &folder.file("echo", &format!("echo {feedback}")));
    rig.add("gain", &[]);
    rig.amplitude = 0.1;
    rig.run(48_000);
    (rig, echo)
}

/// Stops playing at a zero crossing.
fn mute(rig: &mut Rig) {
    assert!(rig.time.is_multiple_of(480));
    rig.amplitude = 0.0;
}

#[test]
fn tails_ring_out_after_bypass_and_removal() {
    let folder = Folder::new("tails");
    for removed in [false, true] {
        let (mut rig, echo) = echo_rig(&folder, "room", "0.5");
        let start = rig.output.len();
        if removed {
            rig.controller.remove(echo).unwrap();
        } else {
            rig.controller.set_bypassed(echo, true).unwrap();
        }
        rig.run(2400);
        mute(&mut rig);
        rig.run(2 * ECHO);
        // The second repeat, at a quarter of the settled echo's 0.2.
        assert!(rig.peak(2400) > 0.04, "{}", rig.peak(2400));
        rig.run(48_000);
        assert!(rig.peak(4800) < 1e-3);
        assert!(rig.largest_step(start) < 0.01);
        // What is played now is heard dry.
        rig.time = 0;
        rig.amplitude = 0.1;
        rig.run(2 * ECHO);
        assert!((rig.peak(ECHO) - 0.1).abs() < 1e-3);
    }
}

#[test]
fn effects_without_tails_stop_when_bypassed() {
    let folder = Folder::new("no-tails");
    let (mut rig, echo) = echo_rig(&folder, "capture", "0.5");
    let start = rig.output.len();
    rig.controller.set_bypassed(echo, true).unwrap();
    rig.run(2400);
    mute(&mut rig);
    rig.run(4800);
    assert_eq!(rig.peak(4800), 0.0);
    assert!(rig.largest_step(start) < 0.01);
}

#[test]
fn endless_tails_are_faded_out() {
    let folder = Folder::new("endless");
    let (mut rig, echo) = echo_rig(&folder, "room", "1.0");
    rig.controller.set_bypassed(echo, true).unwrap();
    rig.run(2400);
    mute(&mut rig);
    rig.run(10 * 48_000);
    assert!(rig.peak(4800) > 0.5);
    let start = rig.output.len();
    rig.run(12 * 48_000);
    assert_eq!(rig.peak(4800), 0.0);
    assert!(rig.largest_step(start) < 0.05);
}

#[test]
fn returning_to_a_ringing_block_is_click_free() {
    let folder = Folder::new("return");
    let (mut rig, echo) = echo_rig(&folder, "room", "0.5");
    let start = rig.output.len();
    for bypassed in [true, false, true, false] {
        rig.controller.set_bypassed(echo, bypassed).unwrap();
        rig.run(1000);
    }
    // Swapping a ringing echo for something else must not cut it off abruptly.
    rig.controller.set_bypassed(echo, true).unwrap();
    rig.run(1000);
    rig.controller.replace(echo, "gain").unwrap();
    rig.run(4800);
    assert!(
        rig.largest_step(start) < 0.01,
        "{}",
        rig.largest_step(start)
    );
}

#[test]
fn a_new_preset_ends_old_tails() {
    let folder = Folder::new("preset-tails");
    let (mut rig, echo) = echo_rig(&folder, "room", "0.9");
    rig.controller.remove(echo).unwrap();
    rig.run(2400);
    let start = rig.output.len();
    rig.controller
        .load(&Preset::new("Empty", Vec::new()))
        .unwrap();
    mute(&mut rig);
    rig.run(4800);
    assert_eq!(rig.peak(2400), 0.0);
    assert!(rig.largest_step(start) < 0.05);
}

#[test]
fn replacing_a_block_while_it_fades_in_is_click_free() {
    let folder = Folder::new("fade-replace");
    let mut rig = Rig::new();
    let id = rig.add_file("capture", &folder.file("fuzz", "fuzz 20"));
    rig.controller.set_bypassed(id, true).unwrap();
    rig.run(9600);
    let start = rig.output.len();
    // Fading a fuzz's input sounds nothing like fading its output, so the
    // change from one to the other must wait for the fade to end.
    rig.controller.set_bypassed(id, false).unwrap();
    rig.run(100);
    rig.controller.replace(id, "room").unwrap();
    rig.run(4800);
    assert!(
        rig.largest_step(start) < 0.03,
        "{}",
        rig.largest_step(start)
    );
}
