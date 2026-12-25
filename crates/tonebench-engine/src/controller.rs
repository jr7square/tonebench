use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, atomic::AtomicU32},
};

use rtrb::{Consumer, Producer};
use tonebench_dsp::{Descriptor, db_to_gain, find_effect};

use crate::{
    BlockFile, BlockId, Body, Command, Entry, FileKind, FileStatus, Garbage, Lane, Levels,
    MAX_BLOCKS, MAX_DEPTH, MAX_EFFECTS, MAX_ORDERS, MAX_SLOTS, Place, Preset, PresetBlock,
    PresetError, PresetFile, SPLIT, Side, Split, Unit,
    file::{Loads, PassThrough, Request, prepare},
    meter::{Meters, take_peak},
    rings_out,
    tap::TapReader,
    tree::{self, Node},
};

/// Lowest and highest input and output gain in decibels.
pub const GAIN_RANGE_DB: (f32, f32) = (-60.0, 24.0);

/// Why a change to the chain was refused. Nothing changes on error.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    /// No built-in effect has this identifier.
    #[error("unknown effect `{0}`")]
    UnknownEffect(String),
    /// The effect has no parameter with this identifier.
    #[error("effect `{effect}` has no parameter `{param}`")]
    UnknownParam {
        /// Effect identifier.
        effect: &'static str,
        /// Requested parameter.
        param: String,
    },
    /// The effect does not use a file.
    #[error("effect `{0}` does not load files")]
    NoFile(&'static str),
    /// The block is not in the chain.
    #[error("no such block")]
    UnknownBlock,
    /// The chain is at [`MAX_BLOCKS`].
    #[error("a chain holds at most {MAX_BLOCKS} blocks")]
    ChainFull,
    /// Splits would be nested deeper than [`MAX_DEPTH`].
    #[error("splits can be nested at most {MAX_DEPTH} deep")]
    TooDeep,
    /// Only a split has lanes to put blocks in.
    #[error("effect `{0}` has no lanes")]
    NoLanes(&'static str),
    /// A split cannot be moved into itself.
    #[error("a split cannot be moved into its own lanes")]
    OwnLane,
    /// A split and an effect cannot be exchanged for each other, because the
    /// blocks in the lanes would have nowhere to go.
    #[error("a split cannot be exchanged for an effect, nor an effect for a split")]
    SplitReplaced,
    /// The audio thread has not caught up; try again shortly.
    #[error("the audio engine is busy")]
    Busy,
    /// The preset cannot be used.
    #[error(transparent)]
    Preset(#[from] PresetError),
}

/// One block as the player sees it.
#[derive(Clone, Debug)]
pub struct Block {
    id: BlockId,
    lane: Lane,
    effect: &'static Descriptor,
    /// Set for effects that need a file.
    kind: Option<Kind>,
    file: Option<BlockFile>,
    values: Vec<f32>,
    /// Note lengths by parameter, kept for whoever saves the chain.
    notes: BTreeMap<String, String>,
    bypassed: bool,
    stereo: bool,
    peak: Arc<AtomicU32>,
}

/// Lets blocks be printed without printing their loader.
#[derive(Clone, Copy)]
struct Kind(&'static FileKind);

impl std::fmt::Debug for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.descriptor.id)
    }
}

impl Node for Block {
    fn id(&self) -> BlockId {
        self.id
    }
    fn lane(&self) -> Lane {
        self.lane
    }
}

impl Block {
    /// Identifier for further changes.
    #[must_use]
    pub fn id(&self) -> BlockId {
        self.id
    }

    /// What kind of effect this is.
    #[must_use]
    pub fn effect(&self) -> &'static Descriptor {
        self.effect
    }

    /// The path it is in.
    #[must_use]
    pub fn lane(&self) -> Lane {
        self.lane
    }

    /// Parameter values, in descriptor order.
    #[must_use]
    pub fn values(&self) -> &[f32] {
        &self.values
    }

    /// Whether the block is switched off.
    #[must_use]
    pub fn is_bypassed(&self) -> bool {
        self.bypassed
    }

    /// Whether left and right stay apart. Otherwise it is like a pedal with one
    /// input and one output, also while it is switched off. Means nothing for a
    /// split.
    #[must_use]
    pub fn is_stereo(&self) -> bool {
        self.stereo
    }

    /// Whether this effect needs a file, chosen with [`Controller::set_file`].
    #[must_use]
    pub fn takes_file(&self) -> bool {
        self.kind.is_some()
    }

    /// The chosen file. Without one, the block passes sound through.
    #[must_use]
    pub fn file(&self) -> Option<&BlockFile> {
        self.file.as_ref()
    }

    fn new(id: BlockId, (effect, kind): (&'static Descriptor, Option<Kind>)) -> Self {
        Self {
            id,
            lane: Lane::Main,
            effect,
            kind,
            file: None,
            values: effect.params.iter().map(|p| p.default).collect(),
            notes: BTreeMap::new(),
            bypassed: false,
            stereo: false,
            peak: Arc::default(),
        }
    }

    fn is_loading(&self) -> bool {
        (self.file.as_ref()).is_some_and(|file| file.status == FileStatus::Loading)
    }

    fn wants(&self, id: BlockId, token: u64) -> bool {
        self.id == id && self.file.as_ref().is_some_and(|file| file.token == token)
    }

    fn param_index(&self, param: &str) -> Result<usize, Error> {
        self.effect
            .params
            .iter()
            .position(|p| p.id == param)
            .ok_or_else(|| Error::UnknownParam {
                effect: self.effect.id,
                param: param.to_owned(),
            })
    }

    /// Creates the effect, or a stand-in until its file has been loaded.
    fn instantiate(&self, sample_rate: f32) -> Unit {
        if let Some(Kind(kind)) = self.kind {
            return Unit {
                effect: Box::new(PassThrough),
                rings: kind.rings_out,
            };
        }
        let mut effect = (self.effect.create)(sample_rate);
        prepare(effect.as_mut(), &self.values);
        Unit {
            effect,
            rings: rings_out(self.effect),
        }
    }
}

/// An effect whose file has been read but which the processor does not have.
struct Arrived {
    block: BlockId,
    token: u64,
    /// Parameters the effect was prepared with.
    values: Vec<f32>,
    unit: Unit,
}

impl Arrived {
    fn into_unit(mut self, values: &[f32]) -> Unit {
        if self.values != values {
            prepare(self.unit.effect.as_mut(), values);
        }
        self.unit
    }
}

/// UI half of the engine. Calls return immediately and never wait for audio.
pub struct Controller {
    sample_rate: f32,
    kinds: &'static [FileKind],
    commands: Producer<Command>,
    garbage: Consumer<Garbage>,
    meters: Arc<Meters>,
    blocks: Vec<Block>,
    /// Every block the processor still has, including departing ones, as a flat
    /// tree.
    pub(crate) order: Vec<Entry>,
    /// While a preset waits for its files, the blocks of the chain that is
    /// still playing. `blocks` is then ahead of the processor, and is sent as
    /// a whole when the files are ready.
    playing: Option<Vec<BlockId>>,
    loads: Loads,
    arrived: Vec<Arrived>,
    pub(crate) effects_alive: usize,
    /// Arrangements sent, except the one the processor uses.
    pub(crate) orders_alive: usize,
    tap: TapReader,
    /// Tempo of the preset, kept like the notes of its blocks.
    tempo: Option<f32>,
    next_id: u32,
    next_token: u64,
    input_gain: f32,
    output_gain: f32,
}

impl Controller {
    pub(crate) fn new(
        sample_rate: f32,
        kinds: &'static [FileKind],
        commands: Producer<Command>,
        garbage: Consumer<Garbage>,
        meters: Arc<Meters>,
        tap: TapReader,
    ) -> Self {
        Self {
            sample_rate,
            kinds,
            commands,
            garbage,
            meters,
            blocks: Vec::new(),
            order: Vec::new(),
            playing: None,
            loads: Loads::new(),
            arrived: Vec::new(),
            effects_alive: 0,
            orders_alive: 0,
            tap,
            tempo: None,
            next_id: 1,
            next_token: 0,
            input_gain: 0.0,
            output_gain: 0.0,
        }
    }

    /// The chain, from input to output. A split is followed by the blocks of its
    /// lane A and then those of its lane B; see [`Block::lane`].
    #[must_use]
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// Effects that need a file. Insert them like any other, then choose the
    /// file with [`Controller::set_file`].
    #[must_use]
    pub fn file_kinds(&self) -> &'static [FileKind] {
        self.kinds
    }

    /// Frees effects the audio thread has finished with and puts loaded files
    /// to use. Call it regularly, for example once per UI frame.
    pub fn collect(&mut self) {
        self.free_garbage();
        let blocks = &self.blocks;
        let wanted = |id, token| blocks.iter().any(|block| block.wants(id, token));
        self.arrived.retain(|a| wanted(a.block, a.token));
        for loaded in self.loads.poll(wanted) {
            let block = (self.blocks.iter_mut()).find(|b| b.wants(loaded.block, loaded.token));
            let Some((block, file)) = block.and_then(|b| Some((b.kind?, b.file.as_mut()?))) else {
                continue;
            };
            let effect = match loaded.result {
                Ok(contents) => {
                    let expected = file.saved.sha256.get_or_insert(contents.sha256.clone());
                    file.status = if expected.eq_ignore_ascii_case(&contents.sha256) {
                        FileStatus::Ready
                    } else {
                        FileStatus::Changed
                    };
                    contents.effect
                }
                Err(problem) => {
                    file.status = problem;
                    Box::new(PassThrough)
                }
            };
            self.arrived.push(Arrived {
                block: loaded.block,
                token: loaded.token,
                values: loaded.values,
                unit: Unit {
                    effect,
                    rings: block.0.rings_out,
                },
            });
        }
        // If the audio thread is behind, the next call tries again.
        if self.playing.is_some() {
            if !self.blocks.iter().any(Block::is_loading) {
                let _ = self.switch_chain();
            }
        } else {
            while !self.arrived.is_empty() && self.reserve(1, 1, 0).is_ok() {
                let arrived = self.arrived.swap_remove(0);
                let block = self.blocks.iter().find(|block| block.id == arrived.block);
                if let Some(block) = block {
                    let unit = arrived.into_unit(&block.values);
                    self.effects_alive += 1;
                    self.send([Command::Replace(block.id, unit)]);
                }
            }
        }
    }

    /// Whether any file is still being loaded or waiting to be heard.
    #[must_use]
    pub fn is_loading(&self) -> bool {
        self.loads.is_busy() || self.playing.is_some() || !self.arrived.is_empty()
    }

    /// Blocks until every file has been loaded. For offline use.
    pub fn wait_for_files(&mut self) -> Result<(), Error> {
        self.collect();
        while self.loads.is_busy() {
            self.loads.wait();
            self.collect();
        }
        if self.is_loading() {
            Err(Error::Busy)
        } else {
            Ok(())
        }
    }

    /// Levels since the last call. Peaks and clipping are reset by reading.
    pub fn take_levels(&mut self) -> Levels {
        Levels {
            input: self.meters.input.take(),
            output: self.meters.output.take(),
        }
    }

    /// Highest sample leaving a block since the last call.
    pub fn take_block_peak(&mut self, id: BlockId) -> Option<f32> {
        let index = self.index(id).ok()?;
        Some(take_peak(&self.blocks[index].peak))
    }

    /// Gain before the first block, in decibels. Not part of presets.
    #[must_use]
    pub fn input_gain(&self) -> f32 {
        self.input_gain
    }

    /// Gain after the last block, in decibels. Not part of presets.
    #[must_use]
    pub fn output_gain(&self) -> f32 {
        self.output_gain
    }

    /// Sets the input gain, clamped to [`GAIN_RANGE_DB`].
    pub fn set_input_gain(&mut self, db: f32) -> Result<(), Error> {
        self.reserve_always(1, 0, 0)?;
        self.input_gain = clamp_gain(db);
        self.send([Command::InputGain(db_to_gain(self.input_gain))]);
        Ok(())
    }

    /// Sets the output gain, clamped to [`GAIN_RANGE_DB`].
    pub fn set_output_gain(&mut self, db: f32) -> Result<(), Error> {
        self.reserve_always(1, 0, 0)?;
        self.output_gain = clamp_gain(db);
        self.send([Command::OutputGain(db_to_gain(self.output_gain))]);
        Ok(())
    }

    /// Appends the instrument's signal since the last call to `into`, mixed to
    /// mono and before any gain. Old samples are dropped if this is not called
    /// for a while, at least 200 ms.
    pub fn read_input(&mut self, into: &mut Vec<f32>) {
        self.tap.read(into);
    }

    /// Silences the output with a short fade, for tuning. The chain keeps
    /// running.
    pub fn set_muted(&mut self, muted: bool) -> Result<(), Error> {
        self.reserve_always(1, 0, 0)?;
        self.send([Command::Mute(muted)]);
        Ok(())
    }

    /// Adds an effect, or a [`split`](crate::SPLIT) with two empty lanes.
    pub fn insert(&mut self, effect: &str, to: impl Into<Place>) -> Result<BlockId, Error> {
        let to = to.into();
        let effect = self.lookup(effect)?;
        let depth = self.depth(to.lane)?;
        if self.blocks.len() >= MAX_BLOCKS {
            return Err(Error::ChainFull);
        }
        if is_split(effect.0) && depth >= MAX_DEPTH {
            return Err(Error::TooDeep);
        }
        self.reserve(2, 1, 1)?;
        let index = tree::position(&self.blocks, to).ok_or(Error::UnknownBlock)?;
        let id = self.new_id();
        let mut block = Block::new(id, effect);
        block.lane = to.lane;
        self.blocks.insert(index, block);
        if self.playing.is_none() {
            let insert = self.insertion(index);
            self.place(index, [Entry { id, lane: to.lane }]);
            let order = self.current_order();
            self.send([insert, order]);
        }
        Ok(id)
    }

    /// Removes a block. The blocks in the lanes of a split stay, in series: first
    /// lane A, then lane B, where the split was.
    pub fn remove(&mut self, id: BlockId) -> Result<(), Error> {
        let index = self.index(id)?;
        self.reserve(2, 0, 0)?;
        let outer = self.blocks.remove(index).lane;
        let held = |lane| matches!(lane, Lane::Branch(split, _) if split == id);
        let mut dissolves = false;
        for block in self.blocks.iter_mut().filter(|block| held(block.lane)) {
            block.lane = outer;
            dissolves = true;
        }
        if self.playing.is_some() {
            return Ok(());
        }
        if dissolves {
            for entry in self.order.iter_mut().filter(|entry| held(entry.lane)) {
                entry.lane = outer;
            }
            let order = self.current_order();
            self.send([Command::Dissolve(id), order]);
        } else {
            self.send([Command::Remove(id)]);
        }
        Ok(())
    }

    /// Moves a block, with everything in its lanes, so that it ends up at `to`.
    pub fn move_to(&mut self, id: BlockId, to: impl Into<Place>) -> Result<(), Error> {
        let to = to.into();
        let from = self.index(id)?;
        let depth = self.depth(to.lane)?;
        let moved = from..from + tree::span(&self.blocks[from..]);
        if let Lane::Branch(split, _) = to.lane
            && self.blocks[moved.clone()].iter().any(|b| b.id == split)
        {
            return Err(Error::OwnLane);
        }
        if depth + height(&self.blocks[moved.clone()]) > MAX_DEPTH {
            return Err(Error::TooDeep);
        }
        let mut blocks: Vec<_> = self.blocks.drain(moved).collect();
        let index = tree::position(&self.blocks, to).unwrap_or(from);
        let stays = index == from && to.lane == blocks[0].lane;
        let possible = if stays { Ok(()) } else { self.reserve(1, 0, 0) };
        if stays || possible.is_err() {
            self.blocks.splice(from..from, blocks);
            return possible;
        }
        blocks[0].lane = to.lane;
        self.blocks.splice(index..index, blocks);
        if self.playing.is_none()
            && let Some(start) = self.order.iter().position(|entry| entry.id == id)
        {
            let end = start + tree::span(&self.order[start..]);
            let mut entries: Vec<_> = self.order.drain(start..end).collect();
            entries[0].lane = to.lane;
            self.place(index, entries);
            let order = self.current_order();
            self.send([order]);
        }
        Ok(())
    }

    /// Exchanges a block's effect in place. Its bypass state, whether
    /// it is stereo, and any parameters with matching identifiers carry over; its file does not. A
    /// split and an effect cannot be exchanged for each other.
    pub fn replace(&mut self, id: BlockId, effect: &str) -> Result<(), Error> {
        let effect = self.lookup(effect)?;
        let index = self.index(id)?;
        match (is_split(self.blocks[index].effect), is_split(effect.0)) {
            (true, true) => return Ok(()),
            (false, false) => {}
            _ => return Err(Error::SplitReplaced),
        }
        self.reserve(1, 1, 0)?;
        let old = &self.blocks[index];
        let mut new = Block::new(id, effect);
        new.lane = old.lane;
        new.bypassed = old.bypassed;
        new.stereo = old.stereo;
        new.peak = Arc::clone(&old.peak);
        for (value, spec) in new.values.iter_mut().zip(new.effect.params) {
            if let Ok(i) = old.param_index(spec.id) {
                *value = spec.clamp(old.values[i]);
                if let Some((param, note)) = old.notes.get_key_value(spec.id) {
                    new.notes.insert(param.clone(), note.clone());
                }
            }
        }
        self.blocks[index] = new;
        if self.playing.is_none() {
            let unit = self.blocks[index].instantiate(self.sample_rate);
            self.effects_alive += 1;
            self.send([Command::Replace(id, unit)]);
        }
        Ok(())
    }

    /// Chooses the file of a block that takes one. It is loaded in the
    /// background while the block keeps its present sound; its
    /// [`BlockFile::status`] tells how that went.
    pub fn set_file(&mut self, id: BlockId, path: &Path) -> Result<(), Error> {
        let index = self.index(id)?;
        if !self.blocks[index].takes_file() {
            return Err(Error::NoFile(self.blocks[index].effect.id));
        }
        self.request_file(
            index,
            PresetFile {
                path: path.to_owned(),
                sha256: None,
            },
        );
        self.collect();
        Ok(())
    }

    /// Sets a parameter, clamped to its range.
    pub fn set_param(&mut self, id: BlockId, param: &str, value: f32) -> Result<(), Error> {
        let index = self.index(id)?;
        let param = self.blocks[index].param_index(param)?;
        self.reserve(1, 0, 0)?;
        let block = &mut self.blocks[index];
        let value = block.effect.params[param].clamp(value);
        block.values[param] = value;
        self.send_if_playing(Command::Param(id, param, value));
        Ok(())
    }

    /// Switches a block off or on.
    pub fn set_bypassed(&mut self, id: BlockId, bypassed: bool) -> Result<(), Error> {
        let index = self.index(id)?;
        self.reserve(1, 0, 0)?;
        self.blocks[index].bypassed = bypassed;
        self.send_if_playing(Command::Bypass(id, bypassed));
        Ok(())
    }

    /// Makes a block stereo or mono. New blocks are mono.
    pub fn set_stereo(&mut self, id: BlockId, stereo: bool) -> Result<(), Error> {
        let index = self.index(id)?;
        self.reserve(1, 0, 0)?;
        self.blocks[index].stereo = stereo;
        self.send_if_playing(Command::Stereo(id, stereo));
        Ok(())
    }

    /// Replaces the whole chain with a preset.
    ///
    /// If the preset uses files, the old chain keeps playing until they are
    /// loaded. A file that is missing, changed or broken does not stop the
    /// rest: its block stays in the chain, reports the problem in its
    /// [`BlockFile::status`], and is saved again with the same reference.
    pub fn load(&mut self, preset: &Preset) -> Result<(), Error> {
        preset.check()?;
        let mut new = Vec::new();
        let mut files = Vec::new();
        self.build(&preset.blocks, Lane::Main, &mut new, &mut files)?;
        if new.len() > MAX_BLOCKS {
            return Err(Error::ChainFull);
        }
        let playing = match &self.playing {
            Some(playing) => playing.clone(),
            None => self.blocks.iter().map(|block| block.id).collect(),
        };
        self.reserve_chain(playing.len(), new.len())?;
        self.playing = Some(playing);
        self.blocks = new;
        self.tempo = preset.tempo;
        for (index, file) in files {
            self.request_file(index, file);
        }
        self.collect();
        Ok(())
    }

    /// Creates the blocks of a lane, with their files by index.
    fn build(
        &mut self,
        sources: &[PresetBlock],
        lane: Lane,
        blocks: &mut Vec<Block>,
        files: &mut Vec<(usize, PresetFile)>,
    ) -> Result<(), Error> {
        for source in sources {
            let id = self.new_id();
            let mut block = Block::new(id, self.lookup(&source.effect)?);
            block.lane = lane;
            block.bypassed = source.bypassed;
            block.stereo = source.stereo;
            for (param, value) in &source.params {
                let index = block.param_index(param)?;
                block.values[index] = block.effect.params[index].clamp(*value);
            }
            for param in source.notes.keys() {
                block.param_index(param)?;
            }
            block.notes.clone_from(&source.notes);
            if let Some(file) = &source.file {
                if !block.takes_file() {
                    return Err(Error::NoFile(block.effect.id));
                }
                files.push((blocks.len(), file.clone()));
            }
            blocks.push(block);
            self.build(&source.a, Lane::Branch(id, Side::A), blocks, files)?;
            self.build(&source.b, Lane::Branch(id, Side::B), blocks, files)?;
        }
        Ok(())
    }

    /// Captures the chain as a preset. Its tempo and notes are those of the
    /// preset loaded last; the engine keeps them but does not use them.
    #[must_use]
    pub fn preset(&self, name: &str) -> Preset {
        let mut preset = Preset::new(name, self.save(Lane::Main));
        preset.tempo = self.tempo;
        preset
    }

    fn save(&self, lane: Lane) -> Vec<PresetBlock> {
        (self.blocks.iter())
            .filter(|block| block.lane == lane)
            .map(|block| PresetBlock {
                effect: block.effect.id.to_owned(),
                bypassed: block.bypassed,
                stereo: block.stereo,
                file: block.file.as_ref().map(|file| file.saved.clone()),
                params: (block.effect.params.iter().zip(&block.values))
                    .map(|(spec, value)| (spec.id.to_owned(), *value))
                    .collect(),
                notes: block.notes.clone(),
                a: self.save(Lane::Branch(block.id, Side::A)),
                b: self.save(Lane::Branch(block.id, Side::B)),
            })
            .collect()
    }

    fn lookup(&self, id: &str) -> Result<(&'static Descriptor, Option<Kind>), Error> {
        if let Some(kind) = self.kinds.iter().find(|kind| kind.descriptor.id == id) {
            return Ok((kind.descriptor, Some(Kind(kind))));
        }
        if id == SPLIT.id {
            return Ok((&SPLIT, None));
        }
        let effect = find_effect(id).ok_or_else(|| Error::UnknownEffect(id.to_owned()))?;
        Ok((effect, None))
    }

    fn request_file(&mut self, index: usize, mut saved: PresetFile) {
        let block = &mut self.blocks[index];
        let Some(Kind(kind)) = block.kind else { return };
        // Keeps the reference valid if the working directory changes.
        if let Ok(path) = std::path::absolute(&saved.path) {
            saved.path = path;
        }
        self.next_token += 1;
        self.loads.request(Request {
            block: block.id,
            token: self.next_token,
            kind,
            path: saved.path.clone(),
            values: block.values.clone(),
            sample_rate: self.sample_rate,
        });
        block.file = Some(BlockFile {
            saved,
            status: FileStatus::Loading,
            token: self.next_token,
        });
    }

    /// Sends the chain the player sees in place of the one that is playing.
    fn switch_chain(&mut self) -> Result<(), Error> {
        let old = self.playing.as_ref().map_or(0, Vec::len);
        self.reserve_chain(old, self.blocks.len())?;
        let mut commands = vec![Command::Duck];
        commands.extend((self.playing.take().into_iter().flatten()).map(Command::Remove));
        for index in 0..self.blocks.len() {
            let command = self.insertion(index);
            commands.push(command);
            self.order.push(Entry {
                id: self.blocks[index].id,
                lane: self.blocks[index].lane,
            });
        }
        commands.push(self.current_order());
        self.send(commands);
        Ok(())
    }

    fn free_garbage(&mut self) {
        while let Ok(garbage) = self.garbage.pop() {
            match garbage {
                Garbage::Unit(unit) => {
                    drop(unit);
                    self.effects_alive -= 1;
                }
                Garbage::Split(split) => {
                    drop(split);
                    self.effects_alive -= 1;
                }
                Garbage::Order(order) => {
                    drop(order);
                    self.orders_alive -= 1;
                }
                Garbage::Block(id, peak) => {
                    drop(peak);
                    self.order.retain(|entry| entry.id != id);
                }
            }
        }
    }

    /// Checks that a whole change fits before any of it is made. While a
    /// preset waits for its files, changes are not sent and always fit.
    fn reserve(&mut self, commands: usize, effects: usize, slots: usize) -> Result<(), Error> {
        if self.playing.is_some() {
            return Ok(());
        }
        self.reserve_always(commands, effects, slots)
    }

    fn reserve_chain(&mut self, old: usize, new: usize) -> Result<(), Error> {
        self.reserve_always(2 + old + new, new, new)
    }

    fn reserve_always(
        &mut self,
        commands: usize,
        effects: usize,
        slots: usize,
    ) -> Result<(), Error> {
        self.free_garbage();
        let fits = self.commands.slots() >= commands
            && self.effects_alive + effects <= MAX_EFFECTS
            && self.orders_alive < MAX_ORDERS
            && self.order.len() + slots <= MAX_SLOTS;
        if fits { Ok(()) } else { Err(Error::Busy) }
    }

    fn new_id(&mut self) -> BlockId {
        let id = BlockId(self.next_id);
        self.next_id = self.next_id.wrapping_add(1);
        id
    }

    fn index(&self, id: BlockId) -> Result<usize, Error> {
        self.blocks
            .iter()
            .position(|block| block.id == id)
            .ok_or(Error::UnknownBlock)
    }

    /// Adds the block at `index`, given as `entries` with everything in its
    /// lanes, to `order`: just before the block after it in the same lane.
    fn place(&mut self, index: usize, entries: impl IntoIterator<Item = Entry>) {
        let lane = self.blocks[index].lane;
        let next = self.blocks[index + tree::span(&self.blocks[index..])..].first();
        let position = next
            .filter(|next| next.lane == lane)
            .and_then(|next| self.order.iter().position(|entry| entry.id == next.id))
            .or_else(|| {
                let end = Place {
                    lane,
                    index: usize::MAX,
                };
                tree::position(&self.order, end)
            })
            .unwrap_or(self.order.len());
        self.order.splice(position..position, entries);
    }

    /// How many splits a lane is inside of.
    fn depth(&self, lane: Lane) -> Result<usize, Error> {
        let Lane::Branch(split, _) = lane else {
            return Ok(0);
        };
        let split = &self.blocks[self.index(split)?];
        if !is_split(split.effect) {
            return Err(Error::NoLanes(split.effect.id));
        }
        Ok(1 + self.depth(split.lane)?)
    }

    fn insertion(&mut self, index: usize) -> Command {
        let block = &self.blocks[index];
        let body = if is_split(block.effect) {
            let split = Split::new(&block.values, block.bypassed, self.sample_rate);
            Body::Split(Box::new(split))
        } else {
            let arrived = self.arrived.iter().position(|a| a.block == block.id);
            let unit = match arrived {
                Some(arrived) => self.arrived.swap_remove(arrived).into_unit(&block.values),
                None => block.instantiate(self.sample_rate),
            };
            Body::effect(unit, self.sample_rate)
        };
        self.effects_alive += 1;
        Command::Insert {
            id: block.id,
            body,
            bypassed: block.bypassed,
            stereo: block.stereo,
            peak: Arc::clone(&block.peak),
        }
    }

    fn current_order(&mut self) -> Command {
        self.orders_alive += 1;
        Command::Order(self.order.clone())
    }

    fn send_if_playing(&mut self, command: Command) {
        if self.playing.is_none() {
            self.send([command]);
        }
    }

    /// Sends commands that belong together. The audio thread sees all or none
    /// of them, so it never plays a half-made change.
    fn send<I>(&mut self, commands: I)
    where
        I: IntoIterator<Item = Command, IntoIter: ExactSizeIterator>,
    {
        let commands = commands.into_iter();
        let chunk = self.commands.write_chunk_uninit(commands.len());
        debug_assert!(chunk.is_ok(), "reserve() must be called first");
        if let Ok(chunk) = chunk {
            chunk.fill_from_iter(commands);
        }
    }
}

fn is_split(effect: &Descriptor) -> bool {
    effect.id == SPLIT.id
}

/// How deep the splits in `blocks`, the first one with everything it holds, are
/// nested.
fn height(blocks: &[Block]) -> usize {
    let mut heights: Vec<(BlockId, usize)> = Vec::new();
    for block in blocks.iter().filter(|block| is_split(block.effect)) {
        let outer = match block.lane {
            Lane::Main => None,
            Lane::Branch(split, _) => heights.iter().find(|(id, _)| *id == split),
        };
        heights.push((block.id, outer.map_or(0, |(_, height)| *height) + 1));
    }
    heights.iter().map(|(_, height)| *height).max().unwrap_or(0)
}

fn clamp_gain(db: f32) -> f32 {
    if db.is_nan() {
        return 0.0;
    }
    db.clamp(GAIN_RANGE_DB.0, GAIN_RANGE_DB.1)
}
