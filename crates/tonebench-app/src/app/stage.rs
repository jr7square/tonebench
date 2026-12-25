//! The board on screen: gear in motion, seen through a [`View`].

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use eframe::{
    egui::{self, Pos2, Rect, vec2},
    egui_wgpu::{self, wgpu},
};
use glam::Vec2;
use tonebench_dsp::Descriptor;
use tonebench_engine::BlockId;

use super::{lanes::Routed as _, pointer::BoardEvent, session::Block, view::View};
use crate::{
    gear,
    motion::{BlockView, Board, Hover, Input, Intent},
    render::{self, Renderer},
    scene::{Face, Item, PartKind, Scene},
};

/// Gives every block a face of its own.
///
/// A [`Scene`] does not say which block an item belongs to, but its face can,
/// as long as two blocks with the same effect do not share one. Copies are kept
/// and reused, so there are never more than a full chain needs.
#[derive(Default)]
struct Faces {
    copies: Vec<(&'static str, &'static Face)>,
    used: HashMap<(BlockId, Part), (&'static str, &'static Face)>,
}

/// The two boxes of a split.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    /// Where its lanes begin. Other gear has only this.
    First,
    /// Where they join.
    Merge,
}

impl Faces {
    fn get(&mut self, id: BlockId, effect: &'static Descriptor) -> &'static Face {
        self.unique((id, Part::First), effect.id, gear::face(effect))
    }

    fn merge(&mut self, id: BlockId) -> &'static Face {
        self.unique((id, Part::Merge), "merge", gear::merge_face())
    }

    fn unique(
        &mut self,
        owner: (BlockId, Part),
        kind: &'static str,
        original: &'static Face,
    ) -> &'static Face {
        if let Some((_, face)) = self.used.get(&owner).filter(|(of, _)| *of == kind) {
            return face;
        }
        let copies = self.copies.iter().filter(|(of, _)| *of == kind);
        let free = std::iter::once(original)
            .chain(copies.map(|(_, face)| *face))
            .find(|face| {
                !self
                    .used
                    .values()
                    .any(|(_, used)| std::ptr::eq(*used, *face))
            });
        let face = free.unwrap_or_else(|| {
            let copy: &'static Face = Box::leak(Box::new(original.clone()));
            self.copies.push((kind, copy));
            copy
        });
        self.used.insert(owner, (kind, face));
        face
    }
}

/// New gear on its way from the drawer to the board.
struct Carry {
    id: BlockId,
    effect: &'static Descriptor,
    /// Whether the board knows about it, which is once it has been over it.
    arrived: bool,
    /// Whether it is over the board now.
    on_board: bool,
}

/// Everything shown on the board.
pub struct Stage {
    /// Where the board is on screen.
    pub view: View,
    board: Board,
    scene: Arc<Mutex<Scene>>,
    faces: Faces,
    /// What the board was last told about.
    chain: Vec<Block>,
    /// Whether the board may show something else than it was told.
    stale: bool,
    blocks: Vec<BlockView>,
    carry: Option<Carry>,
    /// Gear that was let go over the board and waits for [`Intent::Insert`].
    dropped: Option<Carry>,
    reduced_motion: bool,
}

impl Default for Stage {
    fn default() -> Self {
        Self {
            view: View::default(),
            board: Board::new(),
            scene: Arc::default(),
            faces: Faces::default(),
            chain: Vec::new(),
            stale: false,
            blocks: Vec::new(),
            carry: None,
            dropped: None,
            reduced_motion: false,
        }
    }
}

impl Stage {
    /// Whether decorative motion is off.
    #[must_use]
    pub fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    /// Turns decorative motion off or on.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
        self.board.set_reduced_motion(reduced);
    }

    /// Sets where the board is drawn; see [`View::set_area`].
    pub fn set_area(&mut self, area: Rect, clear: Rect, pixels_per_point: f32) {
        if self.view.set_area(area, clear, pixels_per_point) {
            self.fit();
        }
    }

    /// Shows a chain. Does nothing if it is already shown.
    pub fn show(&mut self, chain: &[Block]) {
        if std::mem::take(&mut self.stale) || self.chain != chain {
            self.chain = chain.to_vec();
            self.sync();
        }
    }

    /// Makes the next [`Self::show`] correct controls that the player left
    /// between two steps.
    pub fn straighten(&mut self) {
        self.stale = true;
    }

    fn sync(&mut self) {
        let chain = &self.chain;
        let carried = self.carry.as_ref().map(|carry| carry.id);
        self.faces
            .used
            .retain(|(id, _), _| carried == Some(*id) || chain.iter().any(|block| block.id == *id));
        let blocks = chain
            .iter()
            .map(|block| {
                let params = block.effect.params;
                BlockView {
                    id: block.id,
                    face: self.faces.get(block.id, block.effect),
                    knobs: (params.iter().zip(&block.values))
                        .map(|(spec, value)| spec.to_travel(*value))
                        .collect(),
                    defaults: params
                        .iter()
                        .map(|spec| spec.to_travel(spec.default))
                        .collect(),
                    bypassed: block.bypassed,
                    lane: block.lane,
                    merge: block.is_split().then(|| self.faces.merge(block.id)),
                }
            })
            .collect();
        let before = std::mem::replace(&mut self.blocks, blocks);
        self.board.sync(&self.blocks);
        let same_gear = before.len() == self.blocks.len()
            && (before.iter().zip(&self.blocks))
                .all(|(a, b)| std::ptr::eq(a.face, b.face) && a.lane == b.lane);
        if !same_gear {
            self.fit();
        }
    }

    fn fit(&mut self) {
        let width = self
            .view
            .fit(|width| resting_board(&self.blocks, width).size());
        self.board.set_width(width);
        self.view.set_board(self.board.size());
    }

    /// Forwards pointer input.
    pub fn input(&mut self, event: BoardEvent) {
        match event {
            BoardEvent::Input(input) => self.board.input(input),
            BoardEvent::Wheel { notches, smooth } => {
                if self.hovered_knob().is_some() {
                    self.board.input(Input::Scrolled(notches));
                } else {
                    self.view.wheel(notches, smooth);
                }
            }
        }
    }

    /// Takes the changes the player made.
    pub fn intents(&mut self) -> Vec<Intent> {
        self.board.intents().collect()
    }

    /// What is under the pointer.
    #[must_use]
    pub fn hover(&self) -> Option<Hover> {
        self.board.hover()
    }

    /// The control under the pointer.
    #[must_use]
    pub fn hovered_knob(&self) -> Option<(BlockId, usize)> {
        let hover = self.board.hover()?;
        match self.part(hover)? {
            PartKind::Knob { param, .. } => Some((hover.id, *param)),
            _ => None,
        }
    }

    /// The part under the pointer.
    #[must_use]
    pub fn part(&self, hover: Hover) -> Option<&'static PartKind> {
        let face = controls_of(self.view_of(hover.id)?);
        Some(&face.parts.get(hover.part?)?.kind)
    }

    /// Whether a pedal is being dragged.
    #[must_use]
    pub fn is_dragging(&self) -> bool {
        self.carry.is_some()
            || (self.board.hover()).is_some_and(|hover| hover.active && hover.part.is_none())
    }

    /// Starts carrying new gear.
    pub fn pick_up(&mut self, id: BlockId, effect: &'static Descriptor) {
        self.carry = Some(Carry {
            id,
            effect,
            arrived: false,
            on_board: false,
        });
    }

    /// What is being carried, and whether it is over the board.
    #[must_use]
    pub fn carried(&self) -> Option<(&'static Descriptor, bool)> {
        let carry = self.carry.as_ref()?;
        Some((carry.effect, carry.on_board))
    }

    /// Moves carried gear to a window position. `on_board` is whether letting
    /// go there would add it.
    pub fn carry_to(&mut self, position: Pos2, on_board: bool) {
        let at = self.view.to_board(position);
        let Some(carry) = &mut self.carry else {
            return;
        };
        carry.on_board = on_board;
        if carry.arrived {
            self.board.input(Input::Moved(on_board.then_some(at)));
        } else if on_board {
            carry.arrived = true;
            // The block will have this face, by which the board knows it.
            let face = self.faces.get(carry.id, carry.effect);
            self.board.carry(face, at);
        }
    }

    /// Lets go. Over the board, that leads to [`Intent::Insert`].
    pub fn put_down(&mut self) {
        if let Some(carry) = self.carry.take()
            && carry.arrived
        {
            self.board.input(Input::Released);
            self.dropped = Some(carry);
        }
    }

    /// The gear that [`Intent::Insert`] is about.
    pub fn take_dropped(&mut self) -> Option<(BlockId, &'static Descriptor)> {
        self.dropped.take().map(|carry| (carry.id, carry.effect))
    }

    /// Abandons carried gear.
    pub fn cancel_carry(&mut self) {
        if self.carry.take().is_some_and(|carry| carry.arrived) {
            self.board.input(Input::Cancel);
        }
    }

    /// Marks the control that has the keyboard.
    pub fn set_focus(&mut self, focus: Option<(BlockId, usize)>) {
        self.board.set_focus(focus.and_then(|(id, param)| {
            let face = controls_of(self.view_of(id)?);
            Some((id, Some(knob_part(face, param)?)))
        }));
    }

    /// Advances by `seconds`. `pointer` is where the pointer is, if it is on
    /// the board. Returns whether anything still moves.
    pub fn step(&mut self, seconds: f32, pointer: Option<Pos2>) -> bool {
        let moving = self.board.step(seconds);
        let dragging = self.is_dragging();
        if !dragging {
            self.view.set_board(self.board.size());
        }
        let mut panning = if self.reduced_motion {
            self.view.settle();
            false
        } else {
            self.view.step(seconds)
        };
        if let Some(pointer) = pointer.filter(|_| dragging) {
            panning |= self.view.drag_near_edge(pointer, seconds);
        }
        if let Some(pointer) = pointer.filter(|_| panning) {
            // The board moved under a pointer that did not.
            let at = self.view.to_board(pointer);
            self.board.input(Input::Moved(Some(at)));
        }
        moving || panning
    }

    /// Prepares the scene for drawing.
    pub fn compose(&self) {
        let mut scene = self.scene();
        self.board.write_scene(&mut scene);
        scene.camera = self.view.camera();
    }

    /// Outline of a block in the window, as of the last [`Self::compose`]. For a
    /// split, that is the box where its lanes begin.
    #[must_use]
    pub fn block_rect(&self, id: BlockId) -> Option<Rect> {
        self.face_rect(self.view_of(id)?.face)
    }

    /// Outline of the box where the lanes of a split join.
    #[must_use]
    pub fn merge_rect(&self, id: BlockId) -> Option<Rect> {
        self.face_rect(self.view_of(id)?.merge?)
    }

    fn face_rect(&self, face: &'static Face) -> Option<Rect> {
        let scene = self.scene();
        let item = &scene.items[find(&scene, face)?];
        Some(self.window_rect(item.pose.center, item.face.size))
    }

    /// Outline of a control in the window, as of the last [`Self::compose`].
    #[must_use]
    pub fn knob_rect(&self, id: BlockId, param: usize) -> Option<Rect> {
        let face = controls_of(self.view_of(id)?);
        let scene = self.scene();
        let item = &scene.items[find(&scene, face)?];
        let part = &item.face.parts[knob_part(item.face, param)?];
        let PartKind::Knob { radius, .. } = part.kind else {
            return None;
        };
        let center = item.pose.center + part.center;
        Some(self.window_rect(center, Vec2::splat(radius * 2.0)))
    }

    /// Scrolls so that a block can be seen.
    pub fn reveal(&mut self, id: BlockId) {
        const MARGIN: f32 = 12.0;
        let range = {
            let scene = self.scene();
            let face = self.view_of(id).map(|block| block.face);
            face.and_then(|face| find(&scene, face)).map(|index| {
                let Item { pose, face, .. } = &scene.items[index];
                let half = face.size.y / 2.0 + MARGIN;
                (pose.center.y - half, pose.center.y + half)
            })
        };
        if let Some((top, bottom)) = range {
            self.view.reveal(top, bottom);
        }
    }

    /// The shape that draws the board.
    #[must_use]
    pub fn paint(&self, ctx: &egui::Context, area: Rect) -> egui::PaintCallback {
        paint(ctx, area, &self.scene, self.view.size())
    }

    fn window_rect(&self, center: Vec2, size: Vec2) -> Rect {
        let scale = self.view.scale();
        Rect::from_center_size(
            self.view.to_window(center),
            vec2(size.x * scale, size.y * scale),
        )
    }

    fn scene(&self) -> MutexGuard<'_, Scene> {
        self.scene.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn view_of(&self, id: BlockId) -> Option<&BlockView> {
        self.blocks.iter().find(|block| block.id == id)
    }
}

fn find(scene: &Scene, face: &Face) -> Option<usize> {
    let mut items = scene.items.iter();
    items.position(|item| std::ptr::eq(item.face, face))
}

/// The face that has the block's controls.
fn controls_of(block: &BlockView) -> &'static Face {
    block.merge.unwrap_or(block.face)
}

/// A board with nothing going on, to find out where gear would be.
fn resting_board(blocks: &[BlockView], width: f32) -> Board {
    let mut board = Board::new();
    board.set_reduced_motion(true);
    board.set_width(width);
    board.sync(blocks);
    board
}

fn knob_part(face: &Face, wanted: usize) -> Option<usize> {
    let is_wanted =
        |kind: &PartKind| matches!(kind, PartKind::Knob { param, .. } if *param == wanted);
    face.parts.iter().position(|part| is_wanted(&part.kind))
}

/// The shape that draws a scene, with a size in pixels.
pub fn paint(
    ctx: &egui::Context,
    area: Rect,
    scene: &Arc<Mutex<Scene>>,
    size: [u32; 2],
) -> egui::PaintCallback {
    let paint = Paint {
        scene: scene.clone(),
        size,
        ctx: ctx.clone(),
    };
    egui_wgpu::Callback::new_paint_callback(area, paint)
}

struct Paint {
    scene: Arc<Mutex<Scene>>,
    size: [u32; 2],
    ctx: egui::Context,
}

/// The usual way to use the graphics hardware, letting the renderer time itself.
pub fn graphics_setup() -> egui_wgpu::WgpuSetup {
    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    let usual = setup.device_descriptor.clone();
    setup.device_descriptor = Arc::new(move |adapter| {
        let mut device = usual(adapter);
        device.required_features |= render::useful_features(adapter);
        device
    });
    setup.into()
}

/// Creates the renderer where [`Stage::paint`] finds it.
pub fn install_renderer(state: &egui_wgpu::RenderState) {
    let renderer = Renderer::new(&state.device, &state.queue, state.target_format);
    let mut egui = state.renderer.write();
    egui.callback_resources.insert(renderer);
}

impl egui_wgpu::CallbackTrait for Paint {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(renderer) = resources.get_mut::<Renderer>() {
            let scene = self.scene.lock().unwrap_or_else(PoisonError::into_inner);
            renderer.prepare(device, queue, encoder, &scene, self.size);
            if renderer.is_draft() {
                self.ctx.request_repaint();
            }
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if let Some(renderer) = resources.get::<Renderer>() {
            renderer.paint(pass);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twins_have_faces_of_their_own_and_copies_are_reused() {
        let ids = [1, 2, 3].map(BlockId::new);
        let gain = tonebench_dsp::find_effect("gain").unwrap();
        let mut faces = Faces::default();
        let first = faces.get(ids[0], gain);
        let second = faces.get(ids[1], gain);
        assert!(!std::ptr::eq(first, second));
        assert!(std::ptr::eq(first, faces.get(ids[0], gain)));
        faces.used.remove(&(ids[1], Part::First));
        assert!(std::ptr::eq(second, faces.get(ids[2], gain)));
        // The boxes of a split must differ too, even if they look the same.
        let split = faces.get(ids[1], &tonebench_engine::SPLIT);
        assert!(!std::ptr::eq(split, faces.merge(ids[1])));
    }
}
