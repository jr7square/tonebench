//! Everything that can go in the chain.

use std::path::Path;

use tonebench_dsp::{Descriptor, find_effect};
use tonebench_engine::{Controller, FileKind, Processor, SPLIT, engine_with_files};

/// Effects that are loaded from files.
static FILE_KINDS: &[FileKind] = &[
    FileKind {
        descriptor: &tonebench_captures::EFFECTS[0],
        rings_out: false,
        load: |path, rate| Ok(tonebench_captures::load_nam(path, rate)?),
    },
    FileKind {
        descriptor: &tonebench_captures::EFFECTS[1],
        rings_out: false,
        load: |path, rate| Ok(tonebench_captures::load_cab(path, rate)?),
    },
];

/// What an effect that needs a file needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileNeed {
    /// What the player calls it.
    pub name: &'static str,
    /// File name extension.
    pub extension: &'static str,
}

/// Creates an engine that knows every effect.
#[must_use]
pub fn engine(sample_rate: f32, max_block: usize) -> (Controller, Processor) {
    engine_with_files(sample_rate, max_block, FILE_KINDS)
}

/// All effects.
pub fn all() -> impl Iterator<Item = &'static Descriptor> {
    let from_files = FILE_KINDS.iter().map(|kind| kind.descriptor);
    (tonebench_dsp::effects().chain(from_files)).chain([&SPLIT])
}

/// Finds an effect by identifier.
#[must_use]
pub fn find(id: &str) -> Option<&'static Descriptor> {
    let mut others = FILE_KINDS
        .iter()
        .map(|kind| kind.descriptor)
        .chain([&SPLIT]);
    others.find(|effect| effect.id == id).or(find_effect(id))
}

/// The file an effect needs, if any.
#[must_use]
pub fn file_need(effect: &Descriptor) -> Option<FileNeed> {
    let (name, extension) = match effect.id {
        "nam" => ("capture", "nam"),
        "cab" => ("impulse response", "wav"),
        _ => return None,
    };
    Some(FileNeed { name, extension })
}

/// The effect that uses this kind of file.
#[must_use]
pub fn for_file(path: &Path) -> Option<&'static Descriptor> {
    let extension = path.extension()?;
    let mut kinds = FILE_KINDS.iter().map(|kind| kind.descriptor);
    kinds.find(|effect| {
        file_need(effect).is_some_and(|need| extension.eq_ignore_ascii_case(need.extension))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_effect_can_be_found_by_its_file() {
        for kind in FILE_KINDS {
            let need = file_need(kind.descriptor).unwrap();
            let path = format!("Loud Amp.{}", need.extension.to_uppercase());
            assert_eq!(for_file(Path::new(&path)).unwrap().id, kind.descriptor.id);
            assert_eq!(find(kind.descriptor.id).unwrap().id, kind.descriptor.id);
        }
        assert!(for_file(Path::new("song.mp3")).is_none());
    }
}
