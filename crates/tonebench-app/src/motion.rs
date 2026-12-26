//! Pointer interaction, animation and layout of the board. No drawing and no
//! engine access, so all of it can be tested without a window.
//!
//! Pedals and cables keep their own animated state and step independently. The
//! [`Board`] owns the gesture in progress, decides where everything belongs and
//! reports what the player asked for. Requested changes show immediately; the
//! next [`Board::sync`] corrects anything the engine refused.

mod cable;
mod drag;
mod layout;
mod line;
mod pedal;
mod spring;
#[cfg(test)]
mod tests;

use std::ops::Range;

use glam::Vec2;
use tonebench_engine::{BlockId, Lane, Place, Side};

use self::cable::{Cable, Ends, Fan, Socket};
use self::drag::{EmptyLane, Guest};
use self::layout::{ROW_GAP, Slot};
use self::line::{Key, Kind, Token, line_up};
use self::pedal::{Pedal, face_of, find_jacks, sane_travel};
use self::spring::{Clock, Spring, Tuning};
use crate::scene::{self, Controls, Face, Item, PartKind, Pose, Scene};

/// Pointer travel that turns a click into a drag, in millimetres.
const CLICK_SLOP: f32 = 1.5;
/// Pointer travel before a knob starts to turn, so that a click does not.
const TURN_SLOP: f32 = 0.5;
/// Pointer travel that turns a knob all the way.
const TURN_RANGE: f32 = 60.0;
/// Contribution of sideways movement to turning.
const SIDEWAYS: f32 = 0.5;
/// Knob travel per wheel notch, unless the block says otherwise.
const NOTCH: f32 = 0.025;
/// Reduction in fine mode.
const FINE: f32 = 0.1;
/// Travel lost to rounding when the engine converts it to a value and back.
const UNCHANGED: f32 = 1.0e-5;
/// Pause after which wheel movement counts as one finished gesture.
const WHEEL_PAUSE: f32 = 0.4;
/// Lift of a pedal that is pressed.
const PRESSED_LIFT: f32 = 2.0;
/// How far beyond the board's edges the outer cables start and end.
const LEAD: f32 = 30.0;
const LEAD_SHIFT: Tuning = Tuning {
    speed: 21.0,
    damping: 1.0,
    rest: 0.02,
};
/// How much closer or further apart than at rest two sockets may be for a cable
/// between them to be plugged in.
const NEAR: f32 = 9.0;
/// Opacity of the gear that shows where carried gear would land.
const GHOST: f32 = 0.45;
const GHOSTS: Tuning = Tuning {
    speed: 26.0,
    damping: 1.0,
    rest: 0.004,
};
/// Positions further out than this are nonsense.
const FAR: f32 = 1.0e5;

/// A block as the engine reports it.
#[derive(Clone, Debug)]
pub struct BlockView {
    /// Engine identifier.
    pub id: BlockId,
    /// Its design.
    pub face: &'static Face,
    /// Knob travel by parameter index.
    pub knobs: Vec<f32>,
    /// Default knob travel by parameter index.
    pub defaults: Vec<f32>,
    /// What a wheel notch does by parameter index.
    pub notches: Vec<Notch>,
    /// Whether the block is switched off.
    pub bypassed: bool,
    /// The path it is in. Views are ordered like the engine's blocks.
    pub lane: Lane,
    /// For a split, the design of the box that joins its lanes. That box has the
    /// split's knobs; `face` is the box where the lanes begin.
    pub merge: Option<&'static Face>,
    /// Whether left and right differ where the signal enters and leaves it.
    pub stereo: [bool; 2],
}

/// How far one wheel notch turns a knob from where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Notch {
    /// Travel upwards, normal and in fine mode.
    pub up: [f32; 2],
    /// Travel downwards.
    pub down: [f32; 2],
    /// Whether there is nothing between two positions, so that part of a notch
    /// has to wait for the rest.
    pub whole: bool,
}

impl Default for Notch {
    fn default() -> Self {
        let travel = [NOTCH, NOTCH * FINE];
        Self {
            up: travel,
            down: travel,
            whole: false,
        }
    }
}

/// Input, with positions in board millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    /// The pointer moved, or left the board (`None`).
    Moved(Option<Vec2>),
    /// The primary button went down.
    Pressed(Vec2),
    /// The primary button went up.
    Released,
    /// The second press of a double-click.
    DoubleClicked(Vec2),
    /// The wheel turned; positive is up, one is one notch.
    Scrolled(f32),
    /// The fine-adjustment modifier changed.
    Fine(bool),
    /// Abandon the current gesture and put everything back.
    Cancel,
}

/// A change the player asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Intent {
    /// Move a block to a chain position. Sent once, on drop.
    Move {
        /// The block.
        id: BlockId,
        /// Its new position.
        to: Place,
    },
    /// Add the pedal given to [`Board::carry`]. Sent once, on drop.
    Insert {
        /// Its position.
        to: Place,
    },
    /// Set a parameter. Sent continuously while turning.
    SetKnob {
        /// The block.
        id: BlockId,
        /// Parameter index.
        param: usize,
        /// New knob travel.
        travel: f32,
    },
    /// Switch a block off or on.
    SetBypassed {
        /// The block.
        id: BlockId,
        /// The new state.
        bypassed: bool,
    },
    /// The player clicked a block, or empty space.
    Select(Option<BlockId>),
    /// A gesture finished: everything since the last one is one undo step.
    GestureEnded,
}

/// A chain to find out the size of a board with nothing going on.
pub struct Measure {
    line: Vec<Token>,
    ends: Option<[layout::Terminal; 2]>,
}

impl Measure {
    /// Takes a chain that starts and ends at boxes, as [`Board::with_ends`] does.
    #[must_use]
    pub fn new(blocks: &[BlockView], ends: [&'static Face; 2]) -> Self {
        let line = line_up(blocks).into_iter().map(|(token, _)| token);
        Self {
            line: line.collect(),
            ends: Some(ends.map(drag::terminal)),
        }
    }

    /// Size of the board if rows may be this wide.
    #[must_use]
    pub fn size(&self, width: f32) -> Vec2 {
        layout::arrange(&self.line, self.ends, width, &mut Vec::new()).size
    }
}

/// What the pointer is over, for cursors and value readouts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hover {
    /// The block.
    pub id: BlockId,
    /// Index into its face's parts, if over a control.
    pub part: Option<usize>,
    /// Whether the control is being operated.
    pub active: bool,
    /// For a split, whether this is the box that joins its lanes. Then `part`
    /// belongs to [`BlockView::merge`] instead of [`BlockView::face`].
    pub merge: bool,
}

/// Where a box is; see [`Board::placement`].
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    /// Its design.
    pub face: &'static Face,
    /// Its centre on the board.
    pub center: Vec2,
}

impl Hover {
    fn key(&self) -> Key {
        Key {
            id: self.id,
            merge: self.merge,
        }
    }
}

/// What the pointer is doing.
#[derive(Clone, Copy, Debug)]
enum Gesture {
    /// Holding an enclosure or empty space; may become a drag.
    Click { held: Option<Key>, start: Vec2 },
    /// Carrying a pedal or a split, or the guest if there is no block.
    Carry {
        /// The box in hand.
        held: Option<Key>,
        /// Pointer position relative to `center`.
        grab: Vec2,
        /// Where it would land, counted in tokens of the line without it.
        index: usize,
        /// The centre of the box in hand, or of the guest.
        center: Vec2,
        /// The centre at the last step.
        last: Vec2,
    },
    /// Holding a knob.
    Turn {
        knob: Knob,
        /// Pointer position up to which movement has been used.
        last: Vec2,
        turning: bool,
    },
    /// Turning a knob with the wheel, until it pauses.
    Wheel {
        knob: Knob,
        /// Part of a notch that is waiting for the rest.
        rest: f32,
        idle: f32,
    },
    /// Standing on a footswitch.
    Stomp {
        key: Key,
        part: usize,
        was_bypassed: bool,
    },
}

#[derive(Clone, Copy, Debug)]
struct Knob {
    /// Whether it only knows off and on.
    is_toggle: bool,
    key: Key,
    part: usize,
    param: usize,
    /// Travel before the gesture.
    origin: f32,
}

impl Gesture {
    /// The box and part being operated.
    fn target(&self) -> Option<(Key, Option<usize>)> {
        match *self {
            Self::Click { held, .. } | Self::Carry { held, .. } => held.map(|key| (key, None)),
            Self::Turn { knob, .. } | Self::Wheel { knob, .. } => Some((knob.key, Some(knob.part))),
            Self::Stomp { key, part, .. } => Some((key, Some(part))),
        }
    }
}

/// Something to draw.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Layer {
    /// Shows where a carried box would land. Index into [`Board::shown`].
    Ghost(usize),
    /// Index into [`Board::leaving`].
    Leaving(usize),
    /// Index into [`Board::pedals`].
    Chain(usize),
    /// Index into [`Guest::pedals`].
    Guest(usize),
}

/// Animated board state.
pub struct Board {
    /// The chain, in the order of the signal. A split has a box before and one
    /// after what is in its lanes.
    pedals: Vec<Pedal>,
    /// The structure of the chain.
    line: Vec<Token>,
    /// The part of `line` that is being carried.
    group: Range<usize>,
    /// Removed pedals that are still fading out.
    leaving: Vec<Pedal>,
    guest: Option<Guest>,
    cables: Vec<Cable>,
    cables_made: usize,
    /// Boxes where the signal comes from and goes to.
    ends: Option<[&'static Face; 2]>,
    /// Whether they are shown, which needs something between them.
    has_ends: bool,
    /// Distance from their centres down to the end of their rows.
    ends_below: [f32; 2],
    /// Centres of those boxes. Without them, the off-board ends of the first and
    /// last cable.
    leads: [Spring<Vec2>; 2],
    /// Bottom first.
    drawing_order: Vec<Layer>,
    intents: Vec<Intent>,
    gesture: Option<Gesture>,
    pointer: Option<Vec2>,
    /// Smoothed speed of the carried pedal.
    speed: Vec2,
    hover: Option<Hover>,
    focus: Option<(Key, Option<usize>)>,
    fine: bool,
    /// Whether knobs and toggles are too small to be used.
    out_of_reach: bool,
    reduced: bool,
    width: f32,
    size: Vec2,
    /// Width of the part of `size` with gear in it.
    filled: f32,
    times_raised: u32,
    /// What is laid out: `line` with whatever is carried where it would land.
    shown: Vec<Token>,
    /// Places of `shown`.
    slots: Vec<Slot>,
    /// Where the carried gear would end up in each position of the line.
    landings: Vec<Vec2>,
    /// Centres of the boxes at both ends without the carried gear.
    resting_ends: [Vec2; 2],
    /// The end that carried gear is over, and where its box was then.
    held_end: Option<(usize, Vec2)>,
    /// Lanes that carried gear drops into from anywhere above them.
    empty_lanes: Vec<EmptyLane>,
    /// How much of the ghosts at the landing place is to be seen, and which place
    /// that is.
    ghosts: Spring<f32>,
    ghost_place: usize,
}

impl Default for Board {
    fn default() -> Self {
        let mut board = Self {
            pedals: Vec::new(),
            line: Vec::new(),
            group: 0..0,
            leaving: Vec::new(),
            guest: None,
            cables: Vec::new(),
            cables_made: 0,
            ends: None,
            has_ends: false,
            ends_below: [0.0; 2],
            leads: [Spring::default(); 2],
            drawing_order: Vec::new(),
            intents: Vec::new(),
            gesture: None,
            pointer: None,
            speed: Vec2::ZERO,
            hover: None,
            focus: None,
            fine: false,
            out_of_reach: false,
            reduced: false,
            width: 900.0,
            size: Vec2::ZERO,
            filled: 0.0,
            times_raised: 0,
            shown: Vec::new(),
            slots: Vec::new(),
            landings: Vec::new(),
            resting_ends: [Vec2::ZERO; 2],
            held_end: None,
            empty_lanes: Vec::new(),
            ghosts: Spring::default(),
            ghost_place: 0,
        };
        board.arrange();
        board.leads.iter_mut().for_each(Spring::snap);
        board
    }
}

impl Board {
    /// Creates an empty board.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts and ends the chain at two boxes, the first with an output and the
    /// second with an input.
    #[must_use]
    pub fn with_ends(mut self, faces: [&'static Face; 2]) -> Self {
        self.ends = Some(faces);
        self.arrange();
        self
    }

    /// Sets the width available for laying out rows.
    pub fn set_width(&mut self, millimetres: f32) {
        if millimetres.is_finite() && millimetres != self.width {
            self.width = millimetres.clamp(0.0, FAR);
            self.arrange();
            self.plan_landings();
            self.find_landing_place();
            self.refresh();
        }
    }

    /// Replaces animation with immediate changes where motion is decorative.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced = reduced;
    }

    /// Makes knobs and toggles part of the enclosure, for when they are too small
    /// to be aimed at. Footswitches go on working.
    pub fn set_out_of_reach(&mut self, out_of_reach: bool) {
        if self.out_of_reach != out_of_reach {
            self.out_of_reach = out_of_reach;
            self.refresh();
        }
    }

    /// Starts dragging a new pedal, held by its centre at `at`. It follows the
    /// pointer like any other until it is released or cancelled, and is off the
    /// board while the pointer is. After [`Intent::Insert`] it waits for the
    /// [`Board::sync`] that brings the block.
    pub fn carry(&mut self, face: &'static Face, at: Vec2) {
        self.welcome(Guest::pedal(face), at);
    }

    /// Like [`Board::carry`], for a new split with its two boxes. It is held
    /// halfway between them.
    pub fn carry_split(&mut self, face: &'static Face, merge: &'static Face, at: Vec2) {
        self.welcome(Guest::split(face, merge), at);
    }

    /// Puts keyboard focus on a block, or on one of its face's parts. The part
    /// is highlighted unless the pointer is over a control. For a split, it is
    /// a part of the box that joins its lanes.
    pub fn set_focus(&mut self, focus: Option<(BlockId, Option<usize>)>) {
        self.focus = focus.and_then(|(id, part)| {
            let merge = Key { id, merge: true };
            let key = if self.index(merge).is_some() {
                merge
            } else {
                id.into()
            };
            self.index(key).map(|_| (key, part))
        });
    }

    /// Like [`Board::set_focus`] for the knob or toggle of a parameter, on whichever box
    /// of the block has it.
    pub fn focus_knob(&mut self, knob: Option<(BlockId, usize)>) {
        self.focus = knob.and_then(|(id, param)| {
            let (pedal, part) = self.find_knob(id, param)?;
            Some((pedal.key(), Some(part)))
        });
    }

    /// Where a block is now, for drawing something next to it. For a split,
    /// `merge` chooses the box that joins its lanes.
    #[must_use]
    pub fn placement(&self, id: BlockId, merge: bool) -> Option<Placement> {
        let pedal = &self.pedals[self.index(Key { id, merge })?];
        Some(Placement {
            face: pedal.view.face,
            center: pedal.center.value,
        })
    }

    /// Centre and radius of the knob or toggle of a parameter, on whichever box of the
    /// block has it.
    #[must_use]
    pub fn knob_placement(&self, id: BlockId, param: usize) -> Option<(Vec2, f32)> {
        let (pedal, part) = self.find_knob(id, param)?;
        let part = &pedal.view.face.parts[part];
        match part.kind {
            PartKind::Knob { radius, .. } | PartKind::Toggle { radius, .. } => {
                Some((pedal.center.value + part.center, radius))
            }
            _ => None,
        }
    }

    /// Updates the board to match the engine. Call after every change.
    /// Differences are animated, except for a knob the player is holding.
    pub fn sync(&mut self, blocks: &[BlockView]) {
        self.release_stale(blocks);
        let held = match self.gesture {
            Some(Gesture::Turn {
                knob,
                turning: true,
                ..
            }) => Some(knob),
            _ => None,
        };
        let plan = line_up(blocks);
        let line: Vec<Token> = plan.iter().map(|(token, _)| *token).collect();
        // The second box of a new split that has just been dropped.
        let mut other_box = None;
        let mut count = 0;
        for (position, (token, view)) in plan.iter().enumerate() {
            if token.kind == Kind::Divider {
                continue;
            }
            let (key, view) = (token.key(), &blocks[*view]);
            let known = |pedal: &Pedal| pedal.key() == key;
            if let Some(offset) = self.pedals[count..].iter().position(known) {
                self.pedals[count..=count + offset].rotate_right(1);
                if let Some((focused, part)) = &mut self.focus
                    && *focused == key
                    && !std::ptr::eq(self.pedals[count].view.face, face_of(view, key.merge))
                {
                    *part = None;
                }
                let held = held.filter(|knob| knob.key.id == key.id);
                self.pedals[count].update(view, held.map(|knob| knob.param));
            } else if let Some(index) = self.leaving.iter().position(known) {
                let mut pedal = self.leaving.remove(index);
                pedal.update(view, None);
                pedal.enter();
                self.pedals.insert(count, pedal);
            } else {
                let expected = if key.merge {
                    other_box.take_if(|pedal: &mut Pedal| pedal.view.id == key.id)
                } else {
                    let place = line::place(&line, position);
                    let guest = self.guest.take_if(|guest| guest.is_for(view, place));
                    guest.and_then(|guest| {
                        for cable in &mut self.cables {
                            cable.rename(BlockId::default(), view.id);
                        }
                        let mut boxes = guest.pedals.into_iter();
                        let first = boxes.next();
                        other_box = boxes.next().map(|mut pedal| {
                            pedal.view.id = view.id;
                            pedal
                        });
                        first
                    })
                };
                let pedal = match expected {
                    Some(mut pedal) => {
                        pedal.view.id = view.id;
                        pedal.update(view, None);
                        pedal
                    }
                    None => Pedal::new(view, key.merge),
                };
                self.pedals.insert(count, pedal);
            }
            count += 1;
        }
        for mut pedal in self.pedals.drain(count..) {
            pedal.leave();
            self.leaving.push(pedal);
        }
        self.line = line;

        self.reserve();
        self.hold_group();
        self.arrange();
        for pedal in &mut self.pedals {
            pedal.appear_in_place();
        }
        self.place_carried();
        self.focus = self.focus.filter(|(key, _)| self.index(*key).is_some());
        self.plan_landings();
        self.find_landing_place();
        self.refresh();
    }

    /// Handles input.
    pub fn input(&mut self, input: Input) {
        match input {
            Input::Moved(point) => {
                self.pointer = point.and_then(sane_point);
                self.follow_pointer();
            }
            Input::Pressed(point) => {
                if let Some(point) = sane_point(point) {
                    self.finish();
                    self.press(point);
                }
            }
            Input::DoubleClicked(point) => {
                if let Some(point) = sane_point(point) {
                    self.double_click(point);
                }
            }
            Input::Released => {
                if !matches!(self.gesture, Some(Gesture::Wheel { .. })) {
                    self.finish();
                }
            }
            Input::Scrolled(notches) => {
                if notches.is_finite() {
                    self.scroll(notches);
                }
            }
            Input::Fine(fine) => self.fine = fine,
            Input::Cancel => self.cancel(),
        }
        self.refresh();
    }

    /// Takes the changes requested since the last call.
    pub fn intents(&mut self) -> impl Iterator<Item = Intent> + '_ {
        self.intents.drain(..)
    }

    /// Advances animation by `seconds`. Returns whether anything still moves.
    pub fn step(&mut self, seconds: f32) -> bool {
        let clock = Clock {
            seconds: if seconds.is_finite() {
                seconds.max(0.0)
            } else {
                0.0
            },
            reduced: self.reduced,
        };
        let mut moving = self.step_gesture(clock);
        for pedal in self.pedals.iter_mut().chain(&mut self.leaving) {
            moving |= pedal.step(clock);
        }
        self.leaving.retain(|pedal| !pedal.is_gone());
        moving |= self.step_guest(clock);
        self.place_carried();
        for lead in &mut self.leads {
            moving |= clock.advance(lead, &LEAD_SHIFT);
        }
        moving |= self.handle_plugs();
        for index in 0..self.cables.len() {
            let ends = self.ends(&self.cables[index]);
            moving |= self.cables[index].step(ends, clock);
        }
        self.refresh();
        moving
    }

    /// What the pointer is over.
    #[must_use]
    pub fn hover(&self) -> Option<Hover> {
        self.hover
    }

    /// Size of the laid-out board.
    #[must_use]
    pub fn size(&self) -> Vec2 {
        self.size
    }

    /// Size of the part of the laid-out board that has gear on it, from its top left
    /// corner and with some space around the gear.
    #[must_use]
    pub fn filled(&self) -> Vec2 {
        Vec2::new(self.filled, self.size.y)
    }

    /// Writes gear and cables into `scene`, reusing its allocations. Camera and
    /// light are left alone.
    pub fn write_scene(&self, scene: &mut Scene) {
        let ends = self.ends.filter(|_| self.has_ends);
        let ends: &[&'static Face] = ends.as_ref().map_or(&[], |faces| faces);
        scene.items.truncate(ends.len() + self.drawing_order.len());
        for (position, face) in ends.iter().enumerate() {
            let item = Item {
                face,
                pose: Pose {
                    center: self.leads[position].value,
                    opacity: 1.0,
                    ..Pose::default()
                },
                controls: Controls {
                    led: 1.0,
                    ..Controls::default()
                },
                highlighted: None,
                spread: [[0.0; 2]; 2],
            };
            match scene.items.get_mut(position) {
                Some(old) => *old = item,
                None => scene.items.push(item),
            }
        }
        let hovered = self
            .hover
            .and_then(|hover| Some((hover.key(), hover.part?)));
        let focused = self.focus.and_then(|(key, part)| Some((key, part?)));
        let marked = hovered.or(focused);
        for (position, &layer) in self.drawing_order.iter().enumerate() {
            let ghost = match layer {
                Layer::Ghost(index) => self.ghost(index),
                _ => None,
            };
            let Some(pedal) = ghost.map(|(pedal, _)| pedal).or(self.layer(layer)) else {
                continue;
            };
            let position = ends.len() + position;
            if scene.items.len() <= position {
                scene.items.push(Item {
                    face: pedal.view.face,
                    pose: Pose::default(),
                    controls: Controls::default(),
                    highlighted: None,
                    spread: [[0.0; 2]; 2],
                });
            }
            let highlighted = marked
                .filter(|(key, _)| *key == pedal.key())
                .map(|(_, part)| part);
            let item = &mut scene.items[position];
            pedal.write(highlighted, item);
            if let Some((_, center)) = ghost {
                item.pose = Pose {
                    center,
                    opacity: GHOST * self.ghosts.value.clamp(0.0, 1.0),
                    ..Pose::default()
                };
                item.controls.led = 0.0;
                item.highlighted = None;
            }
        }

        // The cable between the ends of an empty chain has nothing to join.
        let cables = if self.ends.is_some() && !self.has_ends {
            &[][..]
        } else {
            &self.cables[..]
        };
        let count = cables.len();
        let pairs = cables.iter().filter(|cable| cable.spread() > 0.0).count();
        scene.cables.truncate(count + pairs);
        while scene.cables.len() < count + pairs {
            scene.cables.push(scene::Cable {
                points: Vec::new(),
                radius: 0.0,
                color: glam::Vec3::ZERO,
            });
        }
        let (singles, seconds) = scene.cables.split_at_mut(count);
        let mut seconds = seconds.iter_mut();
        for (cable, out) in cables.iter().zip(singles) {
            cable.write(self.ends(cable), out);
            let spread = cable.spread();
            if spread <= 0.0 {
                continue;
            }
            if let Some(second) = seconds.next() {
                cable::split(out, second, spread);
            }
        }
        for cable in cables.iter().filter(|cable| cable.spread() > 0.0) {
            for (socket, output) in [(cable.source, true), (cable.target, false)] {
                let side = socket.and_then(|socket| socket.side);
                let lane = usize::from(side == Some(Side::B));
                let position = match self.pedal(socket, output).map(Pedal::key) {
                    Some(key) => (self.drawing_order.iter())
                        .position(|&layer| self.layer(layer).is_some_and(|p| p.key() == key))
                        .map(|position| ends.len() + position),
                    None if socket.is_none() && !ends.is_empty() => Some(usize::from(!output)),
                    None => None,
                };
                if let Some(item) = position.and_then(|at| scene.items.get_mut(at)) {
                    let spread = &mut item.spread[usize::from(output)][lane];
                    *spread = spread.max(cable.spread());
                }
            }
        }
    }
}

/// Gestures.
impl Board {
    fn press(&mut self, point: Vec2) {
        self.pointer = Some(point);
        let Some((index, part)) = self.hit(point) else {
            self.gesture = Some(Gesture::Click {
                held: None,
                start: point,
            });
            return;
        };
        let key = self.pedals[index].key();
        self.gesture = Some(if let Some(knob) = self.knob(index, part) {
            if knob.is_toggle {
                self.set_knob(knob, if knob.origin < 0.5 { 1.0 } else { 0.0 });
                self.intents.push(Intent::GestureEnded);
                self.gesture = None;
                return;
            }
            Gesture::Turn {
                knob,
                last: point,
                turning: false,
            }
        } else if let Some(part) = part {
            let was_bypassed = self.pedals[index].view.bypassed;
            self.pedals[index].stomp(true);
            self.set_bypassed(key.id, !was_bypassed);
            Gesture::Stomp {
                key,
                part,
                was_bypassed,
            }
        } else {
            self.pedals[index].lift.target = PRESSED_LIFT;
            Gesture::Click {
                held: Some(key),
                start: point,
            }
        });
    }

    /// Resets a knob, and leaves a toggle alone. Anything else takes it as an
    /// ordinary press.
    fn double_click(&mut self, point: Vec2) {
        let hit = self.hit(point);
        let knob = hit.and_then(|(index, part)| Some((index, self.knob(index, part)?)));
        // Tolerates a caller that sends the second press as well.
        let mut origin = None;
        match (self.gesture, knob) {
            (Some(Gesture::Turn { knob, turning, .. }), Some((_, hit)))
                if (knob.key, knob.param) == (hit.key, hit.param) =>
            {
                origin = turning.then_some(knob.origin);
            }
            (Some(Gesture::Turn { .. } | Gesture::Wheel { .. }), _) => self.finish(),
            (Some(_), _) => return,
            (None, _) => {}
        }
        let Some((index, knob)) = knob else {
            self.press(point);
            return;
        };
        self.pointer = Some(point);
        if knob.is_toggle {
            // The first press flipped it, and that is what was meant.
            return;
        }
        self.gesture = None;
        let default = self.pedals[index].view.defaults.get(knob.param).copied();
        let travel = default.map_or(knob.origin, sane_travel);
        self.set_knob(knob, travel);
        if travel != origin.unwrap_or(knob.origin) {
            self.intents.push(Intent::GestureEnded);
        }
    }

    fn scroll(&mut self, notches: f32) {
        let hit = self.pointer.and_then(|point| self.hit(point));
        let Some(mut knob) = hit.and_then(|(index, part)| self.knob(index, part)) else {
            return;
        };
        let mut notches = notches;
        match self.gesture {
            None => {}
            Some(Gesture::Wheel {
                knob: current,
                rest,
                ..
            }) if (current.key, current.param) == (knob.key, knob.param) => {
                knob.origin = current.origin;
                notches += rest;
            }
            Some(Gesture::Wheel { .. }) => self.finish(),
            Some(_) => return,
        }
        let notch = self.index(knob.key).and_then(|index| {
            let notches = &self.pedals[index].view.notches;
            notches.get(knob.param).copied()
        });
        let notch = notch.unwrap_or_default();
        let mut rest = 0.0;
        if notch.whole {
            rest = notches.fract();
            notches = notches.trunc();
        }
        let sizes = if notches < 0.0 { notch.down } else { notch.up };
        let travel = match knob.is_toggle {
            true if notches == 0.0 => return,
            true => f32::from(notches > 0.0),
            false => self.travel(knob) + notches * sizes[usize::from(self.fine)],
        };
        self.set_knob(knob, sane_travel(travel));
        self.gesture = Some(Gesture::Wheel {
            knob,
            rest,
            idle: 0.0,
        });
    }

    fn follow_pointer(&mut self) {
        let hit = self.pointer.and_then(|point| self.hit(point));
        if let Some(Gesture::Wheel { knob, .. }) = self.gesture {
            let over = hit.and_then(|(index, part)| self.knob(index, part));
            if over.is_none_or(|over| (over.key, over.param) != (knob.key, knob.param)) {
                self.finish();
            }
        }
        let Some(point) = self.pointer else {
            if let Some(guest) = &mut self.guest
                && matches!(self.gesture, Some(Gesture::Carry { held: None, .. }))
            {
                guest.hidden = true;
                self.connect_guest();
                self.arrange();
            }
            return;
        };
        match self.gesture {
            Some(Gesture::Click { held, start }) if point.distance(start) > CLICK_SLOP => {
                self.gesture = None;
                if let Some(key) = held {
                    self.pick_up(key, start);
                }
                self.carry_to(point);
            }
            Some(Gesture::Carry { .. }) => self.carry_to(point),
            Some(Gesture::Turn {
                knob,
                last,
                turning,
            }) => self.turn(knob, last, turning, point),
            _ => {}
        }
    }

    fn turn(&mut self, mut knob: Knob, mut last: Vec2, turning: bool, point: Vec2) {
        let mut travel = self.travel(knob);
        if !turning {
            if point.distance(last) <= TURN_SLOP {
                return;
            }
            last = last.move_towards(point, TURN_SLOP);
            knob.origin = travel;
            // Catching a knob that is still moving stops it where it is.
            if let Some(index) = self.index(knob.key) {
                travel = sane_travel(self.pedals[index].knobs[knob.param].value);
            }
        }
        let moved = point - last;
        let range = if self.fine {
            TURN_RANGE / FINE
        } else {
            TURN_RANGE
        };
        // Clamping every movement means there is no dead travel when the
        // pointer comes back after going past the end.
        let travel = sane_travel(travel + (moved.x * SIDEWAYS - moved.y) / range);
        self.set_knob(knob, travel);
        if let Some(index) = self.index(knob.key) {
            self.pedals[index].knobs[knob.param].snap();
        }
        self.gesture = Some(Gesture::Turn {
            knob,
            last: point,
            turning: true,
        });
    }

    /// Ends the gesture as if the button was released.
    fn finish(&mut self) {
        let Some(gesture) = self.gesture.take() else {
            return;
        };
        match gesture {
            Gesture::Click { held, .. } => {
                self.put_back(held);
                self.intents.push(Intent::Select(held.map(|key| key.id)));
            }
            Gesture::Carry {
                held: Some(key),
                index,
                ..
            } => self.drop_at(key.id, index),
            Gesture::Carry {
                held: None, index, ..
            } => self.drop_guest(index),
            Gesture::Turn {
                knob,
                turning: false,
                ..
            } => self.intents.push(Intent::Select(Some(knob.key.id))),
            Gesture::Turn { .. } | Gesture::Wheel { .. } | Gesture::Stomp { .. } => {
                self.let_go(gesture);
            }
        }
        self.refresh();
    }

    /// Lets a pedal that was pressed sink back.
    fn put_back(&mut self, key: Option<Key>) {
        if let Some(index) = key.and_then(|key| self.index(key)) {
            self.pedals[index].set_down(Vec2::ZERO);
        }
    }

    /// Lets go of a control, keeping what it was set to.
    fn let_go(&mut self, gesture: Gesture) {
        let changed = match gesture {
            Gesture::Turn {
                knob,
                turning: true,
                ..
            }
            | Gesture::Wheel { knob, .. } => (self.travel(knob) - knob.origin).abs() > UNCHANGED,
            Gesture::Stomp { key, .. } => {
                if let Some(index) = self.index(key) {
                    self.pedals[index].stomp(false);
                }
                true
            }
            Gesture::Turn { .. } | Gesture::Click { .. } | Gesture::Carry { .. } => false,
        };
        if changed {
            self.intents.push(Intent::GestureEnded);
        }
    }

    fn cancel(&mut self) {
        match self.gesture.take() {
            Some(Gesture::Click { held, .. }) => self.put_back(held),
            Some(Gesture::Carry { held: None, .. }) => self.dismiss_guest(),
            Some(Gesture::Carry { .. }) => {
                self.set_group_down();
                self.arrange();
            }
            Some(
                Gesture::Turn {
                    knob,
                    turning: true,
                    ..
                }
                | Gesture::Wheel { knob, .. },
            ) => self.set_knob(knob, knob.origin),
            Some(Gesture::Stomp {
                key, was_bypassed, ..
            }) => {
                self.set_bypassed(key.id, was_bypassed);
                if let Some(index) = self.index(key) {
                    self.pedals[index].stomp(false);
                }
            }
            Some(Gesture::Turn { .. }) | None => {}
        }
    }

    /// Ends the gesture if what it holds is about to disappear.
    fn release_stale(&mut self, blocks: &[BlockView]) {
        let Some(gesture) = self.gesture else { return };
        let Some((key, part)) = gesture.target() else {
            return;
        };
        let mut views = blocks.iter();
        let view = views.find(|view| view.id == key.id && (!key.merge || view.merge.is_some()));
        let old = self.index(key).map(|index| self.pedals[index].view.face);
        let remains = view.is_some_and(|view| {
            let same_face = old.is_some_and(|face| std::ptr::eq(face, face_of(view, key.merge)));
            let has_knob = match gesture {
                Gesture::Turn { knob, .. } => knob.param < view.knobs.len(),
                // Undoing or loading during the pause ends the turn.
                Gesture::Wheel { knob, .. } => view
                    .knobs
                    .get(knob.param)
                    .is_some_and(|travel| (travel - self.travel(knob)).abs() <= UNCHANGED),
                _ => true,
            };
            part.is_none() || (same_face && has_knob)
        });
        if !remains {
            self.gesture = None;
            self.let_go(gesture);
        }
    }

    /// Returns whether the gesture needs another step.
    fn step_gesture(&mut self, clock: Clock) -> bool {
        match &mut self.gesture {
            Some(Gesture::Wheel { idle, .. }) => {
                *idle += clock.seconds;
                if *idle < WHEEL_PAUSE {
                    return true;
                }
                self.finish();
                false
            }
            Some(Gesture::Carry {
                center,
                last,
                index,
                ..
            }) if clock.seconds > 0.0 => {
                let moved = *center - *last;
                *last = *center;
                // It appears anew wherever the gear would go.
                if std::mem::replace(&mut self.ghost_place, *index) != *index {
                    self.ghosts.value = 0.0;
                }
                self.ghosts.target = 1.0;
                let appearing = clock.advance(&mut self.ghosts, &GHOSTS);
                self.lean(moved / clock.seconds, clock) || appearing
            }
            _ => false,
        }
    }
}

/// Lookups and bookkeeping.
impl Board {
    /// Index of a box, or of a block's first one.
    fn index(&self, key: impl Into<Key>) -> Option<usize> {
        let key = key.into();
        self.pedals.iter().position(|pedal| pedal.key() == key)
    }

    /// The box and the part that turn a parameter.
    fn find_knob(&self, id: BlockId, wanted: usize) -> Option<(&Pedal, usize)> {
        let boxes = self.pedals.iter().filter(|pedal| pedal.view.id == id);
        boxes.into_iter().find_map(|pedal| {
            let is_wanted = |kind: &PartKind| match kind {
                PartKind::Knob { param, .. } | PartKind::Toggle { param, .. } => *param == wanted,
                _ => false,
            };
            let mut parts = pedal.view.face.parts.iter();
            Some((pedal, parts.position(|part| is_wanted(&part.kind))?))
        })
    }

    fn layer(&self, layer: Layer) -> Option<&Pedal> {
        match layer {
            Layer::Ghost(_) => None,
            Layer::Leaving(index) => self.leaving.get(index),
            Layer::Chain(index) => self.pedals.get(index),
            Layer::Guest(index) => self.guest.as_ref()?.pedals.get(index),
        }
    }

    /// The topmost pedal under a point, and its control there.
    fn hit(&self, point: Vec2) -> Option<(usize, Option<usize>)> {
        self.drawing_order
            .iter()
            .rev()
            .find_map(|&layer| match layer {
                Layer::Chain(index) => {
                    let part = self.pedals[index].hit(point)?;
                    let within_reach = !self.out_of_reach || self.knob(index, part).is_none();
                    Some((index, part.filter(|_| within_reach)))
                }
                Layer::Ghost(_) | Layer::Leaving(_) | Layer::Guest(_) => None,
            })
    }

    /// The knob or toggle that is a part of a pedal.
    fn knob(&self, index: usize, part: Option<usize>) -> Option<Knob> {
        let (part, pedal) = (part?, &self.pedals[index]);
        let view = &pedal.view;
        match view.face.parts.get(part)?.kind {
            ref kind @ (PartKind::Knob { param, .. } | PartKind::Toggle { param, .. }) => {
                Some(Knob {
                    is_toggle: matches!(kind, PartKind::Toggle { .. }),
                    key: pedal.key(),
                    part,
                    param,
                    origin: *view.knobs.get(param)?,
                })
            }
            _ => None,
        }
    }

    fn travel(&self, knob: Knob) -> f32 {
        self.index(knob.key)
            .and_then(|index| self.pedals[index].view.knobs.get(knob.param).copied())
            .unwrap_or(knob.origin)
    }

    /// Turns a knob, on both boxes of a split.
    fn set_knob(&mut self, knob: Knob, travel: f32) {
        let Knob { key, param, .. } = knob;
        let id = key.id;
        if self.travel(knob) == travel {
            return;
        }
        for pedal in self.pedals.iter_mut().filter(|p| p.view.id == id) {
            pedal.view.knobs[param] = travel;
            pedal.knobs[param].target = travel;
        }
        // Fast pointers report many times per frame; only the latest matters.
        if let Some(Intent::SetKnob {
            id: last_id,
            param: last_param,
            travel: last_travel,
        }) = self.intents.last_mut()
            && (*last_id, *last_param) == (id, param)
        {
            *last_travel = travel;
            return;
        }
        self.intents.push(Intent::SetKnob { id, param, travel });
    }

    fn set_bypassed(&mut self, id: BlockId, bypassed: bool) {
        for pedal in self.pedals.iter_mut().filter(|p| p.view.id == id) {
            pedal.set_bypassed(bypassed);
        }
        self.intents.push(Intent::SetBypassed { id, bypassed });
    }

    /// Decides which cables belong where. Gear that is carried or not in the
    /// chain yet is not plugged into anything, except for what is in one piece
    /// with it. This does not allocate unless there is a new cable.
    fn connect(&mut self) {
        for cable in &mut self.cables {
            if !cable.is_of(BlockId::default()) {
                cable.want(None);
            }
        }
        let shown = std::mem::take(&mut self.shown);
        self.lead_cable(None, shown.first());
        for (index, token) in shown.iter().enumerate() {
            let side = match token.kind {
                Kind::Open => Some(Side::A),
                Kind::Divider => Some(Side::B),
                Kind::Pedal | Kind::Close => None,
            };
            if token.id != BlockId::default() {
                let source = Socket { id: token.id, side };
                self.lead_cable(Some(source), shown.get(index + 1));
            }
        }
        self.shown = shown;
    }

    /// Whether a block is in the hand, or new and waiting.
    fn is_loose(&self, id: BlockId) -> bool {
        id == BlockId::default()
            || (self.pedals.iter()).any(|pedal| pedal.view.id == id && pedal.carried.is_some())
    }

    /// Wants the cable from `source` to lead to what comes next in the chain.
    fn lead_cable(&mut self, source: Option<Socket>, next: Option<&Token>) {
        let known = self.cables.iter().position(|cable| cable.source == source);
        let index = known.unwrap_or_else(|| {
            let from = self.socket(source, true);
            self.cables.push(Cable::new(source, from, self.cables_made));
            self.cables_made += 1;
            self.cables.len() - 1
        });
        let is_apart = source.is_some_and(|socket| self.is_loose(socket.id))
            != next.is_some_and(|token| self.is_loose(token.id));
        if is_apart {
            return;
        }
        let target = next.map(|token| Socket {
            id: token.id,
            side: match token.kind {
                Kind::Divider => Some(Side::A),
                Kind::Close => Some(Side::B),
                Kind::Pedal | Kind::Open => None,
            },
        });
        let side = source.and_then(|socket| socket.side);
        let lane = self.pedal(source, true).map(|pedal| pedal.view.lane);
        let lane = side.or(match lane {
            Some(Lane::Branch(_, side)) => Some(side),
            Some(Lane::Main) | None => None,
        });
        self.cables[index].tint(lane, known.is_none());
        let stereo = self.pedal(source, true).is_some_and(|pedal| {
            // Lanes begin with what goes into the split.
            pedal.view.stereo[usize::from(side.is_none())]
        });
        self.cables[index].pair_up(stereo, known.is_none());
        self.cables[index].want(Some(target));
    }

    /// Plugs cables in and pulls them out. Returns whether one has begun to move.
    fn handle_plugs(&mut self) -> bool {
        // How far a socket is from where it will be, or nothing for one in the hand.
        let way = |pedal: Option<&Pedal>, end: usize| match pedal {
            Some(pedal) if pedal.carried.is_some() => None,
            Some(pedal) => Some(pedal.center.value - pedal.center.target),
            None => Some(self.leads[end].value - self.leads[end].target),
        };
        let mut cables = std::mem::take(&mut self.cables);
        let mut changed = false;
        for cable in &mut cables {
            cable.retarget();
            let (first, last) = (
                self.pedal(cable.source, true),
                self.pedal(cable.target, false),
            );
            let is_near = match (way(first, 0), way(last, 1)) {
                (Some(a), Some(b)) => a.distance(b) < NEAR,
                (None, None) => true,
                _ => false,
            };
            if is_near && cable.is_bound_for_target() {
                changed |= cable.plug_in();
            } else if cable.is_plugged() {
                let is_leaving = |socket: Option<Socket>| {
                    socket.is_some_and(|s| !self.pedals.iter().any(|p| p.view.id == s.id))
                };
                let source_goes = way(first, 0).is_none() || is_leaving(cable.source);
                cable.unplug(source_goes);
                changed = true;
            }
        }
        // Those of gear that has gone.
        cables.retain(|cable| {
            let is_there = |socket: Socket| {
                let Socket { id, side } = socket;
                let has_it = |pedal: &Pedal| pedal.view.id == id && (side.is_none() || pedal.merge);
                self.pedals.iter().any(has_it) || id == BlockId::default() && self.guest.is_some()
            };
            !cable.is_away() || cable.is_wanted() || cable.source.is_none_or(is_there)
        });
        self.cables = cables;
        changed
    }

    /// The box that has a socket. The lanes of a split go out of its first box
    /// and into its second; everything else is the other way round.
    fn pedal(&self, socket: Option<Socket>, output: bool) -> Option<&Pedal> {
        let Socket { id, side } = socket?;
        let merge = output != side.is_some();
        let find = |key: Key| {
            let guests = self.guest.iter().flat_map(|guest| &guest.pedals);
            let mut all = self.pedals.iter().chain(guests).chain(&self.leaving);
            all.find(|pedal| pedal.key() == key)
        };
        let second = merge.then(|| find(Key { id, merge })).flatten();
        second.or_else(|| find(id.into()))
    }

    /// Where a socket is. Without one, the off-board end of a lead.
    fn socket(&self, socket: Option<Socket>, output: bool) -> glam::Vec3 {
        match (socket, self.pedal(socket, output)) {
            (Some(socket), Some(pedal)) => pedal.jack(output, socket.side),
            _ => {
                let end = usize::from(!output);
                let center = self.leads[end].value;
                self.ends.map_or(center.extend(0.0), |faces| {
                    (center + find_jacks(faces[end], output)[0]).extend(faces[end].height / 2.0)
                })
            }
        }
    }

    fn ends(&self, cable: &Cable) -> Ends {
        let (source, target) = (cable.source, cable.target);
        let first = self.pedal(source, true);
        let last = self.pedal(target, false);
        let (from, to) = (self.socket(source, true), self.socket(target, false));
        // Centre and end of the row of what is at either end.
        let row = |pedal: Option<&Pedal>, end: usize| match pedal {
            Some(pedal) => Some((pedal.center.value.y, pedal.below)),
            None if self.has_ends => Some((self.leads[end].value.y, self.ends_below[end])),
            None => None,
        };
        let upper = [row(first, 0), row(last, 1)]
            .into_iter()
            .flatten()
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let is_carried = |pedal: Option<&Pedal>| pedal.is_some_and(|p| p.carried.is_some());
        let side = |socket: Option<Socket>| socket.and_then(|socket| socket.side);
        let fan = match (side(source), side(target), first) {
            (Some(side), Some(_), Some(split)) => {
                let lane = split.lanes[usize::from(side == Side::B)];
                Some(Fan::Through(split.center.value.y + lane))
            }
            (Some(side), _, Some(split)) => Some(Fan::Out {
                wraps: last.is_some_and(|pedal| !split.is_level(side, pedal)),
            }),
            (_, Some(side), Some(pedal)) => Some(Fan::In {
                wraps: last.is_some_and(|split| !split.is_level(side, pedal)),
            }),
            _ => None,
        };
        Ends {
            from,
            to,
            channel: upper.map_or(0.0, |(y, below)| y + below + ROW_GAP / 2.0),
            carried: is_carried(first) && is_carried(last),
            clear: (source.is_none() || target.is_none())
                && self.ends.is_none()
                && !is_carried(first)
                && !is_carried(last),
            fan,
            lift: match (first, last) {
                (Some(first), Some(last)) => first.lift.value.min(last.lift.value),
                _ => 0.0,
            },
        }
    }

    /// The carried box that would land at this token of [`Board::shown`], and where.
    fn ghost(&self, index: usize) -> Option<(&Pedal, Vec2)> {
        let token = self.shown.get(index)?;
        let center = self.slots.get(index)?.center;
        if token.kind == Kind::Divider {
            return None;
        }
        let pedal = match self.pedals.get(token.pedal) {
            Some(pedal) => pedal,
            None => {
                let guest = self.guest.as_ref().filter(|guest| !guest.hidden)?;
                guest.pedals.get(drag::guest_index(token.pedal))?
            }
        };
        let is_guest = pedal.view.id == BlockId::default();
        (is_guest || pedal.carried.is_some()).then_some((pedal, center))
    }

    /// Brings the drawing order and hover up to date.
    fn refresh(&mut self) {
        self.drawing_order.clear();
        let mut order = std::mem::take(&mut self.drawing_order);
        if matches!(self.gesture, Some(Gesture::Carry { .. })) {
            let is_ghost = |&index: &usize| self.ghost(index).is_some();
            order.extend((0..self.shown.len()).filter(is_ghost).map(Layer::Ghost));
        }
        order.extend((0..self.leaving.len()).map(Layer::Leaving));
        order.extend((0..self.pedals.len()).map(Layer::Chain));
        if let Some(guest) = self.guest.as_ref().filter(|guest| !guest.hidden) {
            order.extend((0..guest.pedals.len()).map(Layer::Guest));
        }
        order.sort_unstable_by_key(|&layer| (self.layer(layer).map(|p| p.raised), layer));
        self.drawing_order = order;
        self.hover = match &self.gesture {
            Some(gesture) => gesture.target().map(|(key, part)| Hover {
                id: key.id,
                part,
                active: true,
                merge: key.merge,
            }),
            None => self
                .pointer
                .and_then(|point| self.hit(point))
                .map(|(index, part)| Hover {
                    id: self.pedals[index].view.id,
                    part,
                    active: false,
                    merge: self.pedals[index].merge,
                }),
        };
    }
}

fn sane_point(point: Vec2) -> Option<Vec2> {
    point
        .is_finite()
        .then(|| point.clamp(Vec2::splat(-FAR), Vec2::splat(FAR)))
}
