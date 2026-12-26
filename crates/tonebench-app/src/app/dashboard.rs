//! The knobs dashboard: the controls of the selected gear, large, at the bottom of
//! the window. It slides up when the board is seen from too far away to use the
//! knobs on it.
//!
//! It is a [`Board`] with a single piece of gear on it, a [`console`]. So it feels
//! exactly like the real thing: the same turning, wheel, reset and undo steps.

use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Ui, pos2, vec2};
use glam::Vec2;
use tonebench_engine::{BlockId, Lane};

use super::{
    effects::file_need,
    notes::{self, Note},
    pointer::{BoardEvent, Pointer},
    session::Block,
    stage::{self, Surface},
    style, tempo, value,
    view::FOLLOW,
};
use crate::{
    gear::console::{Console, Layout, TempoPlaces, console},
    motion::{BlockView, Board, Input, Intent},
    scene::{Camera, Face, PartKind, Scene},
};

/// Height as a share of the window, and its limits in points. It is the same for
/// all gear, so that the board stays put while the player goes from one to another.
const SHARE: f32 = 0.28;
const HEIGHTS: std::ops::RangeInclusive<f32> = 158.0..=236.0;
/// What is left to slide that is no longer visible.
const CLOSE_ENOUGH: f32 = 0.002;
/// How quickly the switch to tap with goes down and up, per second.
const PLUNGE: f32 = 70.0;
/// Type sizes of names and values, which grow with the knobs.
const LABEL: std::ops::RangeInclusive<f32> = 10.5..=14.0;
const VALUE: std::ops::RangeInclusive<f32> = 11.0..=17.0;
const LABEL_SIZE: f32 = 3.0;
const VALUE_SIZE: f32 = 3.9;

/// The dashboard, open or not.
pub struct Dashboard {
    board: Board,
    scene: Arc<Mutex<Scene>>,
    pointer: Pointer,
    shown: Option<Shown>,
    /// Where it would be if it were open, in points.
    place: Rect,
    /// Points per millimetre.
    scale: f32,
    /// Whether it should be open, and how far it is.
    tempo: f32,
    wanted: bool,
    open: f32,
    /// How far the switch to tap with is down, and whether it still goes there.
    tapped: f32,
    tapping: bool,
}

/// The first word of a name, for where the rest has no room. The whole name if
/// that would be the same for another parameter.
fn short_name(spec: &tonebench_dsp::ParamSpec, all: &[tonebench_dsp::ParamSpec]) -> &'static str {
    let first = |name: &'static str| name.split(' ').next().unwrap_or(name);
    let word = first(spec.name);
    let count = all.iter().filter(|other| first(other.name) == word).count();
    if count > 1 { spec.name } else { word }
}

/// Where the controls for the tempo are in the window.
#[derive(Clone, Copy, Debug)]
pub struct TempoRects {
    /// The switch to tap with.
    pub tap: Rect,
    /// The light beside it.
    pub lamp: Rect,
    /// Its label.
    pub label: Rect,
    /// Free time and note lengths.
    pub notes: Rect,
}

/// The gear it is about.
struct Shown {
    block: Block,
    console: &'static Console,
}

impl Default for Dashboard {
    fn default() -> Self {
        Self {
            board: Board::new(),
            scene: Arc::default(),
            pointer: Pointer::default(),
            shown: None,
            place: Rect::ZERO,
            scale: 1.0,
            tempo: 120.0,
            wanted: false,
            open: 0.0,
            tapped: 0.0,
            tapping: false,
        }
    }
}

impl Dashboard {
    /// Height it takes from a window of this height while it is open.
    #[must_use]
    pub fn height(window: f32) -> f32 {
        (window * SHARE)
            .clamp(*HEIGHTS.start(), *HEIGHTS.end())
            .round()
    }

    /// Sets where it goes when it is open.
    pub fn set_place(&mut self, place: Rect) {
        self.place = place;
    }

    /// Opens it for a block that looks like `boxes`, or closes it.
    pub fn show(&mut self, block: Option<(&Block, Vec<&'static Face>)>, tempo: f32) {
        self.tempo = tempo;
        self.wanted = block.is_some();
        let Some((block, boxes)) = block else {
            return;
        };
        let size = Vec2::new(self.place.width(), self.place.height());
        let (layout, scale) = {
            let has_tempo = !notes::of_tempo(block.effect).is_empty();
            Layout::best(block.effect.params.len(), has_tempo, size)
        };
        self.scale = scale;
        // Gear that plays a file goes by the name of the file.
        let named = file_need(block.effect).is_none();
        let console = console(block.effect, named, &boxes, layout);
        let before = self.shown.as_ref();
        let is_new = before.is_none_or(|shown| {
            shown.block.id != block.id || !std::ptr::eq(shown.console, console)
        });
        if !is_new && before.is_some_and(|shown| shown.block == *block) {
            return;
        }
        self.shown = Some(Shown {
            block: block.clone(),
            console,
        });
        if is_new {
            // Other gear is there at once, instead of being put on a board.
            self.board = Board::new();
            self.board.set_reduced_motion(true);
        }
        self.sync();
        if is_new {
            self.board.step(1.0);
            self.board.set_reduced_motion(false);
        }
    }

    fn sync(&mut self) {
        let Some(Shown { block, console }) = &self.shown else {
            return;
        };
        self.board.sync(&[BlockView {
            id: block.id,
            face: console.face,
            knobs: block.travels(),
            defaults: block.default_travels(),
            notches: block.notches(self.tempo),
            bypassed: block.bypassed,
            lane: Lane::Main,
            merge: None,
            stereo: [false; 2],
        }]);
    }

    /// Corrects controls that the player left between two steps.
    pub fn straighten(&mut self) {
        self.sync();
    }

    /// The block whose controls it has, while the player should use them here.
    #[must_use]
    pub fn block(&self) -> Option<BlockId> {
        let shown = self.shown.as_ref().filter(|_| self.wanted);
        shown.map(|shown| shown.block.id)
    }

    /// The part of the window that it covers now.
    #[must_use]
    pub fn rect(&self) -> Rect {
        let hidden = self.place.height() * (1.0 - self.open);
        self.place.translate(vec2(0.0, hidden))
    }

    /// Height of what can be seen of it.
    #[must_use]
    pub fn visible_height(&self) -> f32 {
        self.place.height() * self.open
    }

    /// Whether it is under a window position.
    #[must_use]
    pub fn covers(&self, position: Pos2) -> bool {
        self.open > 0.0 && self.rect().contains(position)
    }

    /// Whether the player is using one of its controls.
    #[must_use]
    pub fn held(&self) -> bool {
        self.pointer.held()
    }

    /// Takes a frame's events. `is_free` tells whether nothing is in front of it at
    /// a window position. Returns whether a control was pressed, and which knob if
    /// it was one.
    pub fn input(
        &mut self,
        events: &[egui::Event],
        now: f64,
        fine: bool,
        is_free: impl Fn(Pos2) -> bool,
    ) -> Option<Option<usize>> {
        let rect = self.rect();
        let is_open = self.block().is_some();
        let is_here = |at: Pos2| is_open && rect.contains(at) && is_free(at);
        let camera = self.camera_corner();
        let scale = self.scale;
        let to_board = |at: Pos2| {
            let offset = at - rect.min;
            camera + Vec2::new(offset.x, offset.y) / scale
        };
        let mut out = Vec::new();
        self.pointer
            .translate(events, now, fine, is_here, to_board, &mut out);
        let mut pressed = None;
        for event in out {
            match event {
                BoardEvent::Input(input @ (Input::Pressed(at) | Input::DoubleClicked(at))) => {
                    self.board.input(Input::Moved(Some(at)));
                    // The slab itself cannot be picked up.
                    if let Some(part) = self.hovered_part() {
                        self.board.input(input);
                        pressed = Some(knob_of(part));
                    }
                }
                BoardEvent::Input(input) => self.board.input(input),
                BoardEvent::Wheel { notches, .. } => self.board.input(Input::Scrolled(notches)),
                BoardEvent::Zoom { .. } => {}
            }
        }
        pressed
    }

    /// Takes the changes the player made.
    pub fn intents(&mut self) -> Vec<Intent> {
        self.board.intents().collect()
    }

    /// The control under the pointer.
    #[must_use]
    pub fn hovered_part(&self) -> Option<&'static PartKind> {
        let part = self.board.hover()?.part?;
        let face = self.shown.as_ref()?.console.face;
        Some(&face.parts.get(part)?.kind)
    }

    /// Marks the control that has the keyboard.
    pub fn set_focus(&mut self, focus: Option<(BlockId, usize)>) {
        self.board.focus_knob(focus);
    }

    /// Advances by `seconds`. Returns whether anything still moves.
    pub fn step(&mut self, seconds: f32, reduced_motion: bool) -> bool {
        let target = f32::from(self.wanted);
        self.open += (target - self.open) * (1.0 - (-seconds * FOLLOW).exp());
        if reduced_motion || (target - self.open).abs() < CLOSE_ENOUGH {
            self.open = target;
        }
        if self.open == 0.0 {
            self.shown = None;
        }
        self.board.set_reduced_motion(reduced_motion);
        let depth = f32::from(self.tapping);
        self.tapped += (depth - self.tapped) * (1.0 - (-seconds * PLUNGE).exp());
        if (depth - self.tapped).abs() < 0.05 {
            // Even the quickest tap goes all the way.
            self.tapped = depth;
            self.tapping = false;
        }
        let tapping = self.tapped > 0.0 || self.tapping;
        let moving = self.shown.is_some() && self.board.step(seconds);
        moving || tapping || self.open != target
    }

    /// Outline of a knob or switch in the window.
    #[must_use]
    pub fn knob_rect(&self, param: usize) -> Option<Rect> {
        let shown = self.shown.as_ref()?;
        let (center, radius) = self.board.knob_placement(shown.block.id, param)?;
        let offset = (center - self.camera_corner()) * self.scale;
        let size = egui::Vec2::splat(2.0 * radius * self.scale);
        Some(Rect::from_center_size(
            self.rect().min + vec2(offset.x, offset.y),
            size,
        ))
    }

    /// The window that shows the value of a parameter.
    #[must_use]
    pub fn value_rect(&self, param: usize) -> Option<Rect> {
        let [middle, size] = self.shown.as_ref()?.console.cells.get(param)?.value;
        Some(self.on_slab(middle, size))
    }

    /// The space for the name, which is free for gear that plays a file.
    #[must_use]
    pub fn name_rect(&self) -> Option<Rect> {
        let [middle, size] = self.shown.as_ref()?.console.name;
        Some(self.on_slab(middle, size))
    }

    /// Where the controls for the tempo are in the window, with the size of each as
    /// [`TempoPlaces`] has it.
    #[must_use]
    pub fn tempo_rects(&self) -> Option<TempoRects> {
        let TempoPlaces {
            tap,
            lamp,
            label,
            notes,
        } = self.shown.as_ref()?.console.tempo?;
        let [tap, lamp, label, notes] =
            [tap, lamp, label, notes].map(|[middle, size]| self.on_slab(middle, size));
        Some(TempoRects {
            tap,
            lamp,
            label,
            notes,
        })
    }

    /// Presses the switch to tap the tempo with, which comes up again by itself.
    pub fn press_tap(&mut self) {
        self.tapping = true;
    }

    /// Size of the type in the value windows.
    #[must_use]
    pub fn value_size(&self) -> f32 {
        (VALUE_SIZE * self.scale).clamp(*VALUE.start(), *VALUE.end())
    }

    /// Draws it, with all names, and the values but for the one that is being
    /// `edited`. `note` gives the note length that a parameter follows.
    pub fn paint(&self, ui: &Ui, edited: Option<usize>, note: impl Fn(usize) -> Option<Note>) {
        let Some(Shown { block, console }) = &self.shown else {
            return;
        };
        if self.open <= 0.0 {
            return;
        }
        let rect = self.rect();
        let painter = ui.painter();
        let shadow = egui::Shadow {
            offset: [0, -4],
            blur: 34,
            spread: 0,
            color: Color32::from_black_alpha(190),
        };
        painter.add(shadow.as_shape(rect, 0));
        painter.add(self.picture(ui.ctx(), rect));
        // Light caught by the edge towards the board.
        let edge = egui::Stroke::new(1.0, Color32::from_white_alpha(46));
        painter.hline(rect.x_range(), rect.top() + 0.5, edge);

        let names = style::strong((LABEL_SIZE * self.scale).clamp(*LABEL.start(), *LABEL.end()));
        for (param, (spec, cell)) in block.effect.params.iter().zip(&console.cells).enumerate() {
            let at = self.on_slab(cell.label, Vec2::ZERO).center();
            let color = Color32::from_rgb(222, 217, 206);
            let Some(window) = self.value_rect(param) else {
                continue;
            };
            let set = |text: &str| painter.layout_no_wrap(text.to_owned(), names.clone(), color);
            let mut name = set(spec.name);
            if name.size().x > window.width() + 8.0 {
                name = set(short_name(spec, block.effect.params));
            }
            painter.galley(at - name.size() / 2.0, name, color);
            let Some(window) = Some(window).filter(|_| edited != Some(param)) else {
                continue;
            };
            let note = note(param);
            let color = match (block.bypassed, note) {
                (true, _) => style::MUTED,
                (false, Some(_)) => style::ACCENT,
                (false, None) => Color32::from_rgb(255, 226, 178),
            };
            let Some(note) = note else {
                let text = value::format(spec, block.values[param]);
                let font = style::strong(self.value_size());
                style::figures(painter, window.center(), &text, &font, color);
                continue;
            };
            let layout = |text: String| {
                painter.layout_no_wrap(text, style::strong(self.value_size()), color)
            };
            let mut galley = layout(tempo::name(note));
            if galley.size().x > window.width() - 6.0 {
                galley = layout(note.to_string());
            }
            let place = Align2::CENTER_CENTER.align_size_within_rect(galley.size(), window);
            painter.galley(place.min, galley, color);
        }
    }

    fn picture(&self, ctx: &egui::Context, rect: Rect) -> egui::PaintCallback {
        let pixels_per_point = ctx.pixels_per_point();
        let size = [rect.width(), rect.height()]
            .map(|side| (side * pixels_per_point).round().max(1.0) as u32);
        {
            let mut scene = self.scene.lock().unwrap_or_else(PoisonError::into_inner);
            self.board.write_scene(&mut scene);
            for item in &mut scene.items {
                item.controls.tapped = self.tapped;
            }
            // Nothing is plugged into it.
            scene.cables.clear();
            let half = Vec2::new(size[0] as f32, size[1] as f32) / 2.0;
            let pixels_per_mm = self.scale * pixels_per_point;
            scene.camera = Camera {
                center: self.camera_corner() + half / pixels_per_mm,
                pixels_per_mm,
            };
        }
        stage::paint(ctx, Surface::Panel, rect, &self.scene, size)
    }

    /// The place on its board that is in the top left corner.
    fn camera_corner(&self) -> Vec2 {
        let half = self.place.width() / 2.0 / self.scale.max(0.01);
        self.edge() - Vec2::new(half, 0.0)
    }

    /// Middle of the upper edge of the slab on its board.
    fn edge(&self) -> Vec2 {
        let shown = self.shown.as_ref();
        let slab = shown.and_then(|shown| self.board.placement(shown.block.id, false));
        slab.map_or(Vec2::ZERO, |slab| {
            slab.center - Vec2::new(0.0, slab.face.size.y / 2.0)
        })
    }

    fn on_slab(&self, middle: Vec2, size: Vec2) -> Rect {
        let rect = self.rect();
        let at = pos2(rect.center().x, rect.top()) + vec2(middle.x, middle.y) * self.scale;
        Rect::from_center_size(at, vec2(size.x, size.y) * self.scale)
    }
}

fn knob_of(part: &PartKind) -> Option<usize> {
    match part {
        PartKind::Knob { param, .. } | PartKind::Toggle { param, .. } => Some(*param),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{drag, harness, press, release};

    #[test]
    fn a_knob_comes_to_rest_where_its_value_is() {
        let mut harness = harness(&["delay"]);
        let (time, middle) = (0, pos2(0.0, 0.0));
        let id = harness.shell.session.chain()[0].id;
        harness
            .shell
            .session
            .set_note(id, time, Some(Note::DOTTED_EIGHTH));
        harness.shell.stage.view.zoom_to(30.0, middle, true);
        harness.shell.selected = Some(id);
        harness.settle().unwrap();

        // Not far enough for the next note.
        let knob = harness.shell.dashboard.knob_rect(time).unwrap().center();
        press(&mut harness, knob);
        drag(&mut harness, knob, knob - vec2(0.0, 5.0));
        release(&mut harness, knob - vec2(0.0, 5.0));
        let block = harness.shell.session.block(id).unwrap();
        assert_eq!(
            harness.shell.session.note(id, time).unwrap().0,
            Note::DOTTED_EIGHTH
        );
        let shown = {
            let mut scene = Scene::default();
            harness.shell.dashboard.board.write_scene(&mut scene);
            scene.items[0].controls.knobs[time]
        };
        let wanted = block.travels()[time];
        assert!((shown - wanted).abs() < 1e-3, "{shown} instead of {wanted}");
    }
}
