//! Blocks that need a file.

#![allow(clippy::unwrap_used)]

mod common;

#[cfg(unix)]
use std::time::{Duration, Instant};

use common::{Folder, Rig};
use tonebench_engine::{Error, FileStatus, Preset, PresetError};

fn status(rig: &Rig, index: usize) -> FileStatus {
    let file = rig.controller.blocks()[index].file().unwrap();
    file.status().clone()
}

#[test]
fn a_loaded_file_fades_in_with_the_latest_parameters() {
    let folder = Folder::new("fade-in");
    let mut rig = Rig::new();
    let id = rig.add("capture", &[]);
    rig.run(4800);
    assert!((rig.peak(2400) - 0.25).abs() < 1e-3);

    let start = rig.output.len();
    let file = folder.file("a", "slow 0.5");
    rig.controller.set_file(id, &file).unwrap();
    assert_eq!(status(&rig, 0), FileStatus::Loading);
    rig.controller.set_param(id, "level", 0.5).unwrap();
    while rig.controller.is_loading() {
        rig.run(100);
        rig.controller.collect();
    }
    rig.run(4800);
    assert_eq!(status(&rig, 0), FileStatus::Ready);
    assert!((rig.peak(2400) - 0.0625).abs() < 1e-3);
    assert!(rig.largest_step(start) < 0.02);
}

#[test]
fn only_the_last_chosen_file_is_used() {
    let folder = Folder::new("last");
    let mut rig = Rig::new();
    let id = rig.add("capture", &[]);
    let slow = folder.file("slow", "slow 0.1");
    for _ in 0..6 {
        rig.controller.set_file(id, &slow).unwrap();
    }
    let quick = folder.file("quick", "gain 0.5");
    rig.controller.set_file(id, &quick).unwrap();
    rig.controller.wait_for_files().unwrap();
    rig.run(9600);
    assert!((rig.peak(4800) - 0.125).abs() < 1e-3);
    // Replacing the effect abandons its file.
    rig.controller.set_file(id, &slow).unwrap();
    rig.controller.replace(id, "gain").unwrap();
    rig.controller.wait_for_files().unwrap();
    rig.run(9600);
    assert!((rig.peak(4800) - 0.25).abs() < 1e-3);
    assert!(rig.controller.blocks()[0].file().is_none());
}

#[test]
fn unusable_files_are_reported_and_pass_sound() {
    let folder = Folder::new("unusable");
    let mut rig = Rig::new();
    let missing = folder.0.join("missing");
    let bad = folder.file("bad", "nonsense");
    let broken = folder.file("broken", "panic");
    for path in [&missing, &bad, &broken, &folder.0] {
        rig.add_file("capture", path);
    }
    assert_eq!(status(&rig, 0), FileStatus::Missing);
    let failed = FileStatus::Failed("`nonsense` is not a capture".to_owned());
    assert_eq!(status(&rig, 1), failed);
    for index in 2..4 {
        assert!(matches!(status(&rig, index), FileStatus::Failed(_)));
        assert!(status(&rig, index).is_problem());
    }
    rig.run(9600);
    assert!((rig.peak(4800) - 0.25).abs() < 1e-3);

    let gain = rig.add("gain", &[]);
    let refused = rig.controller.set_file(gain, &bad);
    assert_eq!(refused, Err(Error::NoFile("gain")));
}

/// Reading one of these never ends, and there are as many as worker threads.
#[cfg(unix)]
#[test]
fn pipes_and_devices_are_refused_and_do_not_stop_loading() {
    let folder = Folder::new("pipe");
    let pipe = folder.0.join("pipe");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.unwrap().success());
    let device = std::path::PathBuf::from("/dev/zero");
    let good = folder.file("good", "gain 0.5");
    let mut rig = Rig::new();
    for path in [&pipe, &device, &pipe, &device, &good] {
        let id = rig.add("capture", &[]);
        rig.controller.set_file(id, path).unwrap();
    }
    let start = Instant::now();
    while rig.controller.is_loading() {
        assert!(start.elapsed() < Duration::from_secs(10), "still loading");
        std::thread::sleep(Duration::from_millis(5));
        rig.controller.collect();
    }
    let refused = FileStatus::Failed("not a regular file".to_owned());
    for index in 0..4 {
        assert_eq!(status(&rig, index), refused);
    }
    assert_eq!(status(&rig, 4), FileStatus::Ready);
}

#[test]
fn oversized_files_are_refused() {
    let folder = Folder::new("oversized");
    let path = folder.0.join("large");
    let file = std::fs::File::create(&path).unwrap();
    file.set_len((64 << 20) + 1).unwrap();
    let mut rig = Rig::new();
    rig.add_file("capture", &path);
    let refused = FileStatus::Failed("the file is larger than 64 MB".to_owned());
    assert_eq!(status(&rig, 0), refused);
}

#[test]
fn presets_keep_references_to_missing_and_changed_files() {
    let folder = Folder::new("references");
    let names = ["same", "changed", "missing"];
    let files = names.map(|name| folder.file(&format!("captures/{name}"), "gain 0.5"));
    let mut rig = Rig::new();
    for file in &files {
        rig.add_file("capture", file);
    }
    rig.add("gain", &[("gain", 6.0206)]);
    let path = folder.0.join("presets/rig.toml");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let saved = Preset::new("Rig", rig.controller.preset_blocks());
    saved.write(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("path = \"../captures/same\""), "{text}");
    assert!(text.contains("sha256 = "));

    std::fs::write(&files[1], "gain 0.25").unwrap();
    std::fs::remove_file(&files[2]).unwrap();
    let preset = Preset::read(&path).unwrap();
    assert_eq!(preset, saved);
    let mut rig = Rig::new();
    rig.controller.load(&preset).unwrap();
    rig.controller.wait_for_files().unwrap();
    assert_eq!(status(&rig, 0), FileStatus::Ready);
    assert_eq!(status(&rig, 1), FileStatus::Changed);
    assert_eq!(status(&rig, 2), FileStatus::Missing);
    // Everything that can be played is: 0.5 * 0.25 * 1 * 2.
    rig.processor.settle();
    rig.run(9600);
    assert!((rig.peak(4800) - 0.0625).abs() < 1e-3);

    Preset::new("Rig", rig.controller.preset_blocks())
        .write(&path)
        .unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);

    // The whole folder can move, and choosing a file again accepts it.
    let moved = folder.0.join("moved");
    std::fs::create_dir(&moved).unwrap();
    for part in ["presets", "captures"] {
        std::fs::rename(folder.0.join(part), moved.join(part)).unwrap();
    }
    let preset = Preset::read(&moved.join("presets/rig.toml")).unwrap();
    rig.controller.load(&preset).unwrap();
    let id = rig.controller.blocks()[1].id();
    let changed = moved.join("captures/changed");
    assert_eq!(preset.blocks[1].file.as_ref().unwrap().path, changed);
    rig.controller.set_file(id, &changed).unwrap();
    rig.controller.wait_for_files().unwrap();
    assert_eq!(status(&rig, 0), FileStatus::Ready);
    assert_eq!(status(&rig, 1), FileStatus::Ready);
}

#[test]
fn the_old_chain_plays_until_a_preset_has_loaded() {
    let folder = Folder::new("until-loaded");
    let mut rig = Rig::new();
    rig.add_file("capture", &folder.file("slow", "slow 0.5"));
    let preset = Preset::new("Slow", rig.controller.preset_blocks());

    let mut rig = Rig::new();
    let old = rig.add("gain", &[("gain", -12.0412)]);
    rig.run(4800);
    let start = rig.output.len();
    rig.controller.load(&preset).unwrap();
    // The player already sees and edits the new chain.
    assert!(rig.controller.set_bypassed(old, true).is_err());
    let capture = rig.controller.blocks()[0].id();
    rig.controller.set_param(capture, "level", 0.5).unwrap();
    let gain = rig.add("gain", &[("gain", 6.0206)]);
    let extra = rig.add("eq", &[]);
    rig.controller.move_to(gain, 0).unwrap();
    rig.controller.remove(extra).unwrap();
    rig.run(4800);
    rig.controller.collect();
    assert!((rig.peak(2400) - 0.0625).abs() < 1e-3);

    while rig.controller.is_loading() {
        rig.run(100);
        rig.controller.collect();
    }
    rig.run(4800);
    assert!((rig.peak(2400) - 0.125).abs() < 1e-3);
    assert!(rig.largest_step(start) < 0.02);
}

#[test]
fn preset_files_are_checked() {
    let folder = Folder::new("checked");
    let path = folder.file("a.toml", "version = 1\nname = \"x\"");
    assert!(Preset::read(&path).is_ok());
    let missing = Preset::read(&folder.0.join("b.toml"));
    assert!(matches!(missing, Err(PresetError::Io { .. })));
    let text =
        "version = 1\nname = \"x\"\n[[blocks]]\neffect = \"gain\"\n[blocks.file]\npath = \"x\"";
    let mut rig = Rig::new();
    let refused = rig.controller.load(&Preset::from_toml(text).unwrap());
    assert_eq!(refused, Err(Error::NoFile("gain")));
}

/// Also if it has fields that this version does not know.
#[test]
fn a_newer_preset_is_called_newer() {
    let text = "version = 4\nname = \"x\"\n[[blocks]]\neffect = \"gain\"\nnew = 1";
    assert_eq!(Preset::from_toml(text), Err(PresetError::Version(4)));
    let old = text.replace("version = 4", "version = 3");
    assert!(matches!(
        Preset::from_toml(&old),
        Err(PresetError::Parse(_))
    ));
}
