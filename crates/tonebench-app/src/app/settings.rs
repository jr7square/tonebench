//! Choices that are kept between launches.

use std::{
    fs, io,
    path::PathBuf,
    sync::mpsc::{Sender, channel},
    thread::JoinHandle,
};

use serde::{Deserialize, Serialize};

use super::files::{self, Overwrite};

/// Buffer sizes offered, in samples.
pub const BUFFERS: [u32; 4] = [64, 128, 256, 512];
/// Output level range in decibels. The bottom is silence.
pub const LEVELS: std::ops::RangeInclusive<f32> = -60.0..=0.0;
/// Output level until the player raises it, quiet enough for any headphones.
pub const FIRST_LEVEL: f32 = -36.0;

/// Everything that is remembered.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Whether decorative motion is off.
    pub reduced_motion: bool,
    /// Samples per audio callback to ask the server for.
    pub buffer: u32,
    /// Output level in decibels.
    pub level: f32,
    /// Where to record and play. Absent until the player has chosen.
    pub ports: Option<PortChoice>,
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
            level: FIRST_LEVEL,
            ports: None,
        }
    }
}

impl Settings {
    fn from_toml(text: &str) -> Result<Self, toml::de::Error> {
        let mut settings: Self = toml::from_str(text)?;
        if !BUFFERS.contains(&settings.buffer) {
            settings.buffer = Self::default().buffer;
        }
        settings.level = if settings.level.is_finite() {
            settings.level.clamp(*LEVELS.start(), *LEVELS.end())
        } else {
            FIRST_LEVEL
        };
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
        files::config_folder().map_or_else(Self::default, |folder| {
            Self::at(folder.join("settings.toml"))
        })
    }

    fn at(path: PathBuf) -> Self {
        let read = match fs::read_to_string(&path) {
            Ok(text) => Settings::from_toml(&text).map_err(|error| error.message().to_owned()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(error) => Err(error.to_string()),
        };
        match read {
            Ok(settings) => Self {
                settings,
                problem: None,
                writer: Some(Writer::start(path)),
            },
            Err(problem) => Self {
                problem: Some(problem),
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
                if let Err(error) = files::write(&path, &text, &Overwrite::Always) {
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
        let path = folder.path().join("tonebench/settings.toml");
        let mut store = Store::at(path.clone());
        assert_eq!(store.settings, Settings::default());
        store.settings.buffer = 256;
        store.settings.ports = Some(PortChoice {
            input: "Interface: \"X\":capture_AUX1".to_owned(),
            output: ["a:l", "a:r"].map(str::to_owned),
        });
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
        let mut store = Store::at(path.clone());
        assert!(store.problem.is_some());
        store.settings.buffer = 64;
        store.save();
        drop(store);
        assert_eq!(fs::read_to_string(path).unwrap(), "buffer = \"a lot\"");
    }

    #[test]
    fn odd_values_cannot_make_it_loud() {
        let settings = Settings::from_toml("level = nan\nbuffer = 7\nnew_option = 1").unwrap();
        assert_eq!(settings, Settings::default());
        assert_eq!(Settings::from_toml("level = 40.0").unwrap().level, 0.0);
    }
}
