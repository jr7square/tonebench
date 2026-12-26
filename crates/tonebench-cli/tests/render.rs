//! Runs the program the way a player does.

#![allow(clippy::unwrap_used)]

use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
};

const GAIN: &str = "version = 3\nname = 'x'\n[[blocks]]\neffect = 'gain'\nstereo = true\n\
                    params = { gain = 6.0206 }";

/// A new directory, removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("tonebench-cli-{}-{name}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: &str, contents: impl AsRef<[u8]>) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, contents).unwrap();
        path
    }

    /// A tenth of a second in which every channel stays at its own level.
    fn wav(&self, name: &str, channels: &[i16]) -> PathBuf {
        let path = self.0.join(name);
        let spec = hound::WavSpec {
            channels: channels.len() as u16,
            sample_rate: 44_100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&path, spec).unwrap();
        for _ in 0..4410 {
            for level in channels {
                writer.write_sample(*level).unwrap();
            }
        }
        writer.finalize().unwrap();
        path
    }

    fn render(&self, preset: &Path, input: &Path, tail: &str) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_tonebench"));
        command.args(["render", "--tail", tail, "-p"]).arg(preset);
        command.arg("-i").arg(input).arg("-o").arg(self.output());
        command.output().unwrap()
    }

    fn output(&self) -> PathBuf {
        self.0.join("out.wav")
    }

    fn rendered(&self) -> (hound::WavSpec, Vec<f32>) {
        let mut reader = hound::WavReader::open(self.output()).unwrap();
        (
            reader.spec(),
            reader.samples().map(Result::unwrap).collect(),
        )
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn errors(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn list_shows_every_effect_with_its_parameters() {
    let output = Command::new(env!("CARGO_BIN_EXE_tonebench"))
        .arg("list")
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    let others = (tonebench_captures::EFFECTS.iter()).chain([&tonebench_engine::SPLIT]);
    for effect in tonebench_dsp::effects().chain(others) {
        let start = format!("{} ({}", effect.id, effect.name);
        let mut lines = text.lines().skip_while(|line| !line.starts_with(&start));
        assert!(lines.next().is_some(), "{}", effect.id);
        for (line, param) in lines.zip(effect.params) {
            assert!(line.starts_with(&format!("  {} ", param.id)), "{line}");
        }
    }
}

#[test]
fn render_keeps_channels_level_length_and_rate() {
    let folder = Folder::new("render");
    let preset = folder.file("p.toml", GAIN);
    let input = folder.wav("in.wav", &[16_384, -8_192]);
    let output = folder.render(&preset, &input, "0.1");
    assert!(output.status.success(), "{}", errors(&output));
    let (spec, out) = folder.rendered();
    assert_eq!((spec.channels, spec.sample_rate), (2, 44_100));
    assert_eq!(out.len(), 2 * (4410 + 4410));
    // Settings apply from the first sample on.
    assert!((out[0] - 1.0).abs() < 1e-3 && (out[1] + 0.5).abs() < 1e-3);
    assert!(out[2 * 4410..].iter().all(|x| x.abs() < 1e-3));
}

#[test]
fn a_mono_file_plays_on_both_sides() {
    let folder = Folder::new("mono");
    let preset = folder.file("p.toml", GAIN);
    let input = folder.wav("in.wav", &[8_192]);
    let output = folder.render(&preset, &input, "0");
    assert!(output.status.success(), "{}", errors(&output));
    let (spec, out) = folder.rendered();
    assert_eq!((spec.channels, out.len()), (2, 2 * 4410));
    assert!(out.iter().all(|x| (x - 0.5).abs() < 1e-3));
}

#[test]
fn a_missing_capture_is_reported_and_the_rest_plays() {
    let folder = Folder::new("missing");
    let text = format!("{GAIN}\n[[blocks]]\neffect = 'nam'\nstereo = true\nfile.path = 'gone.nam'");
    let preset = folder.file("p.toml", text);
    let input = folder.wav("in.wav", &[8_192, 0]);
    let output = folder.render(&preset, &input, "0");
    assert!(output.status.success(), "{}", errors(&output));
    let errors = errors(&output);
    assert!(
        errors.contains("block 2 (nam)") && errors.contains("not found"),
        "{errors}"
    );
    assert!((folder.rendered().1[0] - 0.5).abs() < 1e-3);
}

#[test]
fn bad_input_is_explained() {
    let folder = Folder::new("bad");
    let preset = folder.file("good.toml", GAIN);
    let input = folder.wav("good.wav", &[0, 0]);
    let with_rate = |rate: u32| {
        let mut bytes = std::fs::read(&input).unwrap();
        bytes[24..28].copy_from_slice(&rate.to_le_bytes());
        // Bytes per second, which has to match.
        bytes[28..32].copy_from_slice(&(4 * rate).to_le_bytes());
        folder.file(&format!("rate-{rate}.wav"), bytes)
    };
    let missing = folder.0.join("missing");
    let newer = GAIN.replace("version = 3", "version = 9\nnew = 1");
    let cases = [
        (&preset, &missing, "0", "cannot read"),
        (&preset, &preset, "0", "cannot read"),
        (&preset, &with_rate(0), "0", "sample rate"),
        (&preset, &with_rate(1_000_000_000), "0", "sample rate"),
        (
            &preset,
            &folder.wav("surround.wav", &[0; 3]),
            "0",
            "3 channels",
        ),
        (&preset, &input, "601", "expected 0 to 600 seconds"),
        (&preset, &input, "nan", "expected 0 to 600 seconds"),
        (&missing, &input, "0", "cannot use"),
        (&input, &input, "0", "cannot use"),
        (&folder.file("newer.toml", newer), &input, "0", "version 9"),
        (
            &folder.file("odd.toml", GAIN.replace("'gain'", "'nope'")),
            &input,
            "0",
            "`nope`",
        ),
    ];
    for (preset, input, tail, expected) in cases {
        let output = folder.render(preset, input, tail);
        let errors = errors(&output);
        assert!(!output.status.success(), "{expected}");
        assert!(errors.contains(expected), "{expected}: {errors}");
        assert!(!errors.contains("panicked"), "{errors}");
        assert!(!folder.output().exists(), "{expected}");
    }
}
