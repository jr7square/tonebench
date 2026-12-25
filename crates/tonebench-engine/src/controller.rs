use rtrb::{Consumer, Producer};
use tonebench_dsp::{Descriptor, Effect, find_effect};

use crate::{
    BlockId, Command, Garbage, MAX_BLOCKS, MAX_EFFECTS, MAX_SLOTS, Order, Preset, PresetBlock,
    PresetError,
};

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
    /// The block is not in the chain.
    #[error("no such block")]
    UnknownBlock,
    /// The chain is at [`MAX_BLOCKS`].
    #[error("a chain holds at most {MAX_BLOCKS} blocks")]
    ChainFull,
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
    effect: &'static Descriptor,
    values: Vec<f32>,
    bypassed: bool,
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

    fn new(id: BlockId, effect: &'static Descriptor) -> Self {
        Self {
            id,
            effect,
            values: effect.params.iter().map(|p| p.default).collect(),
            bypassed: false,
        }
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

    fn instantiate(&self, sample_rate: f32) -> Box<dyn Effect> {
        let mut effect = (self.effect.create)(sample_rate);
        for (index, value) in self.values.iter().enumerate() {
            effect.set_param(index, *value);
        }
        effect.reset();
        effect
    }
}

/// UI half of the engine. Calls return immediately and never wait for audio.
pub struct Controller {
    sample_rate: f32,
    commands: Producer<Command>,
    garbage: Consumer<Garbage>,
    blocks: Vec<Block>,
    /// Every block the processor still has, including departing ones.
    order: Vec<BlockId>,
    effects_alive: usize,
    next_id: u32,
}

impl Controller {
    pub(crate) fn new(
        sample_rate: f32,
        commands: Producer<Command>,
        garbage: Consumer<Garbage>,
    ) -> Self {
        Self {
            sample_rate,
            commands,
            garbage,
            blocks: Vec::new(),
            order: Vec::new(),
            effects_alive: 0,
            next_id: 1,
        }
    }

    /// The chain, from input to output.
    #[must_use]
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// Frees effects the audio thread has finished with. Every change does
    /// this too; also call it regularly, for example once per UI frame.
    pub fn collect(&mut self) {
        while let Ok(garbage) = self.garbage.pop() {
            match garbage {
                Garbage::Effect(effect) => {
                    drop(effect);
                    self.effects_alive -= 1;
                }
                Garbage::Block(id) => self.order.retain(|other| *other != id),
            }
        }
    }

    /// Adds an effect at `index`, or at the end if `index` is past it.
    pub fn insert(&mut self, effect: &str, index: usize) -> Result<BlockId, Error> {
        let effect = lookup(effect)?;
        if self.blocks.len() >= MAX_BLOCKS {
            return Err(Error::ChainFull);
        }
        self.reserve(2, 1, 1)?;
        let id = self.new_id();
        self.add(Block::new(id, effect), index);
        self.send_order();
        Ok(id)
    }

    /// Removes a block.
    pub fn remove(&mut self, id: BlockId) -> Result<(), Error> {
        let index = self.index(id)?;
        self.reserve(1, 0, 0)?;
        self.blocks.remove(index);
        self.send(Command::Remove(id));
        Ok(())
    }

    /// Moves a block so that it ends up at `index`.
    pub fn move_to(&mut self, id: BlockId, index: usize) -> Result<(), Error> {
        let from = self.index(id)?;
        let to = index.min(self.blocks.len() - 1);
        if from == to {
            return Ok(());
        }
        self.reserve(1, 0, 0)?;
        let block = self.blocks.remove(from);
        self.blocks.insert(to, block);
        self.order.retain(|other| *other != id);
        let position = self.order_position(to);
        self.order.insert(position, id);
        self.send_order();
        Ok(())
    }

    /// Exchanges a block's effect in place. Its bypass state and any
    /// parameters with matching identifiers carry over.
    pub fn replace(&mut self, id: BlockId, effect: &str) -> Result<(), Error> {
        let effect = lookup(effect)?;
        let index = self.index(id)?;
        self.reserve(1, 1, 0)?;
        let old = &self.blocks[index];
        let mut new = Block::new(id, effect);
        new.bypassed = old.bypassed;
        for (value, spec) in new.values.iter_mut().zip(effect.params) {
            if let Ok(i) = old.param_index(spec.id) {
                *value = spec.clamp(old.values[i]);
            }
        }
        let instance = new.instantiate(self.sample_rate);
        self.blocks[index] = new;
        self.effects_alive += 1;
        self.send(Command::Replace(id, instance));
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
        self.send(Command::Param(id, param, value));
        Ok(())
    }

    /// Switches a block off or on.
    pub fn set_bypassed(&mut self, id: BlockId, bypassed: bool) -> Result<(), Error> {
        let index = self.index(id)?;
        self.reserve(1, 0, 0)?;
        self.blocks[index].bypassed = bypassed;
        self.send(Command::Bypass(id, bypassed));
        Ok(())
    }

    /// Replaces the whole chain with a preset.
    pub fn load(&mut self, preset: &Preset) -> Result<(), Error> {
        if preset.blocks.len() > MAX_BLOCKS {
            return Err(Error::ChainFull);
        }
        let mut new = Vec::with_capacity(preset.blocks.len());
        for source in &preset.blocks {
            let mut block = Block::new(self.new_id(), lookup(&source.effect)?);
            block.bypassed = source.bypassed;
            for (param, value) in &source.params {
                let index = block.param_index(param)?;
                block.values[index] = block.effect.params[index].clamp(*value);
            }
            new.push(block);
        }
        let count = new.len();
        self.reserve(2 + self.blocks.len() + 2 * count, count, count)?;
        self.send(Command::Duck);
        for block in std::mem::take(&mut self.blocks) {
            self.send(Command::Remove(block.id));
        }
        for block in new {
            self.add(block, usize::MAX);
        }
        self.send_order();
        Ok(())
    }

    /// Captures the chain as a preset.
    #[must_use]
    pub fn preset(&self, name: &str) -> Preset {
        let blocks = self.blocks.iter().map(|block| PresetBlock {
            effect: block.effect.id.to_owned(),
            bypassed: block.bypassed,
            params: (block.effect.params.iter().zip(&block.values))
                .map(|(spec, value)| (spec.id.to_owned(), *value))
                .collect(),
        });
        Preset::new(name, blocks.collect())
    }

    /// Checks that a whole change fits before any of it is sent.
    fn reserve(&mut self, commands: usize, effects: usize, slots: usize) -> Result<(), Error> {
        self.collect();
        let fits = self.commands.slots() >= commands
            && self.effects_alive + effects <= MAX_EFFECTS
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

    /// Position in `order` just before the block after `index`.
    fn order_position(&self, index: usize) -> usize {
        self.blocks
            .get(index + 1)
            .and_then(|next| self.order.iter().position(|id| *id == next.id))
            .unwrap_or(self.order.len())
    }

    /// Sends one or two commands. The caller sends the order afterwards.
    fn add(&mut self, block: Block, index: usize) {
        let index = index.min(self.blocks.len());
        let id = block.id;
        let bypassed = block.bypassed;
        let effect = block.instantiate(self.sample_rate);
        self.blocks.insert(index, block);
        let position = self.order_position(index);
        self.order.insert(position, id);
        self.effects_alive += 1;
        self.send(Command::Insert(id, effect));
        if bypassed {
            self.send(Command::Bypass(id, true));
        }
    }

    fn send_order(&mut self) {
        let mut ids = [BlockId::default(); MAX_SLOTS];
        ids[..self.order.len()].copy_from_slice(&self.order);
        self.send(Command::Order(Order {
            ids,
            len: self.order.len(),
        }));
    }

    fn send(&mut self, command: Command) {
        let sent = self.commands.push(command).is_ok();
        debug_assert!(sent, "reserve() must be called first");
    }
}

fn lookup(id: &str) -> Result<&'static Descriptor, Error> {
    find_effect(id).ok_or_else(|| Error::UnknownEffect(id.to_owned()))
}
