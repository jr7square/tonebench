//! The document being edited: the chain, its history, and the engine that plays it.
//!
//! Edits change the chain at once and never fail because the engine is busy.
//! [`Session::sync_engine`] then brings the engine to the same state, however
//! many attempts that takes, so nothing is lost and only the latest value of a
//! moving control is sent.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use tonebench_dsp::Descriptor;
use tonebench_engine::{
    BlockId, Controller, Error, FileStatus, Levels, MAX_BLOCKS, Preset, PresetBlock, PresetFile,
    Processor, engine,
};

use super::effects;

/// Most undo steps kept.
const HISTORY: usize = 256;
/// Travel closer than this to a known value means that value, so that undoing a
/// turn by hand or resetting a knob is exact.
const SNAP: f32 = 1e-5;

/// A block as the player wants it.
#[derive(Clone, Debug)]
pub struct Block {
    /// Identifies the block, also across undo and before the engine has it.
    pub id: BlockId,
    /// What it does.
    pub effect: &'static Descriptor,
    /// Parameter values, in descriptor order.
    pub values: Vec<f32>,
    /// Whether it is switched off.
    pub bypassed: bool,
    /// The capture or impulse response it uses.
    pub file: Option<ChosenFile>,
}

/// A file as chosen on one occasion. Choosing it again makes another, because
/// its contents may have changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChosenFile {
    /// Where it is.
    pub path: PathBuf,
    choice: u64,
}

impl Block {
    fn new(id: BlockId, effect: &'static Descriptor) -> Self {
        Self {
            id,
            effect,
            values: effect.params.iter().map(|spec| spec.default).collect(),
            bypassed: false,
            file: None,
        }
    }

    fn sounds_like(&self, other: &Self) -> bool {
        self.effect.id == other.effect.id
            && self.values == other.values
            && self.bypassed == other.bypassed
            && self.file == other.file
    }
}

impl PartialEq for Block {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.sounds_like(other)
    }
}

/// Mints identifiers. They can only come from an engine, and the playing
/// engine hands them out too late: a busy engine would leave a new block without
/// one, and undoing a removal would change it.
struct Ids {
    controller: Controller,
    processor: Processor,
}

impl Ids {
    fn next(&mut self) -> Result<BlockId, Error> {
        let effect = tonebench_dsp::effects()
            .next()
            .map_or("", |effect| effect.id);
        let id = self.controller.insert(effect, 0)?;
        self.controller.remove(id)?;
        self.processor.settle();
        Ok(id)
    }
}

/// An editable chain connected to an engine.
pub struct Session {
    controller: Controller,
    ids: Ids,
    chain: Vec<Block>,
    /// The chain at the end of the last undo step.
    committed: Vec<Block>,
    saved: Vec<Block>,
    undo: Vec<Vec<Block>>,
    redo: Vec<Vec<Block>>,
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
        let (ids, processor) = engine(48_000.0, 1);
        Self {
            controller,
            ids: Ids {
                controller: ids,
                processor,
            },
            chain: Vec::new(),
            committed: Vec::new(),
            saved: Vec::new(),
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

    /// The chain, from input to output.
    #[must_use]
    pub fn chain(&self) -> &[Block] {
        &self.chain
    }

    /// Finds a block.
    #[must_use]
    pub fn block(&self, id: BlockId) -> Option<&Block> {
        self.chain.iter().find(|block| block.id == id)
    }

    /// Position of a block in the chain.
    #[must_use]
    pub fn index(&self, id: BlockId) -> Option<usize> {
        self.chain.iter().position(|block| block.id == id)
    }

    /// Whether another block fits.
    #[must_use]
    pub fn has_room(&self) -> bool {
        self.chain.len() < MAX_BLOCKS
    }

    /// Reserves an identifier for a block that is about to be inserted.
    pub fn new_id(&mut self) -> Result<BlockId, Error> {
        self.ids.next()
    }

    /// Adds a block at `index`, or at the end if `index` is past it.
    pub fn insert(
        &mut self,
        id: BlockId,
        effect: &'static Descriptor,
        index: usize,
    ) -> Result<(), Error> {
        if !self.has_room() {
            return Err(Error::ChainFull);
        }
        let index = index.min(self.chain.len());
        self.chain.insert(index, Block::new(id, effect));
        Ok(())
    }

    /// Removes a block.
    pub fn remove(&mut self, id: BlockId) {
        self.chain.retain(|block| block.id != id);
    }

    /// Moves a block so that it ends up at `index`.
    pub fn move_to(&mut self, id: BlockId, index: usize) {
        if let Some(from) = self.index(id) {
            let block = self.chain.remove(from);
            self.chain.insert(index.min(self.chain.len()), block);
        }
    }

    /// Exchanges a block's effect, keeping its bypass state and the values of
    /// parameters both effects have, like [`Controller::replace`].
    pub fn replace(&mut self, id: BlockId, effect: &'static Descriptor) {
        let Some(block) = self.chain.iter_mut().find(|block| block.id == id) else {
            return;
        };
        if block.effect.id == effect.id {
            return;
        }
        let mut new = Block::new(id, effect);
        new.bypassed = block.bypassed;
        for (value, spec) in new.values.iter_mut().zip(effect.params) {
            let old = block.effect.params.iter().position(|p| p.id == spec.id);
            if let Some(old) = old {
                *value = spec.clamp(block.values[old]);
            }
        }
        *block = new;
    }

    /// Switches a block off or on.
    pub fn set_bypassed(&mut self, id: BlockId, bypassed: bool) {
        if let Some(block) = self.chain.iter_mut().find(|block| block.id == id) {
            block.bypassed = bypassed;
        }
    }

    /// Chooses the file of a block that needs one.
    pub fn set_file(&mut self, id: BlockId, path: &Path) {
        let file = self.choose(path.to_owned());
        if let Some(block) = self.chain.iter_mut().find(|block| block.id == id)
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

    /// Sets a parameter, clamped to its range.
    pub fn set_value(&mut self, id: BlockId, param: usize, value: f32) {
        if let Some(block) = self.chain.iter_mut().find(|block| block.id == id)
            && let Some(spec) = block.effect.params.get(param)
        {
            block.values[param] = spec.clamp(value);
        }
    }

    /// Sets a parameter from knob travel.
    pub fn set_travel(&mut self, id: BlockId, param: usize, travel: f32) {
        let Some(spec) = self.block(id).and_then(|b| b.effect.params.get(param)) else {
            return;
        };
        let before = self
            .committed
            .iter()
            .find(|block| block.id == id && block.effect.params.len() > param)
            .map(|block| block.values[param]);
        let value = [before, Some(spec.default)]
            .into_iter()
            .flatten()
            .find(|value| (spec.to_travel(*value) - travel).abs() < SNAP)
            .unwrap_or_else(|| spec.from_travel(travel));
        self.set_value(id, param, value);
    }

    /// Makes everything since the last call one undo step.
    pub fn commit(&mut self) {
        if self.chain == self.committed {
            return;
        }
        let before = std::mem::replace(&mut self.committed, self.chain.clone());
        self.undo.push(before);
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Whether there is something to undo.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty() || self.chain != self.committed
    }

    /// Whether there is something to redo.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty() && self.chain == self.committed
    }

    /// Goes back one step.
    pub fn undo(&mut self) {
        self.commit();
        if let Some(previous) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.chain, previous));
            self.committed.clone_from(&self.chain);
        }
    }

    /// Goes forward again.
    pub fn redo(&mut self) {
        self.commit();
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.chain, next));
            self.committed.clone_from(&self.chain);
        }
    }

    /// Replaces the chain with a preset and starts a new history. Nothing
    /// changes on error.
    pub fn load(&mut self, preset: &Preset) -> Result<(), Error> {
        if preset.blocks.len() > MAX_BLOCKS {
            return Err(Error::ChainFull);
        }
        let mut chain = Vec::with_capacity(preset.blocks.len());
        for source in &preset.blocks {
            let effect = effects::find(&source.effect)
                .ok_or_else(|| Error::UnknownEffect(source.effect.clone()))?;
            let mut block = Block::new(self.ids.next()?, effect);
            block.bypassed = source.bypassed;
            for (param, value) in &source.params {
                let index = effect
                    .params
                    .iter()
                    .position(|spec| spec.id == param)
                    .ok_or_else(|| Error::UnknownParam {
                        effect: effect.id,
                        param: param.clone(),
                    })?;
                block.values[index] = effect.params[index].clamp(*value);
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
            chain.push(block);
        }
        self.chain = chain;
        self.committed.clone_from(&self.chain);
        self.saved.clone_from(&self.chain);
        self.undo.clear();
        self.redo.clear();
        self.reload = true;
        Ok(())
    }

    /// Captures the chain as a preset.
    #[must_use]
    pub fn preset(&self, name: &str) -> Preset {
        let blocks = self.chain.iter().map(|block| PresetBlock {
            effect: block.effect.id.to_owned(),
            bypassed: block.bypassed,
            file: block.file.as_ref().map(|file| PresetFile {
                path: file.path.clone(),
                sha256: self.hashes.get(&file.choice).cloned(),
            }),
            params: (block.effect.params.iter().zip(&block.values))
                .map(|(spec, value)| (spec.id.to_owned(), *value))
                .collect(),
            ..PresetBlock::default()
        });
        Preset::new(name, blocks.collect())
    }

    /// Whether the chain differs from what was last saved or loaded.
    #[must_use]
    pub fn is_modified(&self) -> bool {
        self.chain.len() != self.saved.len()
            || !(self.chain.iter().zip(&self.saved)).all(|(a, b)| a.sounds_like(b))
    }

    /// Records what has been written to disk, which may be older than the
    /// current chain.
    pub fn mark_saved(&mut self, chain: Vec<Block>) {
        self.saved = chain;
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
        let engine = self.controller.preset("");
        for (block, source) in self.controller.blocks().iter().zip(engine.blocks) {
            let Some(hash) = source.file.and_then(|file| file.sha256) else {
                continue;
            };
            let ours = (self.links.iter()).find(|(_, engine)| **engine == block.id());
            if let Some(choice) = ours.and_then(|(ours, _)| self.loaded.get(ours)) {
                let expected = self.hashes.entry(*choice).or_insert_with(|| hash.clone());
                if !expected.eq_ignore_ascii_case(&hash) {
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

    /// Whether the engine holds the same chain.
    #[cfg(test)]
    pub fn is_synced(&self) -> bool {
        self.controller.preset("") == self.preset("")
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
            let ids = self.chain.iter().map(|block| block.id);
            self.links = ids
                .zip(self.controller.blocks().iter().map(|block| block.id()))
                .collect();
            let files = self.chain.iter();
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
        for index in 0..self.chain.len() {
            let block = self.chain[index].clone();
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
        let gone: Vec<_> = (self.links.iter())
            .filter(|(ours, _)| self.chain.iter().all(|block| block.id != **ours))
            .map(|(ours, engine)| (*ours, *engine))
            .collect();
        for (ours, engine) in gone {
            self.controller.remove(engine)?;
            self.links.remove(&ours);
            self.loaded.remove(&ours);
            self.sent(true);
        }
        Ok(())
    }

    /// Inserts missing blocks and orders the rest. After each round of the
    /// loop, everything up to `index` is in place.
    fn reconcile_order(&mut self) -> Result<(), Error> {
        for index in 0..self.chain.len() {
            let block = &self.chain[index];
            let Some(&wanted) = self.links.get(&block.id) else {
                let id = self.controller.insert(block.effect.id, index)?;
                self.links.insert(block.id, id);
                self.sent(false);
                continue;
            };
            let engine = self.controller.blocks();
            if engine[index].id() == wanted {
                continue;
            }
            // Moving the block that is in the way is a single change when one
            // block was dragged towards the end.
            let in_the_way = engine[index].id();
            let follows = engine.get(index + 1).is_some_and(|b| b.id() == wanted);
            let target = (self.chain.iter())
                .position(|block| self.links.get(&block.id) == Some(&in_the_way));
            match target {
                Some(target) if follows => self.controller.move_to(in_the_way, target)?,
                _ => self.controller.move_to(wanted, index)?,
            }
            self.sent(false);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> (Session, Processor) {
        let (controller, processor) = effects::engine(48_000.0, 64);
        (Session::new(controller), processor)
    }

    fn add(session: &mut Session, effect: &str) -> BlockId {
        let id = session.new_id().unwrap();
        let effect = effects::find(effect).unwrap();
        session.insert(id, effect, usize::MAX).unwrap();
        id
    }

    fn ids(chain: &[Block]) -> Vec<BlockId> {
        chain.iter().map(|block| block.id).collect()
    }

    /// What the engine plays, in the same form as a preset.
    fn engine_preset(session: &Session) -> Preset {
        session.controller.preset("x")
    }

    #[test]
    fn busy_engine_catches_up_without_losing_anything() {
        let (mut session, mut processor) = session();
        let first = add(&mut session, "gain");
        let second = add(&mut session, "eq");
        let mut was_busy = false;
        for i in 0..4000 {
            session.set_value(first, 0, -(i as f32) / 100.0);
            was_busy |= session.sync_engine().unwrap().busy;
        }
        assert!(was_busy, "the queue never filled up");
        session.move_to(second, 0);
        session.set_bypassed(second, true);
        let third = add(&mut session, "gain");
        session.set_value(third, 0, 3.0);
        assert!(session.sync_engine().unwrap().busy);
        assert_eq!(ids(session.chain()), [second, first, third]);
        assert_ne!(engine_preset(&session), session.preset("x"));

        processor.settle();
        assert!(!session.sync_engine().unwrap().busy);
        assert_eq!(engine_preset(&session), session.preset("x"));
        assert_eq!(session.chain()[1].values[0], -39.99);
        assert_eq!(session.sync_engine().unwrap(), Progress::default());
    }

    #[test]
    fn engine_follows_arbitrary_edits() {
        let (mut session, mut processor) = session();
        let mut seed = 7_u32;
        let mut random = move |below: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize % below
        };
        for round in 0..3000 {
            let len = session.chain().len();
            let picked = (len > 0).then(|| session.chain()[random(len)].id);
            match (random(9), picked) {
                (0 | 1, _) if len < MAX_BLOCKS => {
                    let id = session.new_id().unwrap();
                    let effect = effects::find(["gain", "eq"][random(2)]).unwrap();
                    session.insert(id, effect, random(len + 1)).unwrap();
                }
                (2, Some(id)) => session.remove(id),
                (3, Some(id)) => session.move_to(id, random(len)),
                (4, Some(id)) => {
                    session.replace(id, effects::find(["gain", "eq"][random(2)]).unwrap());
                }
                (5, Some(id)) => session.set_travel(id, 0, random(100) as f32 / 99.0),
                (6, Some(id)) => session.set_bypassed(id, random(2) == 0),
                (7, _) => session.undo(),
                (8, _) => session.redo(),
                _ => {}
            }
            session.commit();
            if random(3) == 0 {
                session.sync_engine().unwrap();
            }
            if round % 5 == 0 {
                processor.settle();
                assert!(!session.sync_engine().unwrap().busy);
                assert_eq!(engine_preset(&session), session.preset("x"));
            }
        }
    }

    #[test]
    fn dragging_one_block_is_one_engine_change() {
        for (from, to) in [(0, 3), (3, 0), (1, 2)] {
            let (mut session, mut processor) = session();
            for _ in 0..4 {
                add(&mut session, "gain");
            }
            session.sync_engine().unwrap();
            let id = session.chain()[from].id;
            session.move_to(id, to);
            // Leave room in the queue for exactly one command.
            let engine_id = session.links[&id];
            processor.settle();
            let mut capacity = 0;
            while session.controller.set_bypassed(engine_id, false).is_ok() {
                capacity += 1;
            }
            processor.settle();
            for _ in 1..capacity {
                session.controller.set_bypassed(engine_id, false).unwrap();
            }
            assert!(!session.sync_engine().unwrap().busy, "{from} to {to}");
            assert_eq!(engine_preset(&session), session.preset("x"));
        }
    }

    #[test]
    fn a_gesture_is_one_undo_step_and_undo_restores_removed_blocks() {
        let (mut session, _processor) = session();
        let id = add(&mut session, "eq");
        session.commit();
        for i in 0..50 {
            session.set_travel(id, 1, i as f32 / 50.0);
        }
        session.commit();
        session.commit();
        let turned = session.chain().to_vec();
        session.remove(id);
        session.commit();

        session.undo();
        assert_eq!(session.chain(), turned);
        session.undo();
        assert_eq!(session.chain()[0].values[1], 120.0);
        session.undo();
        assert!(session.chain().is_empty() && !session.can_undo());
        session.redo();
        session.redo();
        assert_eq!(session.chain(), turned);
        session.set_bypassed(id, true);
        session.commit();
        assert!(!session.can_redo());
    }

    #[test]
    fn undo_during_a_gesture_reverts_that_gesture() {
        let (mut session, _processor) = session();
        let id = add(&mut session, "gain");
        session.commit();
        session.set_travel(id, 0, 0.1);
        assert!(session.can_undo());
        session.undo();
        assert_eq!(session.chain()[0].values, [0.0]);
    }

    #[test]
    fn returning_a_knob_to_where_it_was_changes_nothing() {
        let (mut session, _processor) = session();
        let id = add(&mut session, "eq");
        session.set_value(id, 1, 333.3);
        session.commit();
        session.mark_saved(session.chain().to_vec());
        let spec = session.chain()[0].effect.params[1];
        session.set_travel(id, 1, 0.9);
        assert!(session.is_modified());
        session.set_travel(id, 1, spec.to_travel(333.3));
        assert!(!session.is_modified());
        let steps = session.undo.len();
        session.commit();
        assert_eq!(session.undo.len(), steps);
        session.set_travel(id, 1, spec.to_travel(spec.default));
        assert_eq!(session.chain()[0].values[1], spec.default);
    }

    #[test]
    fn another_engine_takes_over_the_chain_and_history() {
        let (mut session, _processor) = session();
        let id = add(&mut session, "eq");
        session.commit();
        session.set_value(id, 1, 200.0);
        session.commit();
        session.sync_engine().unwrap();

        let (controller, _processor) = engine(96_000.0, 64);
        session.connect(controller);
        assert!(!session.sync_engine().unwrap().busy);
        assert_eq!(engine_preset(&session), session.preset("x"));
        session.undo();
        assert!(!session.sync_engine().unwrap().busy);
        assert_eq!(engine_preset(&session), session.preset("x"));
        assert_eq!(session.block(id).unwrap().values[1], 120.0);
    }

    fn capture(name: &str) -> PathBuf {
        let fixtures = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../tonebench-captures/tests/fixtures"
        );
        Path::new(fixtures).join(name)
    }

    fn finish_loading(session: &mut Session, processor: &mut Processor) {
        session.sync_engine().unwrap();
        while session.collect() {
            processor.settle();
            std::thread::yield_now();
        }
        processor.settle();
        assert!(!session.sync_engine().unwrap().busy);
    }

    #[test]
    fn files_follow_undo_swaps_and_reloads() {
        let (mut session, mut processor) = session();
        let id = add(&mut session, "nam");
        assert_eq!(session.file_status(id), None);
        session.commit();
        session.set_file(id, &capture("lstm.nam"));
        session.commit();
        assert_eq!(session.file_status(id), Some(FileStatus::Loading));
        finish_loading(&mut session, &mut processor);
        assert_eq!(session.file_status(id), Some(FileStatus::Ready));
        let complete = session.preset("x");
        assert!(complete.blocks[0].file.as_ref().unwrap().sha256.is_some());

        session.undo();
        finish_loading(&mut session, &mut processor);
        assert_eq!(engine_preset(&session), session.preset("x"));
        assert_eq!(session.preset("x").blocks[0].file, None);

        session.redo();
        session.replace(id, effects::find("cab").unwrap());
        session.commit();
        finish_loading(&mut session, &mut processor);
        session.undo();
        finish_loading(&mut session, &mut processor);
        assert_eq!(session.preset("x"), complete);
        assert_eq!(engine_preset(&session), complete);

        session.set_file(id, Path::new("/nowhere/lost.nam"));
        finish_loading(&mut session, &mut processor);
        assert_eq!(session.file_status(id), Some(FileStatus::Missing));
    }

    #[test]
    fn a_file_that_changed_is_noticed_even_after_removal_and_undo() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("amp.nam");
        std::fs::copy(capture("lstm.nam"), &path).unwrap();
        let (mut session, mut processor) = session();
        let id = add(&mut session, "nam");
        session.set_file(id, &path);
        session.commit();
        finish_loading(&mut session, &mut processor);

        session.remove(id);
        session.commit();
        finish_loading(&mut session, &mut processor);
        std::fs::copy(capture("wavenet.nam"), &path).unwrap();
        session.undo();
        finish_loading(&mut session, &mut processor);
        assert_eq!(session.file_status(id), Some(FileStatus::Changed));
        // Choosing it again accepts it.
        session.set_file(id, &path);
        finish_loading(&mut session, &mut processor);
        assert_eq!(session.file_status(id), Some(FileStatus::Ready));
    }

    #[test]
    fn a_bad_preset_leaves_the_chain_alone() {
        let (mut session, _processor) = session();
        add(&mut session, "gain");
        let before = session.chain().to_vec();
        for (effect, param) in [("nope", "gain"), ("gain", "nope")] {
            let block = PresetBlock {
                effect: effect.to_owned(),
                bypassed: false,
                file: None,
                params: [(param.to_owned(), 0.0)].into(),
                ..PresetBlock::default()
            };
            assert!(session.load(&Preset::new("bad", vec![block])).is_err());
            assert_eq!(session.chain(), before);
        }
    }
}
