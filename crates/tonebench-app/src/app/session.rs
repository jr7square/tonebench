//! The document being edited: the chain, its history, and the engine that plays it.
//!
//! Edits change the chain at once and never fail because the engine is busy.
//! [`Session::sync_engine`] then brings the engine to the same state, however
//! many attempts that takes, so nothing is lost and only the latest value of a
//! moving control is sent.

#[cfg(test)]
mod tests;

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
};

use serde::de::Error as _;
use tonebench_dsp::Descriptor;
use tonebench_engine::{
    BlockFile, BlockId, Controller, Error, FileStatus, Lane, Levels, MAX_BLOCKS, MAX_DEPTH,
    MidiBinding, Place, Preset, PresetBlock, PresetBlockState, PresetError, PresetFile,
    PresetSnapshot, SNAPSHOT_COUNT, SPLIT, Side,
};

use super::{
    effects,
    lanes::{self, Fix, Routed},
    notes::{self, Note, Synced},
    value,
};
use crate::motion::Notch;

/// Most undo steps kept.
const HISTORY: usize = 256;
/// Travel closer than this to a known value means that value, so that undoing a
/// turn by hand or resetting a knob is exact.
const SNAP: f32 = 1e-5;
/// Tempos that can be chosen, in beats per minute.
pub const TEMPOS: std::ops::RangeInclusive<f32> = 30.0..=300.0;
/// Tempo of a new preset, and of old ones without a tempo.
pub const DEFAULT_TEMPO: f32 = 120.0;

/// A block as the player wants it.
#[derive(Clone, Debug)]
pub struct Block {
    /// Identifies the block, also across undo and before the engine has it.
    pub id: BlockId,
    /// The path it is directly in.
    pub lane: Lane,
    /// What it does.
    pub effect: &'static Descriptor,
    /// Parameter values, in descriptor order.
    pub values: Vec<f32>,
    /// Note lengths of parameters that follow the tempo, in descriptor order.
    pub notes: Vec<Option<Note>>,
    /// Whether it is switched off.
    pub bypassed: bool,
    /// Whether left and right stay apart, instead of being joined into one.
    /// Means nothing for a split.
    pub stereo: bool,
    /// The capture or impulse response it uses.
    pub file: Option<ChosenFile>,
    /// Optional MIDI message that switches or toggles this block's bypass.
    pub midi_bypass: Option<MidiBinding>,
}

/// A file as chosen on one occasion. Choosing it again makes another, because
/// its contents may have changed.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ChosenFile {
    /// Where it is.
    pub path: PathBuf,
    choice: u64,
}

impl Block {
    fn new(id: BlockId, effect: &'static Descriptor) -> Self {
        Self {
            id,
            lane: Lane::Main,
            effect,
            notes: vec![None; effect.params.len()],
            values: effect.params.iter().map(|spec| spec.default).collect(),
            bypassed: false,
            stereo: false,
            file: None,
            midi_bypass: None,
        }
    }

    /// Where its knobs point.
    pub fn travels(&self) -> Vec<f32> {
        let params = self.effect.params.iter().zip(&self.values);
        params.map(|(spec, value)| spec.to_travel(*value)).collect()
    }

    /// How far a wheel notch turns its knobs. For one that follows the tempo, that is
    /// to the next note length.
    pub fn notches(&self, tempo: f32) -> Vec<Notch> {
        let params = self.effect.params.iter().zip(&self.values);
        params
            .zip(&self.notes)
            .map(|((spec, value), note)| match note {
                Some(note) => notes::notch(spec, *note, tempo),
                None => value::notch(spec, *value),
            })
            .collect()
    }

    /// Where its knobs point on new gear.
    pub fn default_travels(&self) -> Vec<f32> {
        let params = self.effect.params.iter();
        params.map(|spec| spec.to_travel(spec.default)).collect()
    }

    /// Works out the values that follow the tempo.
    fn retune(&mut self, tempo: f32) {
        for ((value, note), spec) in (self.values.iter_mut())
            .zip(&self.notes)
            .zip(self.effect.params)
        {
            if let Some(note) = note {
                *value = notes::sync(spec, *note, tempo).value;
            }
        }
    }

    /// Whether it is the same apart from its identity and place.
    fn sounds_like(&self, other: &Self) -> bool {
        self.effect.id == other.effect.id
            && self.values == other.values
            && self.notes == other.notes
            && self.bypassed == other.bypassed
            && self.stereo == other.stereo
            && self.file == other.file
            && self.midi_bypass == other.midi_bypass
    }
}

/// Saved bypass, knob values, and note lengths for one block inside a snapshot.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockScene {
    /// Whether the block is switched off.
    pub bypassed: bool,
    /// Parameter values, in descriptor order.
    pub values: Vec<f32>,
    /// Note lengths of parameters that follow the tempo, in descriptor order.
    pub notes: Vec<Option<Note>>,
}

impl BlockScene {
    fn from_block(block: &Block) -> Self {
        Self {
            bypassed: block.bypassed,
            values: block.values.clone(),
            notes: block.notes.clone(),
        }
    }
}

/// One of the four snapshots (scenes) inside a preset.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    /// Display name, or empty to show the slot number (`1`..`4`).
    pub name: String,
    /// Beats per minute for this snapshot.
    pub tempo: f32,
    /// Saved state of each block in the chain, keyed by [`BlockId`].
    pub blocks: BTreeMap<BlockId, BlockScene>,
}

impl Scene {
    fn capture(chain: &[Block], tempo: f32, name: String) -> Self {
        let blocks = chain
            .iter()
            .map(|block| (block.id, BlockScene::from_block(block)))
            .collect();
        Self {
            name,
            tempo,
            blocks,
        }
    }
}

impl PartialEq for Block {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.lane == other.lane && self.sounds_like(other)
    }
}

impl Routed for Block {
    fn id(&self) -> BlockId {
        self.id
    }

    fn lane(&self) -> Lane {
        self.lane
    }

    fn is_split(&self) -> bool {
        self.effect.id == SPLIT.id
    }
}

/// Everything that undo restores and presets save.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    /// The chain, from input to output. A split is followed by its lane A and
    /// then its lane B.
    chain: Vec<Block>,
    tempo: f32,
    /// Index of the active snapshot (`0..SNAPSHOT_COUNT`).
    active_scene: usize,
    /// Up to four saved snapshots within the preset.
    scenes: [Option<Box<Scene>>; SNAPSHOT_COUNT],
}

impl Snapshot {
    /// Whether it is the same music, even if blocks were removed and added
    /// again in the meantime.
    fn sounds_like(&self, other: &Self) -> bool {
        let lane = |chain: &[Block], lane| match lane {
            Lane::Main => None,
            Lane::Branch(split, side) => Some((lanes::find(chain, split), side)),
        };
        let same_chain = self.tempo == other.tempo
            && self.active_scene == other.active_scene
            && self.chain.len() == other.chain.len()
            && (self.chain.iter().zip(&other.chain)).all(|(a, b)| {
                a.sounds_like(b) && lane(&self.chain, a.lane) == lane(&other.chain, b.lane)
            });
        if !same_chain {
            return false;
        }
        self.scenes
            .iter()
            .zip(&other.scenes)
            .all(|(a, b)| match (a, b) {
                (None, None) => true,
                (Some(a), Some(b)) => {
                    a.name == b.name
                        && a.tempo == b.tempo
                        && (self.chain.iter().zip(&other.chain))
                            .all(|(ba, bb)| a.blocks.get(&ba.id) == b.blocks.get(&bb.id))
                }
                _ => false,
            })
    }
}

impl Snapshot {
    /// Whether nothing but the tempo and what follows it has changed.
    pub fn differs_only_in_tempo(&self, other: &Self) -> bool {
        let mut retuned = self.clone();
        retuned.tempo = other.tempo;
        for block in &mut retuned.chain {
            block.retune(other.tempo);
        }
        self.tempo != other.tempo && retuned == *other
    }
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            chain: Vec::new(),
            tempo: DEFAULT_TEMPO,
            active_scene: 0,
            scenes: std::array::from_fn(|_| None),
        }
    }
}

/// An editable chain connected to an engine.
pub struct Session {
    controller: Controller,
    /// How many identifiers have been given out. The engine's own come too
    /// late: a busy engine would leave a new block without one, and undoing a
    /// removal would change it.
    ids: u32,
    now: Snapshot,
    /// How things were at the end of the last undo step.
    committed: Snapshot,
    saved: Snapshot,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// The engine's identifiers by ours.
    links: HashMap<BlockId, BlockId>,
    choices: u64,
    /// Expected contents of chosen files, by choice.
    hashes: HashMap<u64, String>,
    /// Choices whose contents turned out to be different.
    changed: HashSet<u64>,
    /// The choice the engine has for each of our blocks.
    loaded: HashMap<BlockId, u64>,
    /// Whether files the engine was sent have yet to be checked.
    loading: bool,
    /// Input and output gain in decibels.
    gains: [f32; 2],
    /// Whether the output is to be silent, and whether the engine knows.
    muted: bool,
    engine_muted: bool,
    /// Whether to replace the engine's chain in one go.
    reload: bool,
    progress: Progress,
}

/// What [`Session::sync_engine`] got done.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Whether the engine was too busy to take everything; call again soon.
    pub busy: bool,
    /// Whether the engine was sent anything.
    pub sent: bool,
    /// Whether effects were taken out of use, to be freed a little later with
    /// [`Session::collect`].
    pub retired: bool,
}

impl Session {
    /// Starts with an empty chain.
    #[must_use]
    pub fn new(controller: Controller) -> Self {
        Self {
            controller,
            ids: 0,
            now: Snapshot::default(),
            committed: Snapshot::default(),
            saved: Snapshot::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            links: HashMap::new(),
            choices: 0,
            hashes: HashMap::new(),
            changed: HashSet::new(),
            loaded: HashMap::new(),
            loading: false,
            gains: [0.0; 2],
            muted: false,
            engine_muted: false,
            reload: false,
            progress: Progress::default(),
        }
    }

    /// Moves to another engine, such as one for a different sample rate. The
    /// chain and its history stay.
    pub fn connect(&mut self, controller: Controller) {
        self.controller = controller;
        self.engine_muted = false;
        self.links.clear();
        self.reload = true;
    }

    /// Sets the gain before the chain and after it, in decibels. They are not
    /// part of the preset or its history.
    pub fn set_gains(&mut self, input: f32, output: f32) {
        self.gains = [input, output];
    }

    /// Silences the output, or lets it be heard again.
    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
    }

    /// Whether the engine has been told to be silent.
    #[cfg(test)]
    pub fn is_muted(&self) -> bool {
        self.engine_muted
    }

    /// Appends what the instrument played since the last call.
    pub fn read_input(&mut self, into: &mut Vec<f32>) {
        self.controller.read_input(into);
    }

    /// Levels since the last call.
    pub fn take_levels(&mut self) -> Levels {
        self.controller.take_levels()
    }

    /// The chain, from input to output. A split is followed by its lane A and
    /// then its lane B.
    #[must_use]
    pub fn chain(&self) -> &[Block] {
        &self.now.chain
    }

    /// The chain and tempo as they are now.
    #[must_use]
    pub fn snapshot(&self) -> &Snapshot {
        &self.now
    }

    /// Finds a block.
    #[must_use]
    pub fn block(&self, id: BlockId) -> Option<&Block> {
        self.chain().iter().find(|block| block.id == id)
    }

    fn block_mut(&mut self, id: BlockId) -> Option<&mut Block> {
        self.now.chain.iter_mut().find(|block| block.id == id)
    }

    /// Position of a block in the list returned by [`Self::chain`].
    #[must_use]
    pub fn index(&self, id: BlockId) -> Option<usize> {
        lanes::find(self.chain(), id)
    }

    /// Whether another block fits.
    #[must_use]
    pub fn has_room(&self) -> bool {
        self.check_room(1).is_ok()
    }

    fn check_room(&self, count: usize) -> Result<(), Error> {
        if self.chain().len() + count > MAX_BLOCKS {
            return Err(Error::ChainFull);
        }
        Ok(())
    }

    /// Whether a block can be added to a lane.
    pub fn check_insert(&self, effect: &Descriptor, lane: Lane) -> Result<(), Error> {
        self.check_room(1)?;
        let height = usize::from(effect.id == SPLIT.id);
        check_depth(lanes::depth(self.chain(), lane) + height)
    }

    /// Whether [`Self::duplicate`] would work.
    pub fn check_duplicate(&self, id: BlockId) -> Result<(), Error> {
        let index = self.index(id).ok_or(Error::UnknownBlock)?;
        self.check_room(lanes::span(self.chain(), index).len())
    }

    /// Whether a block with `height` splits nested in it fits alongside another.
    fn check_height_beside(&self, id: BlockId, height: usize) -> Result<(), Error> {
        if let Some((_, free)) = self.waiting_lane(id) {
            self.check_room(1)?;
            return check_depth(lanes::depth(self.chain(), free) + height);
        }
        self.check_room(2)?;
        let index = self.index(id).ok_or(Error::UnknownBlock)?;
        let height = height.max(lanes::height(self.chain(), index));
        check_depth(lanes::depth(self.chain(), self.chain()[index].lane) + 1 + height)
    }

    /// Whether a pedal can be added alongside a block.
    pub fn check_parallel(&self, id: BlockId) -> Result<(), Error> {
        self.check_height_beside(id, 0)
    }

    /// The empty lane next to a block that has its own lane for itself, and
    /// their split.
    fn waiting_lane(&self, id: BlockId) -> Option<(BlockId, Lane)> {
        let lane = self.block(id)?.lane;
        let Lane::Branch(split, side) = lane else {
            return None;
        };
        let count = |lane| lanes::children(self.chain(), lane).count();
        let free = Lane::Branch(split, lanes::other(side));
        (count(lane) == 1 && count(free) == 0).then_some((split, free))
    }

    /// Reserves an identifier for a block that is about to be inserted.
    pub fn new_id(&mut self) -> BlockId {
        self.ids += 1;
        BlockId::new(self.ids)
    }

    /// Adds a block. An index past the end of its lane means the end.
    pub fn insert(
        &mut self,
        id: BlockId,
        effect: &'static Descriptor,
        to: impl Into<Place>,
    ) -> Result<(), Error> {
        let to = to.into();
        let index = lanes::position(self.chain(), to).ok_or(Error::UnknownBlock)?;
        self.check_insert(effect, to.lane)?;
        let mut block = Block::new(id, effect);
        block.lane = to.lane;
        let state = BlockScene::from_block(&block);
        self.now.chain.insert(index, block);
        for scene in self.now.scenes.iter_mut().flatten() {
            scene.blocks.insert(id, state.clone());
        }
        Ok(())
    }

    /// Removes a block. What is in the lanes of a split stays, in series.
    pub fn remove(&mut self, id: BlockId) {
        let Some(index) = self.index(id) else {
            return;
        };
        let lane = self.now.chain.remove(index).lane;
        for block in &mut self.now.chain {
            if matches!(block.lane, Lane::Branch(split, _) if split == id) {
                block.lane = lane;
            }
        }
        for scene in self.now.scenes.iter_mut().flatten() {
            scene.blocks.remove(&id);
        }
    }

    /// Moves a block, with everything in its lanes, so that it ends up at `to`.
    /// Nothing changes if that is inside itself or does not exist.
    pub fn move_to(&mut self, id: BlockId, to: impl Into<Place>) -> Result<(), Error> {
        let to = to.into();
        let Some(from) = self.index(id) else {
            return Ok(());
        };
        let height = lanes::height(self.chain(), from);
        let span = lanes::span(self.chain(), from);
        let mut rest = self.now.chain.clone();
        let mut moved: Vec<_> = rest.drain(span).collect();
        let Some(index) = lanes::position(&rest, to) else {
            return Ok(());
        };
        check_depth(lanes::depth(&rest, to.lane) + height)?;
        moved[0].lane = to.lane;
        rest.splice(index..index, moved);
        self.now.chain = rest;
        Ok(())
    }

    /// Adds a copy of a block, with everything in its lanes, after it. Returns
    /// the copy.
    pub fn duplicate(&mut self, id: BlockId) -> Result<BlockId, Error> {
        let index = self.index(id).ok_or(Error::UnknownBlock)?;
        self.check_duplicate(id)?;
        let span = lanes::span(self.chain(), index);
        let mut copies = self.chain()[span.clone()].to_vec();
        let names: HashMap<_, _> = (copies.iter())
            .map(|block| (block.id, self.new_id()))
            .collect();
        for copy in &mut copies {
            copy.id = names[&copy.id];
            copy.midi_bypass = None;
            if let Lane::Branch(split, _) = &mut copy.lane
                && let Some(name) = names.get(split)
            {
                *split = *name;
            }
        }
        for copy in &copies {
            let state = BlockScene::from_block(copy);
            for scene in self.now.scenes.iter_mut().flatten() {
                scene.blocks.insert(copy.id, state.clone());
            }
        }
        self.now.chain.splice(span.end..span.end, copies);
        Ok(names[&id])
    }

    /// Adds gear that plays alongside a block. That puts the block, with
    /// everything in its lanes, into lane A of a new split and the new one into
    /// lane B, unless the block already has an empty lane next to it. With
    /// `spread`, the lanes are panned left and right.
    pub fn insert_beside(
        &mut self,
        id: BlockId,
        effect: &'static Descriptor,
        spread: bool,
    ) -> Result<BlockId, Error> {
        self.check_height_beside(id, usize::from(effect.id == SPLIT.id))?;
        let place = lanes::place(self.chain(), id).ok_or(Error::UnknownBlock)?;
        let (split, lane) = match self.waiting_lane(id) {
            Some(waiting) => waiting,
            None => {
                let split = self.new_id();
                self.insert(split, &SPLIT, place)?;
                let lane = Lane::Branch(split, Side::A);
                self.move_to(id, Place { lane, index: 0 })?;
                (split, Lane::Branch(split, Side::B))
            }
        };
        if spread {
            self.set_spread(split, true);
        }
        let new = self.new_id();
        self.insert(new, effect, Place { lane, index: 0 })?;
        Ok(new)
    }

    /// Exchanges the lanes of a split. Levels and panning go with the gear, so
    /// that it sounds the same.
    pub fn swap_lanes(&mut self, id: BlockId) {
        let Some(at) = self.index(id).filter(|at| self.chain()[*at].is_split()) else {
            return;
        };
        let span = lanes::span(self.chain(), at);
        let first_b = lanes::children(self.chain(), Lane::Branch(id, Side::B)).next();
        let first_b = first_b.unwrap_or(span.end);
        self.now.chain[at + 1..span.end].rotate_left(first_b - at - 1);
        for block in &mut self.now.chain[span] {
            if let Lane::Branch(split, side) = &mut block.lane
                && *split == id
            {
                *side = lanes::other(*side);
            }
        }
        for [a, b] in [["level_a", "level_b"], ["pan_a", "pan_b"]] {
            if let (Some(a), Some(b)) = (split_param(a), split_param(b)) {
                self.now.chain[at].values.swap(a, b);
                for scene in self.now.scenes.iter_mut().flatten() {
                    if let Some(state) = scene.blocks.get_mut(&id)
                        && state.values.len() > a.max(b)
                    {
                        state.values.swap(a, b);
                    }
                }
            }
        }
    }

    /// Whether the lanes of a split are panned to opposite sides.
    #[must_use]
    pub fn is_spread(&self, id: BlockId) -> bool {
        let split = self.block(id).filter(|block| block.is_split());
        let pan = |param| Some(split?.values[split_param(param)?]);
        matches!((pan("pan_a"), pan("pan_b")), (Some(a), Some(b)) if a * b < 0.0)
    }

    /// Pans the lanes of a split fully left and right, or both to the middle.
    pub fn set_spread(&mut self, id: BlockId, spread: bool) {
        for (param, side) in [("pan_a", -100.0), ("pan_b", 100.0)] {
            if let Some(param) = split_param(param) {
                self.set_value(id, param, if spread { side } else { 0.0 });
            }
        }
    }

    /// Exchanges a block's effect, keeping its switches and the values of
    /// parameters both effects have, like [`Controller::replace`]. A split can
    /// not be exchanged, because its lanes hold gear.
    pub fn replace(&mut self, id: BlockId, effect: &'static Descriptor) {
        let tempo = self.now.tempo;
        let Some(block) = self.block_mut(id) else {
            return;
        };
        if block.effect.id == effect.id || block.is_split() || effect.id == SPLIT.id {
            return;
        }
        let mut new = Block::new(id, effect);
        new.lane = block.lane;
        new.bypassed = block.bypassed;
        new.stereo = block.stereo;
        new.midi_bypass = block.midi_bypass;
        for (index, spec) in effect.params.iter().enumerate() {
            let old = block.effect.params.iter().position(|p| p.id == spec.id);
            if let Some(old) = old {
                new.values[index] = spec.clamp(block.values[old]);
                new.notes[index] = block.notes[old].filter(|_| notes::can_follow(spec));
            }
        }
        new.retune(tempo);
        let replaced_state = BlockScene::from_block(&new);
        *block = new;
        for scene in self.now.scenes.iter_mut().flatten() {
            if let Some(old) = scene.blocks.get_mut(&id) {
                let mut next = replaced_state.clone();
                next.bypassed = old.bypassed;
                *old = next;
            }
        }
    }

    /// Beats per minute.
    #[must_use]
    pub fn tempo(&self) -> f32 {
        self.now.tempo
    }

    /// Sets the tempo, limited to [`TEMPOS`], and everything that follows it.
    pub fn set_tempo(&mut self, tempo: f32) {
        let tempo = sane_tempo(tempo);
        if tempo != self.now.tempo {
            self.now.tempo = tempo;
            for block in &mut self.now.chain {
                block.retune(tempo);
            }
            self.sync_active_scene();
        }
    }

    /// Takes over a tempo that is not the player's choice here, so it is nothing to
    /// undo or to save.
    pub fn follow_tempo(&mut self, tempo: f32) {
        let tempo = sane_tempo(tempo);
        for state in [&mut self.now, &mut self.committed, &mut self.saved] {
            if state.tempo != tempo {
                state.tempo = tempo;
                for block in &mut state.chain {
                    block.retune(tempo);
                }
            }
        }
    }

    /// The sample rate of the engine.
    #[must_use]
    pub fn sample_rate(&self) -> f32 {
        self.controller.sample_rate()
    }

    /// Whether anything follows the tempo.
    #[must_use]
    pub fn uses_tempo(&self) -> bool {
        (self.chain().iter()).any(|block| block.notes.iter().any(Option::is_some))
    }

    /// The note length a parameter follows, and what became of it.
    #[must_use]
    pub fn note(&self, id: BlockId, param: usize) -> Option<(Note, Synced)> {
        let block = self.block(id)?;
        let note = (*block.notes.get(param)?)?;
        let synced = notes::sync(&block.effect.params[param], note, self.now.tempo);
        Some((note, synced))
    }

    /// Makes a parameter follow the tempo, or stay where it is.
    pub fn set_note(&mut self, id: BlockId, param: usize, note: Option<Note>) {
        let tempo = self.now.tempo;
        if let Some(block) = self.block_mut(id)
            && (block.effect.params.get(param)).is_some_and(notes::can_follow)
        {
            block.notes[param] = note;
            block.retune(tempo);
            self.sync_active_scene_block(id);
        }
    }

    /// Switches a block off or on, updating the active snapshot if snapshots are in use.
    pub fn set_bypassed(&mut self, id: BlockId, bypassed: bool) {
        if let Some(block) = self.block_mut(id) {
            block.bypassed = bypassed;
            self.sync_active_scene_block(id);
        }
    }

    /// Switches a block off or on for live performance (e.g. via MIDI) without
    /// modifying the saved snapshot data.
    pub fn set_bypassed_live(&mut self, id: BlockId, bypassed: bool) {
        if let Some(block) = self.block_mut(id) {
            block.bypassed = bypassed;
        }
    }

    /// Sets or clears the MIDI bypass binding for a block.
    pub fn set_midi_bypass(&mut self, id: BlockId, binding: Option<MidiBinding>) {
        if let Some(block) = self.block_mut(id) {
            block.midi_bypass = binding.map(MidiBinding::sanitized);
        }
    }

    /// Index of the active snapshot (`0..SNAPSHOT_COUNT`).
    #[must_use]
    pub fn active_scene(&self) -> usize {
        self.now.active_scene
    }

    /// Saved snapshot at `index`, if populated.
    #[must_use]
    pub fn scene(&self, index: usize) -> Option<&Scene> {
        self.now.scenes.get(index)?.as_deref()
    }

    /// Whether any snapshot slot has been populated.
    #[must_use]
    pub fn has_scenes(&self) -> bool {
        self.now.scenes.iter().any(Option::is_some)
    }

    /// Switches to snapshot `index` from the UI.
    ///
    /// If snapshots have not been used yet, captures the current board into the
    /// active slot first so nothing is lost. Clicking an empty slot initializes
    /// it from the current board and switches to it.
    pub fn select_scene(&mut self, index: usize, tempo_is_given: bool) {
        if index >= SNAPSHOT_COUNT {
            return;
        }
        let current = self.now.active_scene;
        if index == current {
            if self.now.scenes[index].is_some() {
                self.apply_scene(index, tempo_is_given);
            }
            return;
        }
        // Ensure the slot we are leaving is captured if we are starting snapshots
        // or already editing a populated slot.
        if self.now.scenes[current].is_some() || !self.has_scenes() {
            let name = self.now.scenes[current]
                .as_ref()
                .map(|scene| scene.name.clone())
                .unwrap_or_default();
            self.now.scenes[current] = Some(Box::new(Scene::capture(
                &self.now.chain,
                self.now.tempo,
                name,
            )));
        }
        if self.now.scenes[index].is_none() {
            self.now.scenes[index] = Some(Box::new(Scene::capture(
                &self.now.chain,
                self.now.tempo,
                String::new(),
            )));
            self.now.active_scene = index;
        } else {
            self.now.active_scene = index;
            self.apply_scene(index, tempo_is_given);
        }
    }

    /// Recalls a populated snapshot (e.g. via MIDI). Does not create empty
    /// snapshots or overwrite the slot being left. Returns whether a snapshot
    /// was recalled.
    pub fn recall_scene(&mut self, index: usize, tempo_is_given: bool) -> bool {
        if index >= SNAPSHOT_COUNT || self.now.scenes[index].is_none() {
            return false;
        }
        self.now.active_scene = index;
        self.apply_scene(index, tempo_is_given);
        true
    }

    /// Steps to the previous or next populated snapshot, wrapping around.
    pub fn step_scene(&mut self, step: isize, tempo_is_given: bool) -> Option<usize> {
        let populated: Vec<usize> = self
            .now
            .scenes
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.is_some().then_some(i))
            .collect();
        if populated.is_empty() {
            return None;
        }
        let target = match populated.iter().position(|&i| i == self.now.active_scene) {
            Some(pos) => {
                let len = populated.len() as isize;
                let next = (pos as isize + step).rem_euclid(len) as usize;
                populated[next]
            }
            None => {
                if step >= 0 {
                    populated[0]
                } else {
                    populated[populated.len() - 1]
                }
            }
        };
        if self.recall_scene(target, tempo_is_given) {
            Some(target)
        } else {
            None
        }
    }

    /// Captures the current board into snapshot `index` (keeping its name) and
    /// makes it active.
    pub fn save_scene(&mut self, index: usize) {
        if index >= SNAPSHOT_COUNT {
            return;
        }
        let name = self.now.scenes[index]
            .as_ref()
            .map(|scene| scene.name.clone())
            .unwrap_or_default();
        self.now.scenes[index] = Some(Box::new(Scene::capture(
            &self.now.chain,
            self.now.tempo,
            name,
        )));
        self.now.active_scene = index;
    }

    /// Gives snapshot `index` a display name (creating it from the current board
    /// if empty).
    pub fn rename_scene(&mut self, index: usize, name: String) {
        if index >= SNAPSHOT_COUNT {
            return;
        }
        let trimmed = name.trim().to_owned();
        if let Some(scene) = &mut self.now.scenes[index] {
            scene.name = trimmed;
        } else {
            self.now.scenes[index] = Some(Box::new(Scene::capture(
                &self.now.chain,
                self.now.tempo,
                trimmed,
            )));
        }
    }

    /// Copies snapshot `from` into slot `to`, keeping `to`'s name if it had one.
    pub fn copy_scene(&mut self, from: usize, to: usize) {
        if from >= SNAPSHOT_COUNT || to >= SNAPSHOT_COUNT || from == to {
            return;
        }
        let source = self.now.scenes[from]
            .as_deref()
            .cloned()
            .unwrap_or_else(|| Scene::capture(&self.now.chain, self.now.tempo, String::new()));
        let name = self.now.scenes[to]
            .as_ref()
            .map(|scene| scene.name.clone())
            .unwrap_or_default();
        self.now.scenes[to] = Some(Box::new(Scene { name, ..source }));
    }

    /// Clears snapshot `index`.
    pub fn clear_scene(&mut self, index: usize) {
        if index >= SNAPSHOT_COUNT {
            return;
        }
        self.now.scenes[index] = None;
        if self.now.active_scene == index
            && let Some(other) = self.now.scenes.iter().position(Option::is_some)
        {
            self.now.active_scene = other;
        }
    }

    fn apply_scene(&mut self, index: usize, tempo_is_given: bool) {
        let Some(scene) = self.now.scenes[index].clone() else {
            return;
        };
        if !tempo_is_given {
            self.now.tempo = sane_tempo(scene.tempo);
        }
        let tempo = self.now.tempo;
        for block in &mut self.now.chain {
            if let Some(saved) = scene.blocks.get(&block.id) {
                block.bypassed = saved.bypassed;
                if saved.values.len() == block.effect.params.len() {
                    for ((value, saved_val), spec) in (block.values.iter_mut())
                        .zip(&saved.values)
                        .zip(block.effect.params)
                    {
                        *value = spec.clamp(*saved_val);
                    }
                }
                if saved.notes.len() == block.effect.params.len() {
                    for ((note, saved_note), spec) in (block.notes.iter_mut())
                        .zip(&saved.notes)
                        .zip(block.effect.params)
                    {
                        *note = (*saved_note).filter(|_| notes::can_follow(spec));
                    }
                }
            }
            block.retune(tempo);
        }
    }

    fn sync_active_scene(&mut self) {
        let active = self.now.active_scene;
        if let Some(scene) = &mut self.now.scenes[active] {
            scene.tempo = self.now.tempo;
            for block in &self.now.chain {
                scene.blocks.insert(block.id, BlockScene::from_block(block));
            }
        }
    }

    fn sync_active_scene_block(&mut self, id: BlockId) {
        let active = self.now.active_scene;
        if self.now.scenes[active].is_none() {
            return;
        }
        let state = self.block(id).map(BlockScene::from_block);
        if let (Some(scene), Some(state)) = (&mut self.now.scenes[active], state) {
            scene.blocks.insert(id, state);
        }
    }

    /// Makes a block stereo or mono.
    pub fn set_stereo(&mut self, id: BlockId, stereo: bool) {
        if let Some(block) = self.block_mut(id) {
            block.stereo = stereo;
        }
    }

    /// Chooses the file of a block that needs one.
    pub fn set_file(&mut self, id: BlockId, path: &Path) {
        let file = self.choose(path.to_owned());
        if let Some(block) = self.block_mut(id)
            && effects::file_need(block.effect).is_some()
        {
            block.file = Some(file);
        }
    }

    fn choose(&mut self, path: PathBuf) -> ChosenFile {
        self.choices += 1;
        ChosenFile {
            // Keeps it valid if the working directory changes.
            path: std::path::absolute(&path).unwrap_or(path),
            choice: self.choices,
        }
    }

    /// SHA-256 that a block's file is expected to have, once that is known.
    #[must_use]
    pub fn file_hash(&self, id: BlockId) -> Option<&str> {
        let file = self.block(id)?.file.as_ref()?;
        self.hashes.get(&file.choice).map(String::as_str)
    }

    /// How a block's file is doing, if it has one.
    #[must_use]
    pub fn file_status(&self, id: BlockId) -> Option<FileStatus> {
        let file = self.block(id)?.file.as_ref()?;
        if self.loaded.get(&id) != Some(&file.choice) {
            return Some(FileStatus::Loading);
        }
        let engine = self.links.get(&id)?;
        let mut blocks = self.controller.blocks().iter();
        let block = blocks.find(|block| block.id() == *engine)?;
        let status = block.file()?.status().clone();
        if status == FileStatus::Ready && self.changed.contains(&file.choice) {
            return Some(FileStatus::Changed);
        }
        Some(status)
    }

    /// Sets a parameter, clamped to its range. It no longer follows the tempo.
    pub fn set_value(&mut self, id: BlockId, param: usize, value: f32) {
        if let Some(block) = self.block_mut(id)
            && let Some(spec) = block.effect.params.get(param)
        {
            block.values[param] = spec.clamp(value);
            block.notes[param] = None;
            self.sync_active_scene_block(id);
        }
    }

    /// Sets a parameter from knob travel. One that follows the tempo goes to
    /// the nearest note length.
    pub fn set_travel(&mut self, id: BlockId, param: usize, travel: f32) {
        let Some(block) = self.block(id) else {
            return;
        };
        let Some(spec) = block.effect.params.get(param) else {
            return;
        };
        if block.notes[param].is_some() {
            let note = notes::nearest(spec, spec.from_travel(travel), self.now.tempo);
            if note.is_some() {
                self.set_note(id, param, note);
            }
            return;
        }
        if value::is_switch(spec) {
            self.set_value(id, param, travel.round());
            return;
        }
        let travel = if value::has_detents(spec) {
            spec.to_travel(spec.from_travel(travel).round())
        } else {
            travel
        };
        let before = (self.committed.chain.iter())
            .find(|block| block.id == id && block.effect.params.len() > param)
            .map(|block| block.values[param]);
        let value = [before, Some(spec.default)]
            .into_iter()
            .flatten()
            .find(|value| (spec.to_travel(*value) - travel).abs() < SNAP)
            .unwrap_or_else(|| spec.from_travel(travel));
        self.set_value(id, param, value);
    }

    /// Turns a control one step up or down: a normal one, or a fine one if `by` is
    /// less than [`value::COARSE`]. One that follows the tempo goes to the next note
    /// length.
    pub fn turn(&mut self, id: BlockId, param: usize, by: f32) {
        let Some(block) = self.block(id) else {
            return;
        };
        let (Some(spec), up) = (block.effect.params.get(param), by > 0.0) else {
            return;
        };
        if let Some(note) = block.notes[param] {
            let note = notes::next(spec, note, self.now.tempo, up);
            self.set_note(id, param, Some(note));
        } else if value::is_switch(spec) {
            self.set_value(id, param, f32::from(up));
        } else {
            let fine = by.abs() < value::COARSE;
            let value = value::step(spec, block.values[param], up, fine);
            self.set_value(id, param, value);
        }
    }

    /// Puts a control back to its default, which is a note length if it follows
    /// the tempo.
    pub fn reset(&mut self, id: BlockId, param: usize) {
        let Some(block) = self.block(id) else {
            return;
        };
        let Some(spec) = block.effect.params.get(param) else {
            return;
        };
        if block.notes[param].is_some() {
            let note = notes::first_choice(block.effect, spec, spec.default, self.now.tempo);
            self.set_note(id, param, Some(note));
        } else {
            self.set_value(id, param, spec.default);
        }
    }

    /// Makes everything since the last call one undo step.
    pub fn commit(&mut self) {
        if self.now == self.committed {
            return;
        }
        let before = std::mem::replace(&mut self.committed, self.now.clone());
        self.undo.push(before);
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Whether there is something to undo.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty() || self.now != self.committed
    }

    /// Whether there is something to redo.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty() && self.now == self.committed
    }

    /// Goes back one step.
    pub fn undo(&mut self) {
        self.commit();
        if let Some(previous) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.now, previous));
            self.committed.clone_from(&self.now);
        }
    }

    /// Goes forward again.
    pub fn redo(&mut self) {
        self.commit();
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.now, next));
            self.committed.clone_from(&self.now);
        }
    }

    /// Replaces the chain with a preset and starts a new history. Leaves out pedals
    /// that Tonebench no longer has and returns their names. Nothing changes on error.
    pub fn load(&mut self, preset: &Preset) -> Result<Vec<&'static str>, Error> {
        let mut chain = Vec::new();
        let mut order = Vec::new();
        let tempo = preset.tempo.map_or(DEFAULT_TEMPO, sane_tempo);
        self.read_lane(&preset.blocks, Lane::Main, tempo, &mut chain, &mut order)?;
        let scenes = read_scenes(&preset.snapshots, &chain, &order, tempo)?;
        let active_scene = preset
            .active_snapshot
            .filter(|&i| i < SNAPSHOT_COUNT)
            .unwrap_or(0);
        self.now = Snapshot {
            chain,
            tempo,
            active_scene,
            scenes,
        };
        self.committed.clone_from(&self.now);
        self.saved.clone_from(&self.now);
        self.undo.clear();
        self.redo.clear();
        self.reload = true;
        let mut gone = Vec::new();
        list_retired(&preset.blocks, &mut gone);
        Ok(gone)
    }

    fn read_lane(
        &mut self,
        sources: &[PresetBlock],
        lane: Lane,
        tempo: f32,
        chain: &mut Vec<Block>,
        order: &mut Vec<Option<BlockId>>,
    ) -> Result<(), Error> {
        for source in sources {
            if is_retired(source) {
                order.push(None);
                skip_retired(&source.a, order);
                skip_retired(&source.b, order);
                continue;
            }
            if chain.len() == MAX_BLOCKS {
                return Err(Error::ChainFull);
            }
            let mut block = self.read_block(source)?;
            block.lane = lane;
            check_depth(lanes::depth(chain, lane) + usize::from(block.is_split()))?;
            block.retune(tempo);
            let id = block.id;
            if !block.is_split() && !(source.a.is_empty() && source.b.is_empty()) {
                return Err(invalid(format!("`{}` has no lanes", source.effect)));
            }
            chain.push(block);
            order.push(Some(id));
            self.read_lane(&source.a, Lane::Branch(id, Side::A), tempo, chain, order)?;
            self.read_lane(&source.b, Lane::Branch(id, Side::B), tempo, chain, order)?;
        }
        Ok(())
    }

    fn read_block(&mut self, source: &PresetBlock) -> Result<Block, Error> {
        let effect = effects::find(&source.effect)
            .ok_or_else(|| Error::UnknownEffect(source.effect.clone()))?;
        let mut block = Block::new(self.new_id(), effect);
        block.bypassed = source.bypassed;
        block.stereo = source.stereo;
        block.midi_bypass = source.midi_bypass.map(MidiBinding::sanitized);
        let find = |param: &String| {
            let index = effect.params.iter().position(|spec| spec.id == param);
            index.ok_or_else(|| Error::UnknownParam {
                effect: effect.id,
                param: param.clone(),
            })
        };
        for (param, value) in &source.params {
            let index = find(param)?;
            block.values[index] = effect.params[index].clamp(*value);
        }
        for (param, note) in &source.notes {
            let index = find(param)?;
            if !notes::can_follow(&effect.params[index]) {
                return Err(invalid(format!("`{param}` cannot follow the tempo")));
            }
            let note = note
                .parse()
                .map_err(|error| invalid(format!("`{note}` is {error}")))?;
            block.notes[index] = Some(note);
        }
        if let Some(file) = &source.file {
            if effects::file_need(effect).is_none() {
                return Err(Error::NoFile(effect.id));
            }
            let chosen = self.choose(file.path.clone());
            if let Some(hash) = &file.sha256 {
                self.hashes.insert(chosen.choice, hash.clone());
            }
            block.file = Some(chosen);
        }
        Ok(block)
    }

    /// Captures the chain, tempo, and snapshots as a preset.
    #[must_use]
    pub fn preset(&self, name: &str) -> Preset {
        let mut preset = Preset::new(name, self.write_lane(Lane::Main));
        preset.tempo = Some(self.now.tempo);
        if self.has_scenes() {
            preset.active_snapshot = Some(self.now.active_scene);
            preset.snapshots = self.write_scenes();
        }
        preset
    }

    fn write_scenes(&self) -> Vec<PresetSnapshot> {
        let mut out = Vec::new();
        for (slot, scene) in self.now.scenes.iter().enumerate() {
            let Some(scene) = scene else {
                continue;
            };
            let blocks = self
                .chain()
                .iter()
                .map(|block| {
                    let state = scene
                        .blocks
                        .get(&block.id)
                        .cloned()
                        .unwrap_or_else(|| BlockScene::from_block(block));
                    let params = || block.effect.params.iter().map(|spec| spec.id.to_owned());
                    let notes = params().zip(&state.notes);
                    PresetBlockState {
                        bypassed: state.bypassed,
                        params: params().zip(state.values.iter().copied()).collect(),
                        notes: notes
                            .filter_map(|(param, note)| Some((param, note.as_ref()?.to_string())))
                            .collect(),
                    }
                })
                .collect();
            out.push(PresetSnapshot {
                slot: Some(slot),
                name: scene.name.clone(),
                tempo: Some(scene.tempo),
                blocks,
            });
        }
        out
    }

    fn write_lane(&self, lane: Lane) -> Vec<PresetBlock> {
        let blocks = self.chain().iter().filter(|block| block.lane == lane);
        blocks
            .map(|block| {
                let params = || block.effect.params.iter().map(|spec| spec.id.to_owned());
                let notes = params().zip(&block.notes);
                PresetBlock {
                    effect: block.effect.id.to_owned(),
                    bypassed: block.bypassed,
                    stereo: block.stereo,
                    file: block.file.as_ref().map(|file| PresetFile {
                        path: file.path.clone(),
                        sha256: self.hashes.get(&file.choice).cloned(),
                    }),
                    params: params().zip(block.values.iter().copied()).collect(),
                    notes: notes
                        .filter_map(|(param, note)| Some((param, note.as_ref()?.to_string())))
                        .collect::<BTreeMap<_, _>>(),
                    midi_bypass: block.midi_bypass,
                    a: self.write_lane(Lane::Branch(block.id, Side::A)),
                    b: self.write_lane(Lane::Branch(block.id, Side::B)),
                }
            })
            .collect()
    }

    /// Whether anything differs from what was last saved or loaded.
    #[must_use]
    pub fn is_modified(&self) -> bool {
        !self.now.sounds_like(&self.saved)
    }

    /// Records what has been written to disk, which may be older than the
    /// current state.
    pub fn mark_saved(&mut self, saved: Snapshot) {
        self.saved = saved;
    }

    /// Frees effects the engine has finished with and puts loaded files to
    /// use. Returns whether files are still being loaded.
    pub fn collect(&mut self) -> bool {
        self.controller.collect();
        if self.loading {
            self.check_contents();
            self.loading = self.controller.is_loading();
        }
        self.loading
    }

    /// Learns the contents of files chosen for the first time, and compares
    /// the others with what is expected of them.
    fn check_contents(&mut self) {
        for block in self.controller.blocks() {
            let Some(hash) = block.file().and_then(BlockFile::sha256) else {
                continue;
            };
            let ours = (self.links.iter()).find(|(_, engine)| **engine == block.id());
            if let Some(choice) = ours.and_then(|(ours, _)| self.loaded.get(ours)) {
                let expected = self
                    .hashes
                    .entry(*choice)
                    .or_insert_with(|| hash.to_owned());
                if !expected.eq_ignore_ascii_case(hash) {
                    self.changed.insert(*choice);
                }
            }
        }
    }

    /// Brings the engine to the same state as the chain, or as close as it can
    /// get while the engine is busy.
    pub fn sync_engine(&mut self) -> Result<Progress, Error> {
        self.progress = Progress::default();
        match self.reconcile() {
            Ok(()) => {}
            Err(Error::Busy) => self.progress.busy = true,
            Err(error) => return Err(error),
        }
        Ok(self.progress)
    }

    /// Whether the engine had no room for all changes when last asked.
    #[must_use]
    pub fn is_waiting_for_engine(&self) -> bool {
        self.progress.busy
    }

    /// Whether the engine holds the same chain.
    #[cfg(test)]
    pub fn is_synced(&self) -> bool {
        self.controller.preset_blocks() == engine_view(&self.preset(""))
            && self.gains == [self.controller.input_gain(), self.controller.output_gain()]
    }

    fn sent(&mut self, retired: bool) {
        self.progress.sent = true;
        self.progress.retired |= retired;
    }

    fn reconcile(&mut self) -> Result<(), Error> {
        let [input, output] = self.gains;
        if self.controller.input_gain() != input {
            self.controller.set_input_gain(input)?;
            self.sent(false);
        }
        if self.controller.output_gain() != output {
            self.controller.set_output_gain(output)?;
            self.sent(false);
        }
        if self.engine_muted != self.muted {
            self.controller.set_muted(self.muted)?;
            self.engine_muted = self.muted;
            self.sent(false);
        }
        if self.reload {
            self.controller.load(&self.preset(""))?;
            let ids = self.chain().iter().map(|block| block.id);
            self.links = ids
                .zip(self.controller.blocks().iter().map(|block| block.id()))
                .collect();
            let files = self.chain().iter();
            self.loaded = files
                .filter_map(|block| Some((block.id, block.file.as_ref()?.choice)))
                .collect();
            self.loading = true;
            self.reload = false;
            self.sent(true);
            return Ok(());
        }
        self.reconcile_removals()?;
        self.reconcile_order()?;
        for index in 0..self.chain().len() {
            let block = self.chain()[index].clone();
            let id = self.links[&block.id];
            let find = |controller: &Controller| {
                let mut blocks = controller.blocks().iter();
                blocks.find(|other| other.id() == id).cloned()
            };
            let mut engine = find(&self.controller).ok_or(Error::UnknownBlock)?;
            if engine.effect().id != block.effect.id {
                self.controller.replace(id, block.effect.id)?;
                self.loaded.remove(&block.id);
                self.sent(true);
                engine = find(&self.controller).ok_or(Error::UnknownBlock)?;
            }
            self.reconcile_file(id, &block)?;
            if engine.is_bypassed() != block.bypassed {
                self.controller.set_bypassed(id, block.bypassed)?;
                self.sent(false);
            }
            if engine.is_stereo() != block.stereo {
                self.controller.set_stereo(id, block.stereo)?;
                self.sent(false);
            }
            for (spec, (new, old)) in
                (block.effect.params.iter()).zip(block.values.iter().zip(engine.values()))
            {
                if new != old {
                    self.controller.set_param(id, spec.id, *new)?;
                    self.sent(false);
                }
            }
        }
        Ok(())
    }

    fn reconcile_file(&mut self, id: BlockId, block: &Block) -> Result<(), Error> {
        let loaded = self.loaded.get(&block.id).copied();
        match &block.file {
            Some(file) if loaded != Some(file.choice) => {
                self.controller.set_file(id, &file.path)?;
                self.loaded.insert(block.id, file.choice);
                self.loading = true;
                self.sent(true);
            }
            None if loaded.is_some() => {
                // Starts again without a file; values are kept.
                self.controller.replace(id, block.effect.id)?;
                self.loaded.remove(&block.id);
                self.sent(true);
            }
            _ => {}
        }
        Ok(())
    }

    fn reconcile_removals(&mut self) -> Result<(), Error> {
        let engine: Vec<_> = self.controller.blocks().iter().map(|b| b.id()).collect();
        // The contents of a split go before the split, which would let them out.
        for engine in engine.into_iter().rev() {
            let ours = self.links.iter().find(|(_, linked)| **linked == engine);
            let ours = ours.map(|(ours, _)| *ours);
            if ours.is_some_and(|ours| self.index(ours).is_some()) {
                continue;
            }
            self.controller.remove(engine)?;
            if let Some(ours) = ours {
                self.links.remove(&ours);
                self.loaded.remove(&ours);
            }
            self.sent(true);
        }
        Ok(())
    }

    /// Inserts missing blocks and puts the rest in their places. After each
    /// round of the outer loop, everything up to `index` is in place.
    fn reconcile_order(&mut self) -> Result<(), Error> {
        for index in 0..self.chain().len() {
            while let Some(fix) = {
                let link = |id| self.links.get(&id).copied();
                lanes::fix(self.chain(), self.controller.blocks(), index, link)
            } {
                match fix {
                    Fix::Insert(place) => {
                        let block = &self.now.chain[index];
                        let id = self.controller.insert(block.effect.id, place)?;
                        self.links.insert(block.id, id);
                    }
                    Fix::Move(id, place) => self.controller.move_to(id, place)?,
                }
                self.sent(false);
            }
        }
        Ok(())
    }
}

fn check_depth(depth: usize) -> Result<(), Error> {
    if depth > MAX_DEPTH {
        return Err(Error::TooDeep);
    }
    Ok(())
}

fn skip_retired(blocks: &[PresetBlock], order: &mut Vec<Option<BlockId>>) {
    for block in blocks {
        order.push(None);
        skip_retired(&block.a, order);
        skip_retired(&block.b, order);
    }
}

fn read_scenes(
    saved: &[PresetSnapshot],
    chain: &[Block],
    order: &[Option<BlockId>],
    default_tempo: f32,
) -> Result<[Option<Box<Scene>>; SNAPSHOT_COUNT], Error> {
    if saved.len() > SNAPSHOT_COUNT {
        return Err(PresetError::TooManySnapshots.into());
    }
    let mut scenes: [Option<Box<Scene>>; SNAPSHOT_COUNT] = std::array::from_fn(|_| None);
    for (position, source) in saved.iter().enumerate() {
        let slot = source.slot.unwrap_or(position);
        if slot >= SNAPSHOT_COUNT {
            continue;
        }
        let tempo = source.tempo.map_or(default_tempo, sane_tempo);
        let mut blocks = BTreeMap::new();
        for (id, state) in order.iter().zip(&source.blocks) {
            let Some(id) = *id else {
                continue;
            };
            let Some(block) = chain.iter().find(|block| block.id == id) else {
                continue;
            };
            let mut values = block.values.clone();
            let mut notes = block.notes.clone();
            for (param, value) in &state.params {
                if let Some(index) = block.effect.params.iter().position(|spec| spec.id == param) {
                    values[index] = block.effect.params[index].clamp(*value);
                }
            }
            for (param, note_text) in &state.notes {
                if let Some(index) = block.effect.params.iter().position(|spec| spec.id == param)
                    && notes::can_follow(&block.effect.params[index])
                    && let Ok(note) = note_text.parse::<Note>()
                {
                    notes[index] = Some(note);
                }
            }
            for ((value, note), spec) in values.iter_mut().zip(&notes).zip(block.effect.params) {
                if let Some(note) = note {
                    *value = notes::sync(spec, *note, tempo).value;
                }
            }
            blocks.insert(
                id,
                BlockScene {
                    bypassed: state.bypassed,
                    values,
                    notes,
                },
            );
        }
        // Any block beyond the saved snapshot list keeps its current chain state.
        for block in chain {
            blocks
                .entry(block.id)
                .or_insert_with(|| BlockScene::from_block(block));
        }
        scenes[slot] = Some(Box::new(Scene {
            name: source.name.clone(),
            tempo,
            blocks,
        }));
    }
    Ok(scenes)
}

/// What the engine knows of a preset: all but the tempo and notes, as it only
/// plays the values that come from them.
#[cfg(test)]
fn engine_view(preset: &Preset) -> Vec<PresetBlock> {
    fn strip(blocks: &mut [PresetBlock]) {
        for block in blocks {
            block.notes.clear();
            block.midi_bypass = None;
            strip(&mut block.a);
            strip(&mut block.b);
        }
    }
    let mut blocks = preset.blocks.clone();
    strip(&mut blocks);
    blocks
}

fn split_param(id: &str) -> Option<usize> {
    SPLIT.params.iter().position(|spec| spec.id == id)
}

fn sane_tempo(tempo: f32) -> f32 {
    if tempo.is_finite() {
        // Finer than anyone can hear, and short to read and save.
        ((tempo * 10.0).round() / 10.0).clamp(*TEMPOS.start(), *TEMPOS.end())
    } else {
        DEFAULT_TEMPO
    }
}

fn invalid(problem: String) -> Error {
    PresetError::from(toml::de::Error::custom(problem)).into()
}

/// Whether Tonebench used to have this pedal.
fn is_retired(block: &PresetBlock) -> bool {
    tonebench_dsp::retired(&block.effect).is_some()
}

/// Adds the names of all such pedals, each once.
fn list_retired(blocks: &[PresetBlock], names: &mut Vec<&'static str>) {
    for block in blocks {
        let name = tonebench_dsp::retired(&block.effect);
        names.extend(name.filter(|name| !names.contains(name)));
        list_retired(&block.a, names);
        list_retired(&block.b, names);
    }
}
