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
use tonebench_engine::{BlockId, SPLIT};

use super::{
    lanes::Routed as _,
    library::models::Gear,
    pictures,
    pointer::BoardEvent,
    session::{Block, ChosenFile},
    stereo,
    view::View,
};
use crate::{
    gear::{self, Look},
    motion::{BlockView, Board, Hover, Input, Intent, Measure, Placement},
    render::{self, Renderer},
    scene::{Face, PartKind, Scene},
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
    fn get(
        &mut self,
        id: BlockId,
        effect: &'static Descriptor,
        look: Option<Look>,
    ) -> &'static Face {
        let (kind, face) = match look {
            Some(look) => (look.id(), gear::captured_face(effect, look)),
            None => (effect.id, gear::face(effect)),
        };
        self.unique((id, Part::First), kind, face)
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

/// Zoom in percent below which knobs are too small to read and to turn, and above
/// which they are large enough again. The two differ so that a size in between
/// does not make them come and go.
const TOO_SMALL: f32 = 50.0;
const LARGE_ENOUGH: f32 = 56.0;

/// New gear on its way from the drawer to the board.
struct Carry {
    id: BlockId,
    gear: Gear,
    /// Whether the board knows about it, which is once it has been over it.
    arrived: bool,
    /// Whether it is over the board now.
    on_board: bool,
}

/// The bare board in the player's hand.
#[derive(Clone, Copy)]
struct Grab {
    /// The place that is held, on the board.
    place: Vec2,
    /// Where the pointer was at first.
    start: Option<Pos2>,
    /// Whether it went anywhere, which makes this more than a click.
    moved: bool,
}

/// How far the pointer goes in a click, in points.
const CLICK: f32 = 4.0;

/// Everything shown on the board.
pub struct Stage {
    /// Where the board is on screen.
    pub view: View,
    board: Board,
    scene: Arc<Mutex<Scene>>,
    faces: Faces,
    /// What the gear in captures looks like: nothing where that cannot be told or
    /// is still being found out.
    looks: HashMap<ChosenFile, Option<Look>>,
    /// What the board was last told about.
    chain: Vec<Block>,
    tempo: f32,
    /// Whether the board may show something else than it was told.
    stale: bool,
    blocks: Vec<BlockView>,
    carry: Option<Carry>,
    /// Gear that was let go over the board and waits for [`Intent::Insert`].
    dropped: Option<Carry>,
    /// How the player holds the bare board to move it about.
    grabbed: Option<Grab>,
    /// Whether the board is seen from so far away that its knobs are too small.
    far: bool,
    reduced_motion: bool,
}

impl Default for Stage {
    fn default() -> Self {
        Self {
            view: View::default(),
            board: Board::new().with_ends(gear::end_faces()),
            scene: Arc::default(),
            faces: Faces::default(),
            looks: HashMap::new(),
            chain: Vec::new(),
            tempo: 120.0,
            stale: false,
            blocks: Vec::new(),
            carry: None,
            dropped: None,
            grabbed: None,
            far: false,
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

    /// Sets where the board is drawn; see [`View::set_area`]. A panel covers the
    /// lowest `dock` points of `clear`.
    pub fn set_area(&mut self, area: Rect, clear: Rect, dock: f32, pixels_per_point: f32) {
        if self.view.set_area(area, clear, pixels_per_point) {
            self.fit();
        }
        self.view.set_dock(dock);
        let limit = if self.far { LARGE_ENOUGH } else { TOO_SMALL };
        self.far = self.view.undocked_percent() < limit;
        self.board.set_out_of_reach(self.far);
    }

    /// Whether the board is seen from so far away that its knobs are too small to
    /// use. It does not depend on what is docked, so a panel that appears because
    /// of this cannot make itself disappear.
    #[must_use]
    pub fn is_far(&self) -> bool {
        self.far
    }

    /// Shows a chain. Does nothing if it is already shown.
    pub fn show(&mut self, chain: &[Block], tempo: f32) {
        self.tempo = tempo;
        if std::mem::take(&mut self.stale) || self.chain != chain {
            self.chain = chain.to_vec();
            self.sync();
        }
    }

    /// Captures in a chain that this has not been asked about before. The answers
    /// go to [`Self::set_look`].
    pub fn unknown_captures(&mut self, chain: &[Block]) -> Vec<ChosenFile> {
        let mut unknown = Vec::new();
        for block in chain {
            if let Some(file) = &block.file
                && !self.looks.contains_key(file)
            {
                self.looks.insert(file.clone(), None);
                unknown.push(file.clone());
            }
        }
        unknown
    }

    /// Makes blocks with this capture look like its gear.
    pub fn set_look(&mut self, file: ChosenFile, look: Option<Look>) {
        self.stale |= look.is_some();
        self.looks.insert(file, look);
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
        let signals = stereo::signals(chain);
        let blocks = chain
            .iter()
            .zip(signals)
            .map(|(block, stereo)| {
                let look = block.file.as_ref().and_then(|file| self.looks.get(file));
                let look = look.copied().flatten();
                BlockView {
                    id: block.id,
                    face: self.faces.get(block.id, block.effect, look),
                    knobs: block.travels(),
                    defaults: block.default_travels(),
                    notches: block.notches(self.tempo),
                    bypassed: block.bypassed,
                    lane: block.lane,
                    merge: block.is_split().then(|| self.faces.merge(block.id)),
                    stereo,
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
        let measure = Measure::new(&self.blocks, gear::end_faces());
        let width = self.view.fit(|width| measure.size(width));
        self.board.set_width(width);
        self.view.set_board(self.board.filled());
    }

    /// Forwards pointer input.
    pub fn input(&mut self, event: BoardEvent) {
        match event {
            BoardEvent::Input(input) => {
                // To the board, which moved along, this would look like a click.
                let is_pulled = self.grabbed.is_some_and(|grab| grab.moved);
                self.board.input(match input {
                    Input::Released if is_pulled => Input::Cancel,
                    input => input,
                });
                self.grabbed = match input {
                    Input::Pressed(place) | Input::DoubleClicked(place) => {
                        self.board.hover().is_none().then_some(Grab {
                            place,
                            start: None,
                            moved: false,
                        })
                    }
                    Input::Released | Input::Cancel => None,
                    _ => self.grabbed,
                };
            }
            BoardEvent::Zoom { factor, at, smooth } => {
                let percent = self.view.percent() * factor;
                self.view.zoom_to(percent, at, smooth);
            }
            BoardEvent::Wheel {
                notches,
                scroll,
                smooth,
            } => {
                if self.hovered_knob().is_some() {
                    self.board.input(Input::Scrolled(notches));
                } else {
                    self.view.wheel(scroll, smooth);
                }
            }
        }
    }

    /// Whether the player holds the bare board.
    #[must_use]
    pub fn is_grabbed(&self) -> bool {
        self.grabbed.is_some()
    }

    /// Moves the board along if the player holds it.
    pub fn pull_to(&mut self, pointer: Pos2) {
        if let Some(grab) = &mut self.grabbed {
            let start = *grab.start.get_or_insert(pointer);
            grab.moved |= start.distance(pointer) > CLICK;
            if grab.moved {
                self.view.hold(grab.place, pointer);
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
            PartKind::Knob { param, .. } | PartKind::Toggle { param, .. } => {
                Some((hover.id, *param))
            }
            _ => None,
        }
    }

    /// The part under the pointer.
    #[must_use]
    pub fn part(&self, hover: Hover) -> Option<&'static PartKind> {
        let block = self.view_of(hover.id)?;
        let face = if hover.merge {
            block.merge?
        } else {
            block.face
        };
        Some(&face.parts.get(hover.part?)?.kind)
    }

    /// Whether a pedal is being dragged.
    #[must_use]
    pub fn is_dragging(&self) -> bool {
        self.carry.is_some()
            || (self.board.hover()).is_some_and(|hover| hover.active && hover.part.is_none())
    }

    /// Starts carrying new gear.
    pub fn pick_up(&mut self, id: BlockId, gear: Gear) {
        self.carry = Some(Carry {
            id,
            gear,
            arrived: false,
            on_board: false,
        });
    }

    /// What is being carried, and whether it is over the board.
    #[must_use]
    pub fn carried(&self) -> Option<(&Gear, bool)> {
        let carry = self.carry.as_ref()?;
        Some((&carry.gear, carry.on_board))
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
            let Gear { effect, look, .. } = carry.gear;
            let face = self.faces.get(carry.id, effect, look);
            if effect.id == SPLIT.id {
                self.board.carry_split(face, self.faces.merge(carry.id), at);
            } else {
                self.board.carry(face, at);
            }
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
    pub fn take_dropped(&mut self) -> Option<(BlockId, Gear)> {
        self.dropped.take().map(|carry| (carry.id, carry.gear))
    }

    /// Abandons carried gear.
    pub fn cancel_carry(&mut self) {
        if self.carry.take().is_some_and(|carry| carry.arrived) {
            self.board.input(Input::Cancel);
        }
    }

    /// Marks the control that has the keyboard.
    pub fn set_focus(&mut self, focus: Option<(BlockId, usize)>) {
        self.board.focus_knob(focus);
    }

    /// Advances by `seconds`. `pointer` is where the pointer is, if it is on
    /// the board. Returns whether anything still moves.
    pub fn step(&mut self, seconds: f32, pointer: Option<Pos2>) -> bool {
        let moving = self.board.step(seconds);
        let dragging = self.is_dragging();
        if !dragging {
            self.view.set_board(self.board.filled());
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

    /// Outline of a block in the window. For a split, that is the box where its
    /// lanes begin.
    #[must_use]
    pub fn block_rect(&self, id: BlockId) -> Option<Rect> {
        self.box_rect(id, false)
    }

    /// Outline of the box where the lanes of a split join.
    #[must_use]
    pub fn merge_rect(&self, id: BlockId) -> Option<Rect> {
        self.box_rect(id, true)
    }

    fn box_rect(&self, id: BlockId, merge: bool) -> Option<Rect> {
        let Placement { face, center } = self.board.placement(id, merge)?;
        Some(self.window_rect(center, face.size))
    }

    /// Outlines of where every box being dragged would land, and of the box.
    pub fn landing_rects(&self) -> impl Iterator<Item = [Rect; 2]> + '_ {
        self.board.landing_boxes().map(|(place, now)| {
            [place.center, now].map(|center| self.window_rect(center, place.face.size))
        })
    }

    /// Outline of a control in the window.
    #[must_use]
    pub fn knob_rect(&self, id: BlockId, param: usize) -> Option<Rect> {
        let (center, radius) = self.board.knob_placement(id, param)?;
        Some(self.window_rect(center, Vec2::splat(radius * 2.0)))
    }

    /// What the boxes of a block look like, of which a split has two.
    #[must_use]
    pub fn boxes(&self, id: BlockId) -> Vec<&'static Face> {
        let block = self.view_of(id);
        block.map_or(Vec::new(), |block| {
            std::iter::once(block.face).chain(block.merge).collect()
        })
    }

    /// Scrolls so that a block can be seen, or the part of it with its
    /// controls.
    pub fn reveal(&mut self, id: BlockId, controls: bool) {
        const MARGIN: f32 = 12.0;
        let merge = controls && self.view_of(id).is_some_and(|block| block.merge.is_some());
        if let Some(Placement { face, center }) = self.board.placement(id, merge) {
            let half = face.size / 2.0 + MARGIN;
            self.view.reveal(center - half, center + half);
        }
    }

    /// The shape that draws the board.
    #[must_use]
    pub fn paint(&self, ctx: &egui::Context, area: Rect) -> egui::PaintCallback {
        paint(ctx, Surface::Board, area, &self.scene, self.view.size())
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

    /// Size in millimetres of what a block looks like.
    #[cfg(test)]
    pub fn block_size(&self, id: BlockId) -> Option<Vec2> {
        self.view_of(id).map(|block| block.face.size)
    }

    fn view_of(&self, id: BlockId) -> Option<&BlockView> {
        self.blocks.iter().find(|block| block.id == id)
    }
}

/// What is drawn. Each has a renderer of its own, which keeps its last picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    /// The board, or whatever takes its place.
    Board,
    /// A panel in front of it.
    Panel,
}

struct Renderers {
    board: Renderer,
    panel: Renderer,
}

impl Renderers {
    fn get(&self, surface: Surface) -> &Renderer {
        match surface {
            Surface::Board => &self.board,
            Surface::Panel => &self.panel,
        }
    }
}

/// The shape that draws a scene, with a size in pixels. `area` may be partly
/// outside of the window.
pub fn paint(
    ctx: &egui::Context,
    surface: Surface,
    area: Rect,
    scene: &Arc<Mutex<Scene>>,
    size: [u32; 2],
) -> egui::PaintCallback {
    let paint = Paint {
        surface,
        corner: (area.min.to_vec2() * ctx.pixels_per_point()).round(),
        scene: scene.clone(),
        size,
        ctx: ctx.clone(),
    };
    egui_wgpu::Callback::new_paint_callback(area, paint)
}

struct Paint {
    surface: Surface,
    /// Top left of the picture in pixels.
    corner: egui::Vec2,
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

/// Creates the renderer where [`Stage::paint`] finds it. Artwork may be painted
/// `in_background`.
pub fn install_renderer(state: &egui_wgpu::RenderState, in_background: bool) {
    let mut renderer = Renderer::new(&state.device, &state.queue, state.target_format);
    if in_background {
        renderer.paint_in_background(&state.device, &state.queue, pictures::stand_ins());
    }
    let panel = renderer.sibling(&state.device, &state.queue);
    let renderers = Renderers {
        board: renderer,
        panel,
    };
    let mut egui = state.renderer.write();
    egui.callback_resources.insert(renderers);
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
        if let Some(renderers) = resources.get_mut::<Renderers>() {
            let renderer = match self.surface {
                Surface::Board => &mut renderers.board,
                Surface::Panel => &mut renderers.panel,
            };
            let scene = self.scene.lock().unwrap_or_else(PoisonError::into_inner);
            renderer.prepare(device, queue, encoder, &scene, self.size);
            if renderer.is_draft() {
                self.ctx.request_repaint();
            } else if renderer.is_painting() {
                self.ctx
                    .request_repaint_after(std::time::Duration::from_millis(15));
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
        if let Some(renderers) = resources.get::<Renderers>() {
            // Unlike the viewport that was set, this one is not cut off at the edge
            // of the window, where a panel slides in.
            let [width, height] = self.size.map(|side| side as f32);
            pass.set_viewport(self.corner.x, self.corner.y, width, height, 0.0, 1.0);
            renderers.get(self.surface).paint(pass);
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
        let first = faces.get(ids[0], gain, None);
        let second = faces.get(ids[1], gain, None);
        assert!(!std::ptr::eq(first, second));
        assert!(std::ptr::eq(first, faces.get(ids[0], gain, None)));
        faces.used.remove(&(ids[1], Part::First));
        assert!(std::ptr::eq(second, faces.get(ids[2], gain, None)));
        // The boxes of a split must differ too, even if they look the same.
        let split = faces.get(ids[1], &tonebench_engine::SPLIT, None);
        let merge = faces.merge(ids[1]);
        assert!(!std::ptr::eq(split, merge));
        assert!(!std::ptr::eq(merge, faces.merge(ids[2])));
    }
}
