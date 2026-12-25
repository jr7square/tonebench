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

use super::{pointer::BoardEvent, session::Block, view::View};
use crate::{
    gear,
    motion::{BlockView, Board, Hover, Input, Intent},
    render::Renderer,
    scene::{Face, Item, PartKind, Pose, Scene},
};

/// Height of gear carried from the drawer, in millimetres.
const CARRY_LIFT: f32 = 18.0;
/// Lean per millimetre per second, and the most it can be, in radians.
const CARRY_TILT: f32 = 0.000_35;
const CARRY_MAX_TILT: f32 = 0.16;
/// How quickly carried gear settles into its place, per second.
const LANDING: f32 = 16.0;

/// Gives every block a face of its own.
///
/// A [`Scene`] does not say which block an item belongs to, but its face can,
/// as long as two blocks with the same effect do not share one. Copies are kept
/// and reused, so there are never more than a full chain needs.
#[derive(Default)]
struct Faces {
    copies: Vec<(&'static str, &'static Face)>,
    used: HashMap<BlockId, (&'static str, &'static Face)>,
}

impl Faces {
    fn get(&mut self, id: BlockId, effect: &'static Descriptor) -> &'static Face {
        if let Some((_, face)) = self.used.get(&id).filter(|(of, _)| *of == effect.id) {
            return face;
        }
        let original = gear::face(effect);
        let copies = self.copies.iter().filter(|(of, _)| *of == effect.id);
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
            self.copies.push((effect.id, copy));
            copy
        });
        self.used.insert(id, (effect.id, face));
        face
    }
}

/// New gear on its way from the drawer to the board.
struct Carry {
    id: BlockId,
    effect: &'static Descriptor,
    /// Where it would go, while it is over the board.
    index: Option<usize>,
    /// Pointer position in board millimetres.
    at: Vec2,
    /// Position at the last step, once there has been one on the board.
    last: Option<Vec2>,
    velocity: Vec2,
}

/// Gear that has just been put down, easing from the hand to its place.
struct Landing {
    id: BlockId,
    from: Pose,
    /// Goes from one to zero.
    left: f32,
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
    blocks: Vec<BlockView>,
    carry: Option<Carry>,
    landing: Option<Landing>,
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
            blocks: Vec::new(),
            carry: None,
            landing: None,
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
        if self.chain != chain {
            self.chain = chain.to_vec();
            self.sync();
        }
    }

    fn sync(&mut self) {
        let carried = self.carry.as_ref().and_then(|carry| {
            let values = carry.effect.params.iter().map(|spec| spec.default);
            let block = Block {
                id: carry.id,
                effect: carry.effect,
                values: values.collect(),
                bypassed: false,
            };
            Some((carry.index?, block))
        });
        let mut chain = self.chain.clone();
        if let Some((index, block)) = carried {
            chain.insert(index.min(chain.len()), block);
        }
        self.faces
            .used
            .retain(|id, _| chain.iter().any(|block| block.id == *id));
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
                }
            })
            .collect();
        let before = std::mem::replace(&mut self.blocks, blocks);
        self.board.sync(&self.blocks);
        let same_gear = before.len() == self.blocks.len()
            && (before.iter().zip(&self.blocks)).all(|(a, b)| std::ptr::eq(a.face, b.face));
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
        let block = self.blocks.iter().find(|block| block.id == hover.id)?;
        Some(&block.face.parts.get(hover.part?)?.kind)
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
            index: None,
            at: Vec2::ZERO,
            last: None,
            velocity: Vec2::ZERO,
        });
    }

    /// What is being carried, and whether it is over the board.
    #[must_use]
    pub fn carried(&self) -> Option<(&'static Descriptor, bool)> {
        let carry = self.carry.as_ref()?;
        Some((carry.effect, carry.index.is_some()))
    }

    /// Moves carried gear to a window position. `on_board` is whether letting
    /// go there would add it.
    pub fn carry_to(&mut self, position: Pos2, on_board: bool) {
        let at = self.view.to_board(position);
        let index = on_board.then(|| {
            let width = self.view.layout_width();
            let others: Vec<_> = (self.blocks.iter())
                .filter(|block| self.chain.iter().any(|other| other.id == block.id))
                .cloned()
                .collect();
            let mut scene = Scene::default();
            resting_board(&others, width).write_scene(&mut scene);
            let centers = others.iter().filter_map(|block| {
                let mut items = scene.items.iter();
                let item = items.find(|item| std::ptr::eq(item.face, block.face))?;
                Some(item.pose.center)
            });
            drop_index(&centers.collect::<Vec<_>>(), at)
        });
        if let Some(carry) = &mut self.carry {
            carry.at = at;
            if carry.index != index {
                if carry.index.is_none() {
                    carry.last = None;
                }
                carry.index = index;
                self.sync();
            }
        }
    }

    /// Lets go. Returns the gear and its chain position if it was over the
    /// board; the caller must add it to the chain and call [`Self::show`].
    pub fn put_down(&mut self) -> Option<(BlockId, &'static Descriptor, usize)> {
        let carry = self.carry.take()?;
        let from = carry.pose();
        let Some(index) = carry.index else {
            self.sync();
            return None;
        };
        if !self.reduced_motion {
            self.landing = Some(Landing {
                id: carry.id,
                from,
                left: 1.0,
            });
        }
        Some((carry.id, carry.effect, index))
    }

    /// Abandons carried gear.
    pub fn cancel_carry(&mut self) {
        if self.carry.take().is_some() {
            self.sync();
        }
    }

    /// Advances by `seconds`. `pointer` is where the pointer is, if it is on
    /// the board. Returns whether anything still moves.
    pub fn step(&mut self, seconds: f32, pointer: Option<Pos2>) -> bool {
        let mut moving = self.board.step(seconds);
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
        if let Some(carry) = &mut self.carry {
            moving |= carry.step(seconds);
        }
        if let Some(landing) = &mut self.landing {
            landing.left *= (-seconds * LANDING).exp();
            if landing.left < 0.002 {
                self.landing = None;
            }
            moving = true;
        }
        moving || panning
    }

    /// Prepares the scene for drawing. `highlight` is a control to mark in
    /// addition to the one under the pointer.
    pub fn compose(&self, highlight: Option<(BlockId, usize)>) {
        let mut scene = self.scene();
        self.board.write_scene(&mut scene);
        scene.camera = self.view.camera();
        if let Some(carry) = self.carry.as_ref().filter(|carry| carry.index.is_some())
            && let Some(index) = self.find(&scene, carry.id)
        {
            let mut item = scene.items.remove(index);
            item.pose = Pose {
                opacity: 1.0,
                ..carry.pose()
            };
            scene.items.push(item);
        }
        if let Some(landing) = &self.landing
            && let Some(index) = self.find(&scene, landing.id)
        {
            let mut item = scene.items.remove(index);
            let (to, from, left) = (item.pose, landing.from, landing.left);
            item.pose = Pose {
                center: to.center.lerp(from.center, left),
                lift: to.lift + (from.lift - to.lift) * left,
                tilt: to.tilt.lerp(from.tilt, left),
                opacity: 1.0,
            };
            scene.items.push(item);
        }
        if let Some((id, param)) = highlight
            && let Some(index) = self.find(&scene, id)
        {
            let item = &mut scene.items[index];
            item.highlighted = item.highlighted.or(knob_part(item.face, param));
        }
    }

    /// Outline of a block in the window, as of the last [`Self::compose`].
    #[must_use]
    pub fn block_rect(&self, id: BlockId) -> Option<Rect> {
        let scene = self.scene();
        let item = &scene.items[self.find(&scene, id)?];
        Some(self.window_rect(item.pose.center, item.face.size))
    }

    /// Outline of a control in the window, as of the last [`Self::compose`].
    #[must_use]
    pub fn knob_rect(&self, id: BlockId, param: usize) -> Option<Rect> {
        let scene = self.scene();
        let item = &scene.items[self.find(&scene, id)?];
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
            self.find(&scene, id).map(|index| {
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
    pub fn paint(&self, area: Rect) -> egui::PaintCallback {
        egui_wgpu::Callback::new_paint_callback(
            area,
            Paint {
                scene: self.scene.clone(),
                size: self.view.size(),
            },
        )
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

    fn find(&self, scene: &Scene, id: BlockId) -> Option<usize> {
        let block = self.blocks.iter().find(|block| block.id == id)?;
        let mut items = scene.items.iter();
        items.position(|item| std::ptr::eq(item.face, block.face))
    }
}

impl Carry {
    fn pose(&self) -> Pose {
        let most = Vec2::splat(CARRY_MAX_TILT);
        Pose {
            center: self.at,
            lift: CARRY_LIFT,
            tilt: (self.velocity * CARRY_TILT).clamp(-most, most),
            opacity: 1.0,
        }
    }

    /// Lets the lean follow the movement since the last step.
    fn step(&mut self, seconds: f32) -> bool {
        let last = self.last.replace(self.at).unwrap_or(self.at);
        if seconds > 0.0 {
            let follow = 1.0 - (-seconds * LANDING).exp();
            self.velocity += ((self.at - last) / seconds - self.velocity) * follow;
        }
        if self.velocity.length() < 1.0 {
            self.velocity = Vec2::ZERO;
        }
        self.velocity != Vec2::ZERO
    }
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

/// Chain position for something dropped `at`, given the centres of the gear in
/// chain order, which runs left to right in rows.
fn drop_index(centers: &[Vec2], at: Vec2) -> usize {
    let mut rows: Vec<std::ops::Range<usize>> = Vec::new();
    for (index, center) in centers.iter().enumerate() {
        match rows.last_mut() {
            Some(row) if center.x > centers[index - 1].x => row.end = index + 1,
            _ => rows.push(index..index + 1),
        }
    }
    let distance = |row: &std::ops::Range<usize>| {
        let height = centers[row.clone()].iter().map(|c| c.y).sum::<f32>() / row.len() as f32;
        (at.y - height).abs()
    };
    let nearest = rows
        .into_iter()
        .min_by(|a, b| distance(a).total_cmp(&distance(b)));
    nearest.map_or(0, |row| {
        let before = centers[row.clone()].iter().filter(|c| c.x < at.x).count();
        row.start + before
    })
}

struct Paint {
    scene: Arc<Mutex<Scene>>,
    size: [u32; 2],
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
    fn dropping_picks_the_nearest_gap() {
        assert_eq!(drop_index(&[], Vec2::new(5.0, 5.0)), 0);
        let centers = [
            Vec2::new(50.0, 60.0),
            Vec2::new(150.0, 70.0),
            Vec2::new(250.0, 60.0),
            Vec2::new(50.0, 200.0),
            Vec2::new(150.0, 200.0),
        ];
        for (x, y, index) in [
            (0.0, 60.0, 0),
            (100.0, 60.0, 1),
            (400.0, 0.0, 3),
            (0.0, 200.0, 3),
            (100.0, 170.0, 4),
            (400.0, 900.0, 5),
        ] {
            assert_eq!(drop_index(&centers, Vec2::new(x, y)), index, "{x} {y}");
        }
    }

    #[test]
    fn twins_have_faces_of_their_own_and_copies_are_reused() {
        let (mut controller, _processor) = tonebench_engine::engine(48_000.0, 64);
        let mut ids = (0..3).map(|_| controller.insert("gain", 0).unwrap());
        let ids = [ids.next(), ids.next(), ids.next()].map(Option::unwrap);
        let gain = tonebench_dsp::find_effect("gain").unwrap();
        let mut faces = Faces::default();
        let first = faces.get(ids[0], gain);
        let second = faces.get(ids[1], gain);
        assert!(!std::ptr::eq(first, second));
        assert!(std::ptr::eq(first, faces.get(ids[0], gain)));
        faces.used.remove(&ids[1]);
        assert!(std::ptr::eq(second, faces.get(ids[2], gain)));
    }
}
