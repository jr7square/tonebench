//! Draws every state of the preset library into PNG files.
//!
//! `cargo run --example render_library -- FOLDER`

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use eframe::egui::{Event, Key, Modifiers, Pos2, pos2, vec2};
use tonebench_app::app::{
    offscreen::{Gpu, Harness, save},
    settings::Store,
};
use tonebench_engine::{Preset, PresetBlock, PresetFile};

const SIZE: [u32; 2] = [1920, 1200];
const SCALE: f32 = 1.6;

const PRESETS: [(&str, &[&str]); 9] = [
    ("Intro Swell", &["compressor", "gain", "delay", "reverb"]),
    ("Verse Clean", &["compressor", "chorus", "reverb"]),
    (
        "Chorus Crunch",
        &["gate", "overdrive", "nam", "cab", "reverb"],
    ),
    (
        "Solo",
        &[
            "gate",
            "compressor",
            "wah",
            "overdrive",
            "nam",
            "cab",
            "delay",
            "reverb",
            "eq",
        ],
    ),
    ("Ambient Pad", &["compressor", "phaser", "delay", "reverb"]),
    ("Bedroom Lead", &["distortion", "nam", "cab"]),
    ("Funk", &["compressor", "wah", "phaser", "eq"]),
    ("Fuzz Wall", &["fuzz", "nam", "cab"]),
    (
        "A preset with a really long name that will never fit into the space there is",
        &["tremolo"],
    ),
];

struct Scene {
    harness: Harness,
    gpu: Gpu,
    out: PathBuf,
}

impl Scene {
    fn new(library: &Path, out: &Path, size: [u32; 2]) -> Result<Self> {
        let mut harness = Harness::with_store(size, SCALE, Store::at(library.to_owned()));
        harness.settle()?;
        Ok(Self {
            harness,
            gpu: Gpu::new(size, SCALE)?,
            out: out.to_owned(),
        })
    }

    fn key(&mut self, modifiers: Modifiers, key: Key) -> Result<()> {
        self.harness.press(modifiers, key);
        self.harness.settle()
    }

    fn write(&mut self, text: &str) -> Result<()> {
        self.harness.event(Event::Text(text.to_owned()));
        self.harness.settle()
    }

    fn picture(&mut self, name: &str) -> Result<()> {
        save(
            &self.gpu,
            &mut self.harness,
            &self.out.join(format!("{name}.png")),
        )
    }

    fn find(&self, label: &str) -> Result<Pos2> {
        let mut nodes = self.harness.nodes.iter();
        let node = nodes.find(|(_, node)| node.label() == Some(label));
        let bounds = node.and_then(|(_, node)| node.bounds());
        let bounds = bounds.with_context(|| format!("no {label}"))?;
        let min = pos2(bounds.x0 as f32, bounds.y0 as f32);
        Ok(min.lerp(pos2(bounds.x1 as f32, bounds.y1 as f32), 0.5))
    }
}

fn main() -> Result<()> {
    let out = PathBuf::from(std::env::args_os().nth(1).context("which folder?")?);
    fs::create_dir_all(&out)?;
    let folder = tempfile::tempdir()?;
    let mut scene = Scene::new(folder.path(), &out, SIZE)?;
    scene.key(Modifiers::NONE, Key::P)?;
    scene.picture("empty")?;
    drop(scene);

    let presets = folder.path().join("presets");
    fs::create_dir_all(&presets)?;
    for (name, effects) in PRESETS {
        let block = |effect: &&str| PresetBlock {
            effect: (*effect).to_owned(),
            file: matches!(*effect, "nam" | "cab").then(|| PresetFile {
                path: folder.path().join("captures/Amp"),
                sha256: None,
            }),
            ..PresetBlock::default()
        };
        let preset = Preset::new(name, effects.iter().map(block).collect());
        preset.write(&presets.join(format!("{}.toml", &name[..name.len().min(20)])))?;
    }
    fs::write(presets.join("Old Rig.toml"), "version = 1\nname = [")?;
    fs::write(
        folder.path().join("settings.toml"),
        "set_list = [\"Intro Swell.toml\", \"Verse Clean.toml\", \"Chorus Crunch.toml\", \"Solo.toml\"]",
    )?;

    let mut scene = Scene::new(folder.path(), &out, SIZE)?;
    scene.key(Modifiers::NONE, Key::PageDown)?;
    scene.key(Modifiers::NONE, Key::PageDown)?;
    scene.picture("bar")?;
    // Edit the first control.
    for key in [Key::ArrowRight, Key::Tab, Key::ArrowUp, Key::ArrowUp] {
        scene.key(Modifiers::NONE, key)?;
    }
    scene.key(Modifiers::NONE, Key::P)?;
    scene.picture("library")?;
    let row = scene.find("Intro Swell")?;
    scene.harness.move_to(row);
    scene.harness.frame();
    scene.harness.button(row, true);
    scene.harness.frame();
    for step in 1..=12 {
        scene.harness.move_to(row + vec2(3.0, 9.5 * step as f32));
        scene.harness.frame();
    }
    scene.harness.settle()?;
    scene.picture("dragging")?;
    scene.harness.button(row + vec2(3.0, 114.0), false);
    scene.harness.settle()?;
    scene.key(Modifiers::NONE, Key::F2)?;
    scene.picture("renaming")?;
    scene.write("Solo")?;
    scene.key(Modifiers::NONE, Key::Enter)?;
    scene.picture("renaming_taken")?;
    scene.key(Modifiers::NONE, Key::Escape)?;
    scene.write("zzz")?;
    scene.picture("no_match")?;
    scene.key(Modifiers::COMMAND, Key::A)?;
    scene.write("fu")?;
    scene.key(Modifiers::NONE, Key::ArrowDown)?;
    scene.picture("search")?;
    scene.key(Modifiers::COMMAND, Key::Delete)?;
    scene.picture("deleted")?;
    scene.key(Modifiers::NONE, Key::Escape)?;
    scene.key(Modifiers::NONE, Key::PageDown)?;
    scene.picture("edits_kept")?;
    scene.key(Modifiers::NONE, Key::P)?;
    scene.harness.settle()?;
    // To the end of the list.
    for _ in 0..3 {
        scene.key(Modifiers::NONE, Key::PageDown)?;
    }
    let heading = scene.find("Recently deleted (1)")?;
    scene.harness.move_to(heading);
    scene.harness.button(heading, true);
    scene.harness.frame();
    scene.harness.button(heading, false);
    scene.harness.settle()?;
    for _ in 0..3 {
        scene.key(Modifiers::NONE, Key::PageDown)?;
    }
    scene.key(Modifiers::NONE, Key::ArrowUp)?;
    scene.picture("end_of_list")?;
    scene.key(Modifiers::NONE, Key::Escape)?;
    scene.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::S)?;
    scene.picture("save_as")?;
    scene.key(Modifiers::COMMAND, Key::A)?;
    scene.write("funk")?;
    scene.key(Modifiers::NONE, Key::Enter)?;
    scene.picture("save_as_taken")?;
    scene.key(Modifiers::NONE, Key::Escape)?;
    scene.key(Modifiers::NONE, Key::F1)?;
    scene.picture("help")?;
    drop(scene);

    // As small as the window gets.
    let mut scene = Scene::new(folder.path(), &out, [1216, 768])?;
    scene.key(Modifiers::NONE, Key::PageUp)?;
    scene.key(Modifiers::NONE, Key::P)?;
    scene.picture("small")?;
    Ok(())
}
