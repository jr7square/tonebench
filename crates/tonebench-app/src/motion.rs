//! Pointer interaction, animation and layout of the board. No drawing and no
//! engine access, so all of it can be tested without a window.
//!
//! Pedals and cables keep their own animated state and step independently. The
//! [`Board`] owns the gesture in progress, decides where everything belongs and
//! reports what the player asked for. Requested changes show immediately; the
//! next [`Board::sync`] corrects anything the engine refused.

mod cable;
mod layout;
mod pedal;
mod spring;
#[cfg(test)]
mod tests;

use glam::Vec2;
use tonebench_engine::{BlockId, Lane, Place};

use self::cable::{Cable, Ends};
use self::layout::{MARGIN, ROW_GAP, Slot, arrange};
use self::pedal::{Pedal, sane_travel};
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
/// Knob travel per wheel notch.
const NOTCH: f32 = 0.025;
/// Reduction in fine mode.
const FINE: f32 = 0.1;
/// Travel lost to rounding when the engine converts it to a value and back.
const UNCHANGED: f32 = 1.0e-5;
/// Pause after which wheel movement counts as one finished gesture.
const WHEEL_PAUSE: f32 = 0.4;
/// How much closer another place must be before the gap moves there.
const HYSTERESIS: f32 = 6.0;
/// Lift of a pedal that is pressed, and of one that is carried.
const PRESSED_LIFT: f32 = 2.0;
const CARRIED_LIFT: f32 = 18.0;
/// Most a carried pedal leans, and the speed at which it leans half as much.
const LEAN: f32 = 0.17;
const LEAN_SPEED: f32 = 700.0;
/// Averaging time for pointer speed.
const SPEED_WINDOW: f32 = 0.025;
/// Most speed a pedal keeps when let go, in millimetres per second.
const THROW: f32 = 600.0;
/// How long a new pedal waits at its place for the engine to add it.
const PATIENCE: f32 = 0.5;
/// How far beyond the board's edges the outer cables start and end.
const LEAD: f32 = 30.0;
const LEAD_SHIFT: Tuning = Tuning {
    speed: 21.0,
    damping: 1.0,
    rest: 0.02,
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
    /// Whether the block is switched off.
    pub bypassed: bool,
    /// The path it is in. Views are ordered like the engine's blocks.
    pub lane: Lane,
    /// For a split, the design of the box that joins its lanes. That box has the
    /// split's knobs; `face` is the box where the lanes begin.
    pub merge: Option<&'static Face>,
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

/// What the pointer is over, for cursors and value readouts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hover {
    /// The block.
    pub id: BlockId,
    /// Index into its face's parts, if over a control.
    pub part: Option<usize>,
    /// Whether the control is being operated.
    pub active: bool,
}

/// What the pointer is doing.
#[derive(Clone, Copy, Debug)]
enum Gesture {
    /// Holding an enclosure or empty space; may become a drag.
    Click { id: Option<BlockId>, start: Vec2 },
    /// Carrying a pedal, or the guest if there is no block.
    Carry {
        id: Option<BlockId>,
        /// Pointer position relative to the pedal's centre.
        grab: Vec2,
        /// Where it would land.
        index: usize,
        /// Centre at the last step.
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
    Wheel { knob: Knob, idle: f32 },
    /// Standing on a footswitch.
    Stomp {
        id: BlockId,
        part: usize,
        was_bypassed: bool,
    },
}

#[derive(Clone, Copy, Debug)]
struct Knob {
    id: BlockId,
    part: usize,
    param: usize,
    /// Travel before the gesture.
    origin: f32,
}

impl Gesture {
    /// The block and part being operated.
    fn target(&self) -> Option<(BlockId, Option<usize>)> {
        match *self {
            Self::Click { id, .. } | Self::Carry { id, .. } => id.map(|id| (id, None)),
            Self::Turn { knob, .. } | Self::Wheel { knob, .. } => Some((knob.id, Some(knob.part))),
            Self::Stomp { id, part, .. } => Some((id, Some(part))),
        }
    }
}

/// A new pedal that is not in the chain yet.
struct Guest {
    pedal: Pedal,
    /// Where it was dropped.
    index: usize,
    /// Whether it is held outside the board.
    hidden: bool,
    /// Seconds since it was dropped.
    waited: Option<f32>,
}

/// Something to draw.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Layer {
    /// Index into [`Board::leaving`].
    Leaving(usize),
    /// Index into [`Board::pedals`].
    Chain(usize),
    Guest,
}

/// Animated board state.
pub struct Board {
    /// The chain, in the engine's order.
    pedals: Vec<Pedal>,
    /// Removed pedals that are still fading out.
    leaving: Vec<Pedal>,
    guest: Option<Guest>,
    cables: Vec<Cable>,
    cables_made: usize,
    /// Off-board ends of the first and last cable.
    leads: [Spring<Vec2>; 2],
    /// Bottom first.
    drawing_order: Vec<Layer>,
    intents: Vec<Intent>,
    gesture: Option<Gesture>,
    pointer: Option<Vec2>,
    /// Smoothed speed of the carried pedal.
    speed: Vec2,
    hover: Option<Hover>,
    focus: Option<(BlockId, Option<usize>)>,
    fine: bool,
    reduced: bool,
    width: f32,
    size: Vec2,
    times_raised: u32,
    slots: Vec<Slot>,
}

impl Default for Board {
    fn default() -> Self {
        let mut board = Self {
            pedals: Vec::new(),
            leaving: Vec::new(),
            guest: None,
            cables: Vec::new(),
            cables_made: 0,
            leads: [Spring::default(); 2],
            drawing_order: Vec::new(),
            intents: Vec::new(),
            gesture: None,
            pointer: None,
            speed: Vec2::ZERO,
            hover: None,
            focus: None,
            fine: false,
            reduced: false,
            width: 900.0,
            size: Vec2::ZERO,
            times_raised: 0,
            slots: Vec::new(),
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

    /// Sets the width available for laying out rows.
    pub fn set_width(&mut self, millimetres: f32) {
        if millimetres.is_finite() && millimetres != self.width {
            self.width = millimetres.clamp(0.0, FAR);
            self.arrange();
        }
    }

    /// Replaces animation with immediate changes where motion is decorative.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced = reduced;
    }

    /// Starts dragging a new pedal, held by its centre at `at`. It follows the
    /// pointer like any other until it is released or cancelled, and is off the
    /// board while the pointer is. After [`Intent::Insert`] it waits for the
    /// [`Board::sync`] that brings the block.
    pub fn carry(&mut self, face: &'static Face, at: Vec2) {
        self.finish();
        self.dismiss_guest();
        self.pointer = sane_point(at);
        self.times_raised += 1;
        self.speed = Vec2::ZERO;
        let mut pedal = Pedal::sample(face);
        let last = self.pointer.unwrap_or_default();
        pedal.center = Spring::at(last);
        pedal.raised = self.times_raised;
        pedal.lift.target = CARRIED_LIFT;
        self.guest = Some(Guest {
            pedal,
            index: 0,
            hidden: self.pointer.is_none(),
            waited: None,
        });
        self.gesture = Some(Gesture::Carry {
            id: None,
            grab: Vec2::ZERO,
            index: 0,
            last,
        });
        self.find_landing_place();
        self.refresh();
    }

    /// Puts keyboard focus on a block, or on one of its face's parts. The part
    /// is highlighted unless the pointer is over a control.
    pub fn set_focus(&mut self, focus: Option<(BlockId, Option<usize>)>) {
        self.focus = focus.filter(|(id, _)| self.index(*id).is_some());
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
        let mut count = 0;
        for view in blocks {
            if self.pedals[..count].iter().any(|p| p.view.id == view.id) {
                continue;
            }
            let known = |pedal: &Pedal| pedal.view.id == view.id;
            if let Some(offset) = self.pedals[count..].iter().position(known) {
                self.pedals[count..=count + offset].rotate_right(1);
                let held = held.filter(|knob| knob.id == view.id);
                if let Some((id, part)) = &mut self.focus
                    && *id == view.id
                    && !std::ptr::eq(self.pedals[count].view.face, view.face)
                {
                    *part = None;
                }
                self.pedals[count].update(view, held.map(|knob| knob.param));
            } else if let Some(index) = self.leaving.iter().position(known) {
                let mut pedal = self.leaving.remove(index);
                pedal.update(view, None);
                pedal.enter();
                self.pedals.insert(count, pedal);
            } else {
                let expected = self.guest.take_if(|guest| {
                    guest.waited.is_some()
                        && guest.index == count
                        && std::ptr::eq(guest.pedal.view.face, view.face)
                });
                let pedal = match expected {
                    Some(Guest { mut pedal, .. }) => {
                        pedal.view.id = view.id;
                        pedal.update(view, None);
                        pedal
                    }
                    None => Pedal::new(view),
                };
                self.pedals.insert(count, pedal);
            }
            count += 1;
        }
        for mut pedal in self.pedals.drain(count..) {
            pedal.leave();
            self.leaving.push(pedal);
        }

        self.arrange();
        for pedal in &mut self.pedals {
            pedal.appear_in_place();
        }
        self.set_focus(self.focus);
        self.find_landing_place();
        self.connect();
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
        let carried = self.carried();
        for pedal in &mut self.pedals {
            moving |= pedal.step(clock, carried == Some(pedal.view.id));
        }
        for pedal in &mut self.leaving {
            moving |= pedal.step(clock, false);
        }
        self.leaving.retain(|pedal| !pedal.is_gone());
        moving |= self.step_guest(clock);
        for lead in &mut self.leads {
            moving |= clock.advance(lead, &LEAD_SHIFT);
        }
        let (pedals, leaving) = (&self.pedals, &self.leaving);
        self.cables.retain(|cable| {
            cable.source.is_none_or(|id| {
                let mut all = pedals.iter().chain(leaving);
                all.any(|pedal| pedal.view.id == id)
            })
        });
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

    /// Writes gear and cables into `scene`, reusing its allocations. Camera and
    /// light are left alone.
    pub fn write_scene(&self, scene: &mut Scene) {
        scene.items.truncate(self.drawing_order.len());
        let hovered = self.hover.and_then(|hover| Some((hover.id, hover.part?)));
        let focused = self.focus.and_then(|(id, part)| Some((id, part?)));
        let marked = hovered.or(focused);
        for (position, &layer) in self.drawing_order.iter().enumerate() {
            let Some(pedal) = self.layer(layer) else {
                continue;
            };
            if scene.items.len() <= position {
                scene.items.push(Item {
                    face: pedal.view.face,
                    pose: Pose::default(),
                    controls: Controls::default(),
                    highlighted: None,
                });
            }
            let highlighted = marked
                .filter(|(id, _)| *id == pedal.view.id)
                .map(|(_, part)| part);
            pedal.write(highlighted, &mut scene.items[position]);
        }

        scene.cables.truncate(self.cables.len());
        for (position, cable) in self.cables.iter().enumerate() {
            if scene.cables.len() <= position {
                scene.cables.push(scene::Cable {
                    points: Vec::new(),
                    radius: 0.0,
                    color: glam::Vec3::ZERO,
                });
            }
            cable.write(self.ends(cable), &mut scene.cables[position]);
        }
    }
}

/// Gestures.
impl Board {
    fn press(&mut self, point: Vec2) {
        self.pointer = Some(point);
        let Some((index, part)) = self.hit(point) else {
            self.gesture = Some(Gesture::Click {
                id: None,
                start: point,
            });
            return;
        };
        let id = self.pedals[index].view.id;
        self.gesture = Some(if let Some(knob) = self.knob(index, part) {
            Gesture::Turn {
                knob,
                last: point,
                turning: false,
            }
        } else if let Some(part) = part {
            let was_bypassed = self.pedals[index].view.bypassed;
            self.pedals[index].stomp(true);
            self.set_bypassed(id, !was_bypassed);
            Gesture::Stomp {
                id,
                part,
                was_bypassed,
            }
        } else {
            self.pedals[index].lift.target = PRESSED_LIFT;
            Gesture::Click {
                id: Some(id),
                start: point,
            }
        });
    }

    /// Resets a knob. Anything else takes it as an ordinary press.
    fn double_click(&mut self, point: Vec2) {
        let hit = self.hit(point);
        let knob = hit.and_then(|(index, part)| Some((index, self.knob(index, part)?)));
        // Tolerates a caller that sends the second press as well.
        let mut origin = None;
        match (self.gesture, knob) {
            (Some(Gesture::Turn { knob, turning, .. }), Some((_, hit)))
                if (knob.id, knob.param) == (hit.id, hit.param) =>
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
        match self.gesture {
            None => {}
            Some(Gesture::Wheel { knob: current, .. })
                if (current.id, current.param) == (knob.id, knob.param) =>
            {
                knob.origin = current.origin;
            }
            Some(Gesture::Wheel { .. }) => self.finish(),
            Some(_) => return,
        }
        let notch = if self.fine { NOTCH * FINE } else { NOTCH };
        let travel = self.travel(knob) + notches * notch;
        self.set_knob(knob, sane_travel(travel));
        self.gesture = Some(Gesture::Wheel { knob, idle: 0.0 });
    }

    fn follow_pointer(&mut self) {
        let hit = self.pointer.and_then(|point| self.hit(point));
        if let Some(Gesture::Wheel { knob, .. }) = self.gesture {
            let over = hit.and_then(|(index, part)| self.knob(index, part));
            if over.is_none_or(|over| (over.id, over.param) != (knob.id, knob.param)) {
                self.finish();
            }
        }
        let Some(point) = self.pointer else {
            if let Some(guest) = &mut self.guest
                && matches!(self.gesture, Some(Gesture::Carry { id: None, .. }))
            {
                guest.hidden = true;
                self.arrange();
            }
            return;
        };
        match self.gesture {
            Some(Gesture::Click { id, start }) if point.distance(start) > CLICK_SLOP => {
                self.gesture = id.and_then(|id| self.pick_up(id, start));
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
            if let Some(index) = self.index(knob.id) {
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
        if let Some(index) = self.index(knob.id) {
            self.pedals[index].knobs[knob.param].snap();
        }
        self.gesture = Some(Gesture::Turn {
            knob,
            last: point,
            turning: true,
        });
    }

    fn pick_up(&mut self, id: BlockId, start: Vec2) -> Option<Gesture> {
        let index = self.index(id)?;
        self.times_raised += 1;
        self.speed = Vec2::ZERO;
        let pedal = &mut self.pedals[index];
        pedal.raised = self.times_raised;
        pedal.lift.target = CARRIED_LIFT;
        pedal.center.velocity = Vec2::ZERO;
        let last = pedal.center.value;
        Some(Gesture::Carry {
            id: Some(id),
            grab: start - last,
            index,
            last,
        })
    }

    fn carry_to(&mut self, point: Vec2) {
        let Some(Gesture::Carry { id, grab, last, .. }) = &mut self.gesture else {
            return;
        };
        let center = point - *grab;
        if id.is_none()
            && let Some(guest) = &mut self.guest
            && guest.hidden
        {
            // Coming back is not a movement.
            guest.hidden = false;
            *last = center;
            self.speed = Vec2::ZERO;
        }
        let id = *id;
        if let Some(pedal) = self.pedal_mut(id) {
            pedal.center.value = center;
            self.find_landing_place();
        }
    }

    /// Moves the gap to the place nearest the carried pedal. Because each
    /// place is where the pedal would really land, this works across rows and
    /// does not depend on neighbours that are still moving.
    fn find_landing_place(&mut self) {
        let Some(Gesture::Carry { index, .. }) = self.gesture else {
            return;
        };
        let (from, _, guest) = self.gap();
        let count = self.pedals.len() + usize::from(guest.is_some());
        let Some(carried) = guest.or(self.pedals.get(from)) else {
            return;
        };
        if self.guest.as_ref().is_some_and(|guest| guest.hidden) {
            return;
        }
        let center = carried.center.value;
        // Being level with a row says more than being near its end.
        let distance = |place: Vec2| ((place - center) * Vec2::new(1.0, 2.0)).length();
        let mut slots = std::mem::take(&mut self.slots);
        let (_, _, guest) = self.gap();
        let place_all = |to: usize, slots: &mut Vec<Slot>| {
            arrange(sizes(&self.pedals, guest, from, to), self.width, slots);
            slots[to].center
        };
        let current = index.min(count - 1);
        let mut best = (
            current,
            distance(place_all(current, &mut slots)) - HYSTERESIS,
        );
        for to in (0..count).filter(|to| *to != current) {
            let distance = distance(place_all(to, &mut slots));
            if distance < best.1 {
                best = (to, distance);
            }
        }

        // Wide gear can start the same row before or after a neighbour, which
        // then moves to the row above. Passing that neighbour decides.
        let mut landing = best.0;
        for _ in 0..count {
            let place = place_all(landing, &mut slots);
            let level = |slot: &&Slot| (slot.center.y - center.y).abs() < slot.row_half;
            let next = slots.get(landing + 1).filter(level);
            let before = landing.checked_sub(1).map(|index| &slots[index]);
            let to = if next.is_some_and(|slot| center.x > slot.center.x) {
                landing + 1
            } else if before
                .filter(level)
                .is_some_and(|slot| center.x < slot.center.x)
            {
                landing - 1
            } else {
                break;
            };
            if place_all(to, &mut slots).distance(place) > 1.0 {
                break;
            }
            landing = to;
        }
        if let Some(Gesture::Carry { index, .. }) = &mut self.gesture {
            *index = landing;
        }
        self.slots = slots;
        self.arrange();
    }

    /// Ends the gesture as if the button was released.
    fn finish(&mut self) {
        let Some(gesture) = self.gesture.take() else {
            return;
        };
        match gesture {
            Gesture::Click { id, .. } => {
                self.set_down(id, Vec2::ZERO);
                self.intents.push(Intent::Select(id));
            }
            Gesture::Carry {
                id: Some(id),
                index,
                ..
            } => self.drop_at(id, index),
            Gesture::Carry {
                id: None, index, ..
            } => self.drop_guest(index),
            Gesture::Turn {
                knob,
                turning: false,
                ..
            } => self.intents.push(Intent::Select(Some(knob.id))),
            Gesture::Turn { .. } | Gesture::Wheel { .. } | Gesture::Stomp { .. } => {
                self.let_go(gesture);
            }
        }
        self.refresh();
    }

    fn drop_at(&mut self, id: BlockId, to: usize) {
        let Some(from) = self.index(id) else { return };
        self.set_down(Some(id), self.speed.clamp_length_max(THROW));
        if from != to {
            let pedal = self.pedals.remove(from);
            self.pedals.insert(to, pedal);
            self.intents.push(Intent::Move { id, to: to.into() });
            self.intents.push(Intent::GestureEnded);
        }
        self.arrange();
        self.connect();
    }

    fn drop_guest(&mut self, index: usize) {
        let speed = self.speed.clamp_length_max(THROW);
        self.guest = self.guest.take().filter(|guest| !guest.hidden);
        if let Some(guest) = &mut self.guest {
            guest.index = index;
            guest.waited = Some(0.0);
            guest.pedal.set_down(speed);
            self.intents.push(Intent::Insert { to: index.into() });
            self.intents.push(Intent::GestureEnded);
        }
        self.arrange();
    }

    /// Fades the guest out if it can be seen.
    fn dismiss_guest(&mut self) {
        if let Some(mut guest) = self.guest.take().filter(|guest| !guest.hidden) {
            guest.pedal.leave();
            self.leaving.push(guest.pedal);
        }
        self.arrange();
    }

    /// Returns whether the guest needs another step.
    fn step_guest(&mut self, clock: Clock) -> bool {
        let Some(guest) = &mut self.guest else {
            return false;
        };
        let moving = guest.pedal.step(clock, guest.waited.is_none());
        let Some(waited) = &mut guest.waited else {
            return moving;
        };
        // A hitch is no reason to give up.
        *waited += clock.seconds.min(0.1);
        if *waited > PATIENCE {
            self.dismiss_guest();
        }
        true
    }

    /// Lets a pedal fall into its place.
    fn set_down(&mut self, id: Option<BlockId>, velocity: Vec2) {
        if let Some(index) = id.and_then(|id| self.index(id)) {
            self.pedals[index].set_down(velocity);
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
            Gesture::Stomp { id, .. } => {
                if let Some(index) = self.index(id) {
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
            Some(Gesture::Click { id, .. }) => self.set_down(id, Vec2::ZERO),
            Some(Gesture::Carry { id: None, .. }) => self.dismiss_guest(),
            Some(Gesture::Carry { id, .. }) => {
                self.set_down(id, self.speed.clamp_length_max(THROW));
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
                id, was_bypassed, ..
            }) => {
                self.set_bypassed(id, was_bypassed);
                if let Some(index) = self.index(id) {
                    self.pedals[index].stomp(false);
                }
            }
            Some(Gesture::Turn { .. }) | None => {}
        }
    }

    /// Ends the gesture if what it holds is about to disappear.
    fn release_stale(&mut self, blocks: &[BlockView]) {
        let Some(gesture) = self.gesture else { return };
        let Some((id, part)) = gesture.target() else {
            return;
        };
        let view = blocks.iter().find(|view| view.id == id);
        let old = self.index(id).map(|index| self.pedals[index].view.face);
        let remains = view.is_some_and(|view| {
            let same_face = old.is_some_and(|face| std::ptr::eq(face, view.face));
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
            Some(Gesture::Carry { id, last, .. }) if clock.seconds > 0.0 => {
                let pedal = match *id {
                    Some(id) => self.pedals.iter_mut().find(|p| p.view.id == id),
                    None => self.guest.as_mut().map(|guest| &mut guest.pedal),
                };
                let Some(pedal) = pedal else {
                    return false;
                };
                let speed = (pedal.center.value - *last) / clock.seconds;
                *last = pedal.center.value;
                self.speed = speed.lerp(self.speed, (-clock.seconds / SPEED_WINDOW).exp());
                if self.speed.length() < 1.0 {
                    self.speed = Vec2::ZERO;
                }
                // The trailing edge rises.
                let lean = self.speed / (LEAN_SPEED + self.speed.length());
                pedal.tilt.target = if clock.reduced {
                    Vec2::ZERO
                } else {
                    lean * LEAN
                };
                self.speed != Vec2::ZERO
            }
            _ => false,
        }
    }
}

/// Lookups and bookkeeping.
impl Board {
    fn index(&self, id: BlockId) -> Option<usize> {
        self.pedals.iter().position(|pedal| pedal.view.id == id)
    }

    fn carried(&self) -> Option<BlockId> {
        match self.gesture {
            Some(Gesture::Carry { id, .. }) => id,
            _ => None,
        }
    }

    /// A pedal in the chain, or the guest if there is no block.
    fn pedal_mut(&mut self, id: Option<BlockId>) -> Option<&mut Pedal> {
        match id {
            Some(id) => self.pedals.iter_mut().find(|p| p.view.id == id),
            None => self.guest.as_mut().map(|guest| &mut guest.pedal),
        }
    }

    fn layer(&self, layer: Layer) -> Option<&Pedal> {
        match layer {
            Layer::Leaving(index) => self.leaving.get(index),
            Layer::Chain(index) => self.pedals.get(index),
            Layer::Guest => self.guest.as_ref().map(|guest| &guest.pedal),
        }
    }

    /// Which pedal is out of order, where it belongs, and the guest if that is
    /// the one. The guest counts as coming after the chain.
    fn gap(&self) -> (usize, usize, Option<&Pedal>) {
        let count = self.pedals.len();
        let guest = self.guest.as_ref().filter(|guest| !guest.hidden);
        match (&self.gesture, guest) {
            (
                Some(Gesture::Carry {
                    id: Some(id),
                    index,
                    ..
                }),
                _,
            ) => {
                let from = self.index(*id).unwrap_or(0);
                (from, (*index).min(count.saturating_sub(1)), None)
            }
            (Some(Gesture::Carry { index, .. }), Some(guest)) => {
                (count, (*index).min(count), Some(&guest.pedal))
            }
            (_, Some(guest)) => (count, guest.index.min(count), Some(&guest.pedal)),
            (_, None) => (0, 0, None),
        }
    }

    /// The topmost pedal under a point, and its control there.
    fn hit(&self, point: Vec2) -> Option<(usize, Option<usize>)> {
        self.drawing_order
            .iter()
            .rev()
            .find_map(|&layer| match layer {
                Layer::Chain(index) => Some((index, self.pedals[index].hit(point)?)),
                Layer::Leaving(_) | Layer::Guest => None,
            })
    }

    /// The knob that is a part of a pedal.
    fn knob(&self, index: usize, part: Option<usize>) -> Option<Knob> {
        let (part, view) = (part?, &self.pedals[index].view);
        match view.face.parts.get(part)?.kind {
            PartKind::Knob { param, .. } => Some(Knob {
                id: view.id,
                part,
                param,
                origin: *view.knobs.get(param)?,
            }),
            _ => None,
        }
    }

    fn travel(&self, knob: Knob) -> f32 {
        self.index(knob.id)
            .and_then(|index| self.pedals[index].view.knobs.get(knob.param).copied())
            .unwrap_or(knob.origin)
    }

    fn set_knob(&mut self, Knob { id, param, .. }: Knob, travel: f32) {
        let Some(index) = self.index(id) else { return };
        let pedal = &mut self.pedals[index];
        if pedal.view.knobs[param] == travel {
            return;
        }
        pedal.view.knobs[param] = travel;
        pedal.knobs[param].target = travel;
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
        if let Some(index) = self.index(id) {
            self.pedals[index].set_bypassed(bypassed);
            self.intents.push(Intent::SetBypassed { id, bypassed });
        }
    }

    /// Gives every pedal its place, leaving a gap for a carried one.
    fn arrange(&mut self) {
        let mut slots = std::mem::take(&mut self.slots);
        let (from, to, guest) = self.gap();
        let sizes = sizes(&self.pedals, guest, from, to);
        self.size = arrange(sizes, self.width, &mut slots);
        self.slots = slots;
        for (position, slot) in self.slots.iter().enumerate() {
            let member = moved_index(position, from, to);
            let pedal = match self.pedals.get_mut(member) {
                Some(pedal) => pedal,
                None => match &mut self.guest {
                    Some(guest) => &mut guest.pedal,
                    None => continue,
                },
            };
            pedal.center.target = slot.center;
            pedal.row_half = slot.row_half;
        }
        let y = |slot: Option<&Slot>| slot.map_or(MARGIN.y, |slot| slot.center.y);
        self.leads[0].target = Vec2::new(-LEAD, y(self.slots.first()));
        self.leads[1].target = Vec2::new(self.size.x + LEAD, y(self.slots.last()));
    }

    /// Plugs the cables in to match the chain. A cable stays plugged into its
    /// source, and its other plug moves.
    fn connect(&mut self) {
        let sources = std::iter::once(None).chain(self.pedals.iter().map(|p| Some(p.view.id)));
        for source in sources {
            if !self.cables.iter().any(|cable| cable.source == source) {
                let from = self.socket(source, true);
                self.cables.push(Cable::new(source, from, self.cables_made));
                self.cables_made += 1;
            }
        }
        for index in 0..self.cables.len() {
            let source = self.cables[index].source;
            let next = match source.map(|id| self.index(id)) {
                None => Some(0),
                Some(Some(position)) => Some(position + 1),
                Some(None) => None,
            };
            let target = match next {
                Some(next) => self.pedals.get(next).map(|pedal| pedal.view.id),
                None => source,
            };
            if self.cables[index].target != target || source.is_none() && target.is_none() {
                let to = if target == source && source.is_some() {
                    self.socket(source, true)
                } else {
                    self.socket(target, false)
                };
                self.cables[index].plug_into(target, to);
            }
        }
    }

    fn pedal(&self, id: BlockId) -> Option<&Pedal> {
        let mut all = self.pedals.iter().chain(&self.leaving);
        all.find(|pedal| pedal.view.id == id)
    }

    /// A pedal's socket. Without a pedal, the off-board end of a lead.
    fn socket(&self, id: Option<BlockId>, output: bool) -> glam::Vec3 {
        match id.and_then(|id| self.pedal(id)) {
            Some(pedal) => pedal.jack(output),
            None => self.leads[usize::from(!output)].value.extend(0.0),
        }
    }

    fn ends(&self, cable: &Cable) -> Ends {
        let (source, target) = (cable.source, cable.target);
        let coiled = source.is_some() && source == target;
        let upper = [source, target]
            .into_iter()
            .flatten()
            .filter_map(|id| self.pedal(id))
            .min_by(|a, b| a.center.value.y.total_cmp(&b.center.value.y));
        let carried = self.carried();
        let is_carried = |id: Option<BlockId>| id.is_some() && id == carried;
        Ends {
            from: self.socket(source, true),
            to: self.socket(target, coiled),
            channel: upper.map_or(0.0, |pedal| {
                pedal.center.value.y + pedal.row_half + ROW_GAP / 2.0
            }),
            clear: (source.is_none() || target.is_none())
                && !is_carried(source)
                && !is_carried(target),
        }
    }

    /// Brings the drawing order and hover up to date.
    fn refresh(&mut self) {
        self.drawing_order.clear();
        let mut order = std::mem::take(&mut self.drawing_order);
        order.extend((0..self.leaving.len()).map(Layer::Leaving));
        order.extend((0..self.pedals.len()).map(Layer::Chain));
        if self.guest.as_ref().is_some_and(|guest| !guest.hidden) {
            order.push(Layer::Guest);
        }
        order.sort_unstable_by_key(|&layer| (self.layer(layer).map(|p| p.raised), layer));
        self.drawing_order = order;
        self.hover = match &self.gesture {
            Some(gesture) => gesture.target().map(|(id, part)| Hover {
                id,
                part,
                active: true,
            }),
            None => self
                .pointer
                .and_then(|point| self.hit(point))
                .map(|(index, part)| Hover {
                    id: self.pedals[index].view.id,
                    part,
                    active: false,
                }),
        };
    }
}

/// Sizes in chain order, with the pedal at `from` moved to `to`. The guest comes
/// after the chain.
fn sizes(
    pedals: &[Pedal],
    guest: Option<&Pedal>,
    from: usize,
    to: usize,
) -> impl Iterator<Item = Vec2> {
    (0..pedals.len() + usize::from(guest.is_some())).filter_map(move |position| {
        let pedal = pedals.get(moved_index(position, from, to)).or(guest);
        pedal.map(|pedal| pedal.view.face.size)
    })
}

fn sane_point(point: Vec2) -> Option<Vec2> {
    point
        .is_finite()
        .then(|| point.clamp(Vec2::splat(-FAR), Vec2::splat(FAR)))
}

/// Which element is at `position` after moving the one at `from` to `to`.
fn moved_index(position: usize, from: usize, to: usize) -> usize {
    if position == to {
        from
    } else if from < to && (from..to).contains(&position) {
        position + 1
    } else if to < from && (to..=from).contains(&position) {
        position - 1
    } else {
        position
    }
}
