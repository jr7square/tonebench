//! Choices that are kept between launches.

use std::{
    cell::Cell,
    fs, io,
    ops::RangeInclusive,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender, channel},
    thread::JoinHandle,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use toml::{Table, Value};
use tonebench_engine::{MidiBinding, SNAPSHOT_COUNT};

use super::files;

/// Buffer sizes offered, in samples.
pub const BUFFERS: [u32; 4] = [64, 128, 256, 512];
/// Input gains offered, in decibels.
pub const INPUT_GAINS: RangeInclusive<f32> = -24.0..=24.0;
/// Output gains offered, in decibels.
pub const OUTPUT_GAINS: RangeInclusive<f32> = -60.0..=12.0;
/// Output gain until the player raises it, quiet enough for any headphones.
pub const FIRST_OUTPUT_GAIN: f32 = -30.0;

/// Name of the set list in the file.
const SET_LIST: &str = "set_list";
/// How often to try to lock the file, and the time in between.
const TRIES: u32 = 200;
const RETRY: Duration = Duration::from_millis(10);

/// Everything that is remembered.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Whether decorative motion is off.
    pub reduced_motion: bool,
    /// Samples per audio callback to ask for.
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
    /// MIDI input and global control mappings.
    pub midi: MidiSettings,
}

/// Global MIDI input and control bindings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MidiSettings {
    /// Selected standalone MIDI input port ID, `"*"` for all ports, or `None` when off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<String>,
    /// Global MIDI channel filter (`1..=16`), or `None` for any channel (Omni).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<u8>,
    /// Whether unmatched Program Change messages load presets from the set list or library.
    pub program_changes_preset: bool,
    /// Global MIDI trigger for tap tempo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tap_tempo: Option<MidiBinding>,
    /// Global MIDI trigger for Snapshot 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_1: Option<MidiBinding>,
    /// Global MIDI trigger for Snapshot 2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_2: Option<MidiBinding>,
    /// Global MIDI trigger for Snapshot 3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_3: Option<MidiBinding>,
    /// Global MIDI trigger for Snapshot 4.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_4: Option<MidiBinding>,
    /// Global MIDI trigger for the previous snapshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev_snapshot: Option<MidiBinding>,
    /// Global MIDI trigger for the next snapshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_snapshot: Option<MidiBinding>,
    /// Global MIDI trigger for the previous preset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev_preset: Option<MidiBinding>,
    /// Global MIDI trigger for the next preset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_preset: Option<MidiBinding>,
}

impl Default for MidiSettings {
    fn default() -> Self {
        Self {
            port: None,
            channel: None,
            program_changes_preset: true,
            tap_tempo: None,
            snapshot_1: None,
            snapshot_2: None,
            snapshot_3: None,
            snapshot_4: None,
            prev_snapshot: None,
            next_snapshot: None,
            prev_preset: None,
            next_preset: None,
        }
    }
}

impl MidiSettings {
    /// Binding for snapshot `index` (`0..SNAPSHOT_COUNT`).
    #[must_use]
    pub fn snapshot(&self, index: usize) -> Option<MidiBinding> {
        match index {
            0 => self.snapshot_1,
            1 => self.snapshot_2,
            2 => self.snapshot_3,
            3 => self.snapshot_4,
            _ => None,
        }
    }

    /// Mutable binding slot for snapshot `index` (`0..SNAPSHOT_COUNT`).
    pub fn snapshot_mut(&mut self, index: usize) -> Option<&mut Option<MidiBinding>> {
        match index {
            0 => Some(&mut self.snapshot_1),
            1 => Some(&mut self.snapshot_2),
            2 => Some(&mut self.snapshot_3),
            3 => Some(&mut self.snapshot_4),
            _ => None,
        }
    }

    fn sanitize(&mut self) {
        self.channel = self.channel.filter(|&ch| (1..=16).contains(&ch));
        for binding in [
            &mut self.tap_tempo,
            &mut self.snapshot_1,
            &mut self.snapshot_2,
            &mut self.snapshot_3,
            &mut self.snapshot_4,
            &mut self.prev_snapshot,
            &mut self.next_snapshot,
            &mut self.prev_preset,
            &mut self.next_preset,
        ] {
            *binding = binding.map(MidiBinding::sanitized);
        }
        debug_assert_eq!(SNAPSHOT_COUNT, 4);
    }
}

/// Choices made on the tuner.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TunerSettings {
    /// Whether tuning is silent.
    pub mute: bool,
}

impl Default for TunerSettings {
    fn default() -> Self {
        Self { mute: true }
    }
}

/// Chosen audio ports, by [`tonebench_audio::Port::id`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortChoice {
    /// Where the guitar is.
    pub input: String,
    /// Left and right output. Absent if only the tuner is wanted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<[String; 2]>,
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
            midi: MidiSettings::default(),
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
        settings.midi.sanitize();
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
    /// Gains to write in place of the current ones, which belong to something else.
    kept_gains: Option<[f32; 2]>,
}

/// Writes in the background, in order.
struct Writer {
    queue: Option<Sender<Settings>>,
    /// How many of the queued settings were dealt with, and what came of it.
    results: Receiver<(usize, Result<(), String>)>,
    /// How many have not been.
    waiting: Cell<usize>,
    /// Whether the last ones could not be written.
    failing: bool,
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
                writer: Some(Writer::start(path, settings.clone())),
                settings,
                problem: None,
                folder,
                kept_gains: None,
            },
            Err(problem) => Self {
                problem: Some(problem),
                folder,
                ..Self::default()
            },
        }
    }

    /// Leaves the saved gains as they are from now on, whatever happens to them here.
    pub fn keep_gains(&mut self) {
        self.kept_gains = Some([self.settings.input_gain, self.settings.output_gain]);
    }

    fn lasting(&self) -> Settings {
        let mut settings = self.settings.clone();
        if let Some([input, output]) = self.kept_gains {
            settings.input_gain = input;
            settings.output_gain = output;
        }
        settings
    }

    /// Writes what has changed in the settings, in the background.
    pub fn save(&self) {
        if let Some(writer) = &self.writer
            && let Some(queue) = &writer.queue
            && queue.send(self.lasting()).is_ok()
        {
            writer.waiting.update(|waiting| waiting + 1);
        }
    }

    /// Whether settings are still being written.
    #[must_use]
    pub fn is_saving(&self) -> bool {
        (self.writer.as_ref()).is_some_and(|writer| writer.waiting.get() > 0)
    }

    /// Why settings could not be written, if that has just begun.
    pub fn take_failure(&mut self) -> Option<String> {
        let writer = self.writer.as_mut()?;
        let mut news = None;
        while let Ok((count, result)) = writer.results.try_recv() {
            writer
                .waiting
                .update(|waiting| waiting.saturating_sub(count));
            let was_failing = std::mem::replace(&mut writer.failing, result.is_err());
            news = result.err().filter(|_| !was_failing).or(news);
        }
        news
    }
}

impl Writer {
    /// `known` is what this application has read.
    fn start(path: PathBuf, mut known: Settings) -> Self {
        let (queue, changed) = channel::<Settings>();
        let (tell, results) = channel();
        let thread = std::thread::spawn(move || {
            while let Ok(mut settings) = changed.recv() {
                let mut count = 1;
                // Only the latest matters.
                while let Ok(newer) = changed.try_recv() {
                    settings = newer;
                    count += 1;
                }
                let result = write(&path, &known, &settings);
                match &result {
                    Ok(()) => known = settings,
                    // Nobody else says so if the application is closing.
                    Err(error) => eprintln!("cannot save {}: {error}", path.display()),
                }
                let _ = tell.send((count, result));
            }
        });
        Self {
            queue: Some(queue),
            results,
            waiting: Cell::new(0),
            failing: false,
            thread: Some(thread),
        }
    }
}

/// Changes in the file what is different between `old` and `new`. The rest stays,
/// because another copy of the application may have written it since.
fn write(path: &Path, old: &Settings, new: &Settings) -> Result<(), String> {
    let table = |settings| {
        let text = toml::to_string(settings).map_err(|error| error.to_string())?;
        text.parse::<Table>().map_err(|error| error.to_string())
    };
    let (old, new) = (table(old)?, table(new)?);
    let _lock = lock(path);
    let mut now = match fs::read_to_string(path) {
        Ok(text) => (text.parse()).map_err(|error: toml::de::Error| error.message().to_owned())?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => old.clone(),
        Err(error) => return Err(error.to_string()),
    };
    merge(&mut now, &old, &new);
    let text = toml::to_string_pretty(&now).map_err(|error| error.to_string())?;
    files::replace(path, &text).map_err(|error| error.to_string())
}

/// Makes the changes from `old` to `new` in a table that may have others.
fn merge(now: &mut Table, old: &Table, new: &Table) {
    for key in old.keys().filter(|key| !new.contains_key(*key)) {
        now.remove(key);
    }
    for (key, value) in new {
        if old.get(key) == Some(value) {
            continue;
        }
        match (now.get_mut(key), old.get(key), value) {
            (Some(Value::Table(now)), Some(Value::Table(old)), Value::Table(new)) => {
                merge(now, old, new);
            }
            (Some(Value::Array(now)), Some(Value::Array(old)), Value::Array(new))
                if key == SET_LIST =>
            {
                *now = merge_lists(now, old, new);
            }
            _ => {
                now.insert(key.clone(), value.clone());
            }
        }
    }
}

/// `new`, without what others have removed since `old` and with what they added.
fn merge_lists(now: &[Value], old: &[Value], new: &[Value]) -> Vec<Value> {
    let removed = |item: &&Value| old.contains(item) && !now.contains(item);
    let added = |item: &&Value| !old.contains(item) && !new.contains(item);
    let kept = new.iter().filter(|item| !removed(item));
    kept.chain(now.iter().filter(added)).cloned().collect()
}

/// Keeps other copies of the application from writing at the same time. The
/// system releases the lock of one that has crashed. After a while it goes on
/// without: the file is still replaced in one piece, and a choice that is not
/// saved is worse than one that another copy may undo.
fn lock(path: &Path) -> Option<fs::File> {
    fs::create_dir_all(path.parent()?).ok()?;
    let mut options = fs::File::options();
    let options = options.create(true).truncate(false).write(true);
    let file = options.open(path.with_extension("lock")).ok()?;
    for _ in 0..TRIES {
        match file.try_lock() {
            Ok(()) => return Some(file),
            Err(fs::TryLockError::WouldBlock) => std::thread::sleep(RETRY),
            Err(fs::TryLockError::Error(_)) => return None,
        }
    }
    None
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
            output: Some(["a:l", "a:r"].map(str::to_owned)),
        });
        store.settings.set_list = vec!["Lead 2.toml".to_owned()];
        store.settings.tuner.mute = false;
        store.save();
        let saved = store.settings.clone();
        drop(store);
        assert_eq!(Store::at(path).settings, saved);
    }

    #[test]
    fn two_applications_do_not_undo_each_others_choices() {
        let folder = tempfile::tempdir().unwrap();
        let open = || Store::at(folder.path().to_owned());
        let names = |names: &[&str]| -> Vec<String> {
            names.iter().map(|name| (*name).to_owned()).collect()
        };
        let mut first = open();
        first.settings.set_list = names(&["A", "B", "C"]);
        first.save();
        drop(first);

        let (mut first, mut second) = (open(), open());
        second.settings.set_list = names(&["C", "A", "New"]);
        second.settings.tuner.mute = false;
        second.settings.input_gain = 3.0;
        second.save();
        drop(second);
        first.settings.output_gain = -20.0;
        first.save();
        // This one does not know what the other has done to the list.
        first.settings.set_list.push("Mine".to_owned());
        first.save();
        drop(first);

        let now = open().settings;
        assert_eq!(now.output_gain, -20.0);
        assert_eq!(now.input_gain, 3.0);
        assert!(!now.tuner.mute);
        let mut list = now.set_list;
        list.sort_unstable();
        assert_eq!(list, ["A", "C", "Mine", "New"]);
    }

    #[test]
    fn a_copy_that_hangs_does_not_keep_others_from_saving() {
        let folder = tempfile::tempdir().unwrap();
        let hanging = lock(&folder.path().join("settings.toml")).unwrap();
        let mut store = Store::at(folder.path().to_owned());
        store.settings.buffer = 256;
        store.save();
        drop(store);
        drop(hanging);
        assert_eq!(Store::at(folder.path().to_owned()).settings.buffer, 256);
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
    fn ports_can_be_chosen_with_or_without_an_output() {
        let read = |text: &str| Settings::from_toml(text).unwrap().ports.unwrap();
        // As earlier versions have written it.
        let both = read("[ports]\ninput = \"a:0\"\noutput = [\"b:0\", \"b:1\"]");
        assert_eq!(both.output, Some(["b:0", "b:1"].map(str::to_owned)));
        let settings = Settings {
            ports: Some(PortChoice {
                output: None,
                ..both
            }),
            ..Settings::default()
        };
        let text = toml::to_string(&settings).unwrap();
        assert_eq!(read(&text), settings.ports.unwrap());
    }

    #[test]
    fn odd_values_cannot_make_it_loud() {
        let settings =
            Settings::from_toml("output_gain = nan\nbuffer = 7\nnew_option = 1").unwrap();
        assert_eq!(settings, Settings::default());
        let settings = Settings::from_toml("output_gain = 90.0").unwrap();
        assert_eq!(settings.output_gain, 12.0);
    }

    #[test]
    fn a_file_from_before_the_tuner_was_simple_still_works() {
        let old = "buffer = 256\n[tuner]\nreference = 432.0\ntuning = \"drop-d\"\nmute = false";
        let settings = Settings::from_toml(old).unwrap();
        assert_eq!(settings.buffer, 256);
        assert!(!settings.tuner.mute);
    }

    #[test]
    fn midi_settings_survive_a_restart_and_sanitize() {
        use tonebench_engine::CcMode;

        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tonebench");
        let mut store = Store::at(path.clone());
        store.settings.midi = MidiSettings {
            port: Some("*".to_owned()),
            channel: Some(4),
            program_changes_preset: false,
            tap_tempo: Some(MidiBinding::Cc {
                channel: None,
                number: 64,
                mode: CcMode::Toggle,
            }),
            snapshot_1: Some(MidiBinding::Program {
                channel: None,
                number: 0,
            }),
            snapshot_4: Some(MidiBinding::Note {
                channel: Some(2),
                number: 48,
            }),
            next_preset: Some(MidiBinding::Cc {
                channel: None,
                number: 80,
                mode: CcMode::Switch,
            }),
            ..MidiSettings::default()
        };
        store.save();
        let saved = store.settings.clone();
        drop(store);
        assert_eq!(Store::at(path).settings, saved);

        // Out-of-range channel is dropped cleanly.
        let bad = "[midi]\nchannel = 99\n";
        assert_eq!(Settings::from_toml(bad).unwrap().midi.channel, None);
    }
}
