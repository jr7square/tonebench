//! Choices that are kept between launches.

use std::{
    fs, io,
    ops::RangeInclusive,
    path::PathBuf,
    sync::mpsc::{Sender, channel},
    thread::JoinHandle,
};

use serde::{Deserialize, Serialize};

use super::{files, tuning::TUNINGS};

/// Buffer sizes offered, in samples.
pub const BUFFERS: [u32; 4] = [64, 128, 256, 512];
/// Input gains offered, in decibels.
pub const INPUT_GAINS: RangeInclusive<f32> = -24.0..=24.0;
/// Output gains offered, in decibels.
pub const OUTPUT_GAINS: RangeInclusive<f32> = -60.0..=12.0;
/// Reference pitches offered, in Hz.
pub const REFERENCES: RangeInclusive<f32> = 430.0..=450.0;
/// Output gain until the player raises it, quiet enough for any headphones.
pub const FIRST_OUTPUT_GAIN: f32 = -30.0;

/// Everything that is remembered.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Whether decorative motion is off.
    pub reduced_motion: bool,
    /// Samples per audio callback to ask the server for.
    pub buffer: u32,
    /// Gain before the chain in decibels.
    pub input_gain: f32,
    /// Gain after the chain in decibels.
    pub output_gain: f32,
    /// Where to record and play. Absent until the player has chosen.
    pub ports: Option<PortChoice>,
    /// Where the last capture or impulse response was.
    pub files: Option<PathBuf>,
    /// File names of the presets to step through while playing, in order. Those
    /// that do not exist are passed over.
    pub set_list: Vec<String>,
    /// How the tuner is set.
    pub tuner: TunerSettings,
}

/// Choices made on the tuner.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TunerSettings {
    /// Frequency of the A above middle C in Hz.
    pub reference: f32,
    /// Which strings are expected, as [`super::tuning::Tuning::id`].
    pub tuning: String,
    /// Whether tuning is silent.
    pub mute: bool,
}

impl Default for TunerSettings {
    fn default() -> Self {
        Self {
            reference: 440.0,
            tuning: TUNINGS[0].id.to_owned(),
            mute: true,
        }
    }
}

/// Chosen audio ports, by [`tonebench_audio::Port::id`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortChoice {
    /// Where the guitar is.
    pub input: String,
    /// Left and right output.
    pub output: [String; 2],
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            reduced_motion: false,
            buffer: 128,
            input_gain: 0.0,
            output_gain: FIRST_OUTPUT_GAIN,
            ports: None,
            files: None,
            set_list: Vec::new(),
            tuner: TunerSettings::default(),
        }
    }
}

impl Settings {
    fn from_toml(text: &str) -> Result<Self, toml::de::Error> {
        let mut settings: Self = toml::from_str(text)?;
        if !BUFFERS.contains(&settings.buffer) {
            settings.buffer = Self::default().buffer;
        }
        let limit = |gain: f32, range: RangeInclusive<f32>, otherwise| {
            if gain.is_finite() {
                gain.clamp(*range.start(), *range.end())
            } else {
                otherwise
            }
        };
        settings.input_gain = limit(settings.input_gain, INPUT_GAINS, 0.0);
        settings.output_gain = limit(settings.output_gain, OUTPUT_GAINS, FIRST_OUTPUT_GAIN);
        settings.tuner.reference = limit(settings.tuner.reference, REFERENCES, 440.0);
        Ok(settings)
    }
}

/// Settings and the file they live in.
#[derive(Default)]
pub struct Store {
    /// Current values. Call [`Store::save`] after changing them.
    pub settings: Settings,
    /// Why the file could not be read, in which case it is left alone.
    pub problem: Option<String>,
    /// Where the application keeps everything. Nothing is kept without it.
    pub folder: Option<PathBuf>,
    writer: Option<Writer>,
}

/// Writes in the background, in order.
struct Writer {
    queue: Option<Sender<String>>,
    thread: Option<JoinHandle<()>>,
}

impl Store {
    /// Reads the player's settings.
    #[must_use]
    pub fn open() -> Self {
        files::config_folder().map_or_else(Self::default, Self::at)
    }

    /// Reads the settings in this folder.
    #[must_use]
    pub fn at(folder: PathBuf) -> Self {
        let path = folder.join("settings.toml");
        let folder = Some(folder);
        let read = match fs::read_to_string(&path) {
            Ok(text) => Settings::from_toml(&text).map_err(|error| error.message().to_owned()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(error) => Err(error.to_string()),
        };
        match read {
            Ok(settings) => Self {
                settings,
                problem: None,
                folder,
                writer: Some(Writer::start(path)),
            },
            Err(problem) => Self {
                problem: Some(problem),
                folder,
                ..Self::default()
            },
        }
    }

    /// Writes the settings in the background.
    pub fn save(&self) {
        if let Some(queue) = self
            .writer
            .as_ref()
            .and_then(|writer| writer.queue.as_ref())
            && let Ok(text) = toml::to_string_pretty(&self.settings)
        {
            // The writer only stops when this store is dropped.
            let _ = queue.send(text);
        }
    }
}

impl Writer {
    fn start(path: PathBuf) -> Self {
        let (queue, texts) = channel::<String>();
        let thread = std::thread::spawn(move || {
            while let Ok(mut text) = texts.recv() {
                // Only the latest matters.
                while let Ok(newer) = texts.try_recv() {
                    text = newer;
                }
                if let Err(error) = files::replace(&path, &text) {
                    eprintln!("cannot save {}: {error}", path.display());
                }
            }
        });
        Self {
            queue: Some(queue),
            thread: Some(thread),
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.queue = None;
        if let Some(thread) = self.thread.take() {
            // Finish writing before the process ends.
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survive_a_restart() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tonebench");
        let mut store = Store::at(path.clone());
        assert_eq!(store.settings, Settings::default());
        store.settings.buffer = 256;
        store.settings.ports = Some(PortChoice {
            input: "Interface: \"X\":capture_AUX1".to_owned(),
            output: ["a:l", "a:r"].map(str::to_owned),
        });
        store.settings.set_list = vec!["Lead 2.toml".to_owned()];
        store.settings.tuner.tuning = "dadgad".to_owned();
        store.save();
        let saved = store.settings.clone();
        drop(store);
        assert_eq!(Store::at(path).settings, saved);
    }

    #[test]
    fn an_unreadable_file_is_left_alone() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.toml");
        fs::write(&path, "buffer = \"a lot\"").unwrap();
        let mut store = Store::at(folder.path().to_owned());
        assert!(store.problem.is_some());
        store.settings.buffer = 64;
        store.save();
        drop(store);
        assert_eq!(fs::read_to_string(path).unwrap(), "buffer = \"a lot\"");
    }

    #[test]
    fn odd_values_cannot_make_it_loud() {
        let settings =
            Settings::from_toml("output_gain = nan\nbuffer = 7\nnew_option = 1").unwrap();
        assert_eq!(settings, Settings::default());
        let settings = Settings::from_toml("output_gain = 90.0").unwrap();
        assert_eq!(settings.output_gain, 12.0);
        let settings = Settings::from_toml("[tuner]\nreference = 4400.0").unwrap();
        assert_eq!(settings.tuner.reference, 450.0);
        assert!(settings.tuner.mute);
    }
}
