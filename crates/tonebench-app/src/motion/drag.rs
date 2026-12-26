//! Carrying gear, and where it lands.

use std::ops::Range;

use glam::Vec2;
use tonebench_engine::{BlockId, Place, Side};

use super::cable::{Cable, Socket};
use super::layout::{self, EMPTY, EMPTY_JACKS, GAP, MARGIN, Slot};
use super::line::{Key, Kind, Token, place, unit_after, unit_before, unit_from};
use super::pedal::{Pedal, face_of, jack_line};
use super::spring::{Clock, Spring};
use super::{BlockView, Board, Gesture, Intent, LEAD, Placement, sane_point};
use crate::scene::Face;

/// How much closer another place must be before the gap moves there.
const HYSTERESIS: f32 = 6.0;
pub(super) const CARRIED_LIFT: f32 = 18.0;
/// Most a carried pedal leans, and the speed at which it leans half as much.
pub(super) const LEAN: f32 = 0.06;
const LEAN_SPEED: f32 = 700.0;
/// Reduction for a whole split, whose boxes lean one by one.
const GROUP_LEAN: f32 = 0.6;
/// Averaging time for pointer speed.
const SPEED_WINDOW: f32 = 0.025;
/// Most speed a pedal keeps when let go, in millimetres per second.
const THROW: f32 = 600.0;
/// How long a new pedal waits at its place for the engine to add it.
const PATIENCE: f32 = 0.5;
/// [`Token::pedal`] of the first of [`Guest::pedals`].
const GUEST: usize = usize::MAX / 2;

/// Position in [`Guest::pedals`] of a [`Token::pedal`].
pub(super) fn guest_index(pedal: usize) -> usize {
    pedal.wrapping_sub(GUEST)
}

/// A new pedal or split that is not in the chain yet.
pub(super) struct Guest {
    /// Its boxes.
    pub pedals: Vec<Pedal>,
    line: Vec<Token>,
    /// Where it was dropped, like [`Gesture::Carry`]'s index.
    index: usize,
    place: Place,
    /// Whether it is held outside the board.
    pub hidden: bool,
    /// Seconds since it was dropped.
    waited: Option<f32>,
}

impl Guest {
    pub fn pedal(face: &'static Face) -> Self {
        Self::new(vec![Pedal::sample(face, false)], &[Kind::Pedal])
    }

    pub fn split(face: &'static Face, merge: &'static Face) -> Self {
        let pedals = vec![Pedal::sample(face, false), Pedal::sample(merge, true)];
        Self::new(pedals, &[Kind::Open, Kind::Divider, Kind::Close])
    }

    fn new(pedals: Vec<Pedal>, kinds: &[Kind]) -> Self {
        let line = kinds.iter().map(|&kind| {
            let index = match kind {
                Kind::Pedal | Kind::Open => 0,
                Kind::Close => 1,
                Kind::Divider => usize::MAX - GUEST,
            };
            let face = pedals.get(index).map(|pedal| pedal.view.face);
            Token {
                kind,
                id: BlockId::default(),
                size: face.map_or(Vec2::ZERO, |face| face.size),
                jacks: face.map_or(0.0, jack_line),
                pedal: GUEST + index,
            }
        });
        Self {
            line: line.collect(),
            pedals,
            index: 0,
            place: Place::default(),
            hidden: false,
            waited: None,
        }
    }

    /// Whether it waits for this block.
    pub fn is_for(&self, view: &BlockView, place: Place) -> bool {
        self.waited.is_some()
            && self.place == place
            && (self.pedals.iter())
                .all(|pedal| std::ptr::eq(pedal.view.face, face_of(view, pedal.merge)))
    }
}

/// The space of a lane without gear, where the carried gear is not counted. All
/// of it takes gear, however large that is and wherever it would end up.
#[derive(Clone, Copy, Debug)]
pub(super) struct EmptyLane {
    /// Like [`Gesture::Carry`]'s index.
    index: usize,
    center: Vec2,
    half: Vec2,
}

impl Board {
    /// Starts carrying new gear.
    pub(super) fn welcome(&mut self, mut guest: Guest, at: Vec2) {
        self.finish();
        self.dismiss_guest();
        self.ghosts = Spring::default();
        self.pointer = sane_point(at);
        self.times_raised += 1;
        self.speed = Vec2::ZERO;
        let center = self.pointer.unwrap_or_default();
        for pedal in &mut guest.pedals {
            pedal.center.value = center;
            pedal.pick_up(center, CARRIED_LIFT, self.times_raised);
        }
        guest.hidden = self.pointer.is_none();
        self.guest = Some(guest);
        self.gesture = Some(Gesture::Carry {
            held: None,
            grab: Vec2::ZERO,
            index: 0,
            center,
            last: center,
        });
        // Its boxes start at the right distance from each other.
        self.arrange();
        for pedal in self.guest.iter_mut().flat_map(|guest| &mut guest.pedals) {
            pedal.carried.iter_mut().for_each(Spring::snap);
        }
        self.place_carried();
        self.connect_guest();
        self.plan_landings();
        self.find_landing_place();
        self.refresh();
    }

    /// Joins the boxes of a new split if they are on the board.
    pub(super) fn connect_guest(&mut self) {
        self.cables.retain(|cable| !cable.is_of(BlockId::default()));
        let is_split = |guest: &Guest| guest.pedals.len() > 1 && !guest.hidden;
        if !self.guest.as_ref().is_some_and(is_split) {
            return;
        }
        for side in [Side::A, Side::B] {
            let socket = Some(Socket {
                id: BlockId::default(),
                side: Some(side),
            });
            let mut cable = Cable::new(socket, self.socket(socket, true), self.cables_made);
            self.cables_made += 1;
            cable.target = socket;
            cable.tint(Some(side), true);
            cable.lay(self.ends(&cable));
            self.cables.push(cable);
        }
    }

    /// Where the gear being dragged would land, for marking the place. Nothing
    /// if nothing is dragged over the board. For a split it is the box in hand,
    /// or the first one of a new split.
    #[must_use]
    pub fn landing(&self) -> Option<Placement> {
        let Some(Gesture::Carry { held, index, .. }) = self.gesture else {
            return None;
        };
        let moving = self.moving();
        let position = match held {
            Some(key) => moving.iter().position(|token| token.key() == key)?,
            None => 0,
        };
        let pedal = match (held, &self.guest) {
            (Some(key), _) => &self.pedals[self.index(key)?],
            (None, Some(guest)) if !guest.hidden => &guest.pedals[0],
            _ => return None,
        };
        Some(Placement {
            face: pedal.view.face,
            center: self.slots.get(index + position)?.center,
        })
    }

    /// Every box being dragged over the board: where it would land, and where it is.
    pub fn landing_boxes(&self) -> impl Iterator<Item = (Placement, Vec2)> + '_ {
        let is_carrying = matches!(self.gesture, Some(Gesture::Carry { .. }));
        let indices = 0..if is_carrying { self.shown.len() } else { 0 };
        indices.filter_map(|index| {
            let (pedal, center) = self.ghost(index)?;
            let face = pedal.view.face;
            Some((Placement { face, center }, pedal.center.value))
        })
    }

    /// Lifts a pedal, or a split with everything in it.
    pub(super) fn pick_up(&mut self, key: Key, start: Vec2) {
        let Some(index) = self.index(key) else { return };
        self.ghosts = Spring::default();
        self.times_raised += 1;
        self.speed = Vec2::ZERO;
        let center = self.pedals[index].center.value;
        self.gesture = Some(Gesture::Carry {
            held: Some(key),
            grab: start - center,
            index: 0,
            center,
            last: center,
        });
        self.hold_group();
        if let Some(Gesture::Carry { index, .. }) = &mut self.gesture {
            *index = self.group.start;
        }
        self.arrange();
        self.plan_landings();
    }

    /// Makes what is carried match the gesture and the chain.
    pub(super) fn hold_group(&mut self) {
        self.group = 0..0;
        let mut origin = Vec2::ZERO;
        if let Some(Gesture::Carry {
            held: Some(key),
            center,
            ..
        }) = self.gesture
        {
            let is_start = |t: &Token| t.id == key.id && matches!(t.kind, Kind::Pedal | Kind::Open);
            if let Some(start) = self.line.iter().position(is_start) {
                self.group = unit_from(&self.line, start);
                origin = center;
            }
        }
        let boxes = self.boxes_in_group();
        for (index, pedal) in self.pedals.iter_mut().enumerate() {
            match (boxes.contains(&index), pedal.carried.is_some()) {
                (true, false) => pedal.pick_up(origin, CARRIED_LIFT, self.times_raised),
                (false, true) => pedal.set_down(Vec2::ZERO),
                _ => {}
            }
        }
    }

    /// Indices into [`Board::pedals`] of what is carried.
    fn boxes_in_group(&self) -> Range<usize> {
        match &self.line[self.group.clone()] {
            [] => 0..0,
            [first, .., last] => first.pedal..last.pedal + 1,
            [only] => only.pedal..only.pedal + 1,
        }
    }

    /// Moves what is carried to `point`.
    pub(super) fn carry_to(&mut self, point: Vec2) {
        let Some(Gesture::Carry {
            held,
            grab,
            center,
            last,
            ..
        }) = &mut self.gesture
        else {
            return;
        };
        *center = point - *grab;
        if held.is_none()
            && let Some(guest) = &mut self.guest
            && guest.hidden
        {
            // Coming back is not a movement.
            guest.hidden = false;
            *last = *center;
            self.speed = Vec2::ZERO;
            self.plan_landings();
            self.place_carried();
            self.connect_guest();
        }
        self.place_carried();
        self.find_landing_place();
    }

    /// Keeps what is carried locked to the pointer.
    pub(super) fn place_carried(&mut self) {
        let Some(Gesture::Carry { center, .. }) = self.gesture else {
            return;
        };
        let guests = self.guest.iter_mut().flat_map(|guest| &mut guest.pedals);
        for pedal in self.pedals.iter_mut().chain(guests) {
            if let Some(offset) = &pedal.carried {
                pedal.center.value = center + offset.value;
            }
        }
    }

    /// Leans what is carried with its speed. Returns whether it will go on
    /// changing.
    pub(super) fn lean(&mut self, speed: Vec2, clock: Clock) -> bool {
        self.speed = speed.lerp(self.speed, (-clock.seconds / SPEED_WINDOW).exp());
        if self.speed.length() < 1.0 {
            self.speed = Vec2::ZERO;
        }
        // The trailing edge rises.
        let mut lean = self.speed / (LEAN_SPEED + self.speed.length()) * LEAN;
        if clock.reduced {
            lean = Vec2::ZERO;
        } else if self.moving().len() > 1 {
            lean *= GROUP_LEAN;
        }
        let guests = self.guest.iter_mut().flat_map(|guest| &mut guest.pedals);
        for pedal in self.pedals.iter_mut().chain(guests) {
            if pedal.carried.is_some() {
                pedal.tilt.target = lean;
            }
        }
        self.speed != Vec2::ZERO
    }

    /// The gear that is out of line: carried, or new and waiting.
    fn moving(&self) -> &[Token] {
        match &self.guest {
            Some(guest) if self.group.is_empty() && !guest.hidden => &guest.line,
            _ => &self.line[self.group.clone()],
        }
    }

    /// The line with the moving gear at `index`.
    fn compose(&self, index: usize, out: &mut Vec<Token>) {
        let before = &self.line[..self.group.start];
        let after = &self.line[self.group.end..];
        out.clear();
        out.extend_from_slice(before);
        out.extend_from_slice(after);
        let index = index.min(out.len());
        out.extend_from_slice(self.moving());
        out[index..].rotate_right(self.moving().len());
    }

    /// Gives every pedal its place, leaving a gap for a carried one.
    pub(super) fn arrange(&mut self) {
        let index = match (&self.gesture, &self.guest) {
            (Some(Gesture::Carry { index, .. }), _) => *index,
            (_, Some(guest)) => guest.index,
            (_, None) => 0,
        };
        let index = index.min(self.line.len() - self.group.len());
        let (mut shown, mut slots) = self.scratch();
        self.compose(index, &mut shown);
        let plan = layout::arrange(&shown, self.terminals(), self.width, &mut slots);
        self.size = plan.size;
        self.filled = plan.filled;
        let anchor = self.anchor(&slots, index);
        for (token, slot) in shown.iter().zip(&slots) {
            let pedal = match self.pedals.get_mut(token.pedal) {
                Some(pedal) => pedal,
                None => {
                    let mut guests = self.guest.iter_mut().flat_map(|guest| &mut guest.pedals);
                    match guests.nth(guest_index(token.pedal)) {
                        Some(pedal) => pedal,
                        None => continue,
                    }
                }
            };
            pedal.center.target = slot.center;
            pedal.below = slot.below;
            pedal.lanes = slot.lanes;
            // A split that lands where there is less room already looks like it.
            if let Some(offset) = &mut pedal.carried {
                offset.target = slot.center - anchor;
            }
        }
        let y = |slot: Option<&Slot>| slot.map_or(MARGIN.y, |slot| slot.center.y);
        if self.ends.is_some() {
            let appears = !std::mem::replace(&mut self.has_ends, !shown.is_empty());
            for (lead, slot) in self.leads.iter_mut().zip(&plan.ends) {
                lead.target = slot.center;
                if appears {
                    lead.snap();
                }
            }
            self.ends_below = plan.ends.map(|slot| slot.below);
        } else {
            self.leads[0].target = Vec2::new(-LEAD, y(slots.first()));
            self.leads[1].target = Vec2::new(self.size.x + LEAD, y(slots.last()));
        }
        (self.shown, self.slots) = (shown, slots);
        self.connect();
    }

    /// Size and socket height of the boxes at both ends.
    fn terminals(&self) -> Option<[layout::Terminal; 2]> {
        self.ends.map(|faces| faces.map(terminal))
    }

    fn scratch(&mut self) -> (Vec<Token>, Vec<Slot>) {
        (
            std::mem::take(&mut self.shown),
            std::mem::take(&mut self.slots),
        )
    }

    /// Where the box in hand is if the moving gear is at `index`.
    fn anchor(&self, slots: &[Slot], index: usize) -> Vec2 {
        match &slots[index..index + self.moving().len()] {
            [] => Vec2::ZERO,
            [only] => only.center,
            [first, .., last] => match self.gesture {
                Some(Gesture::Carry {
                    held: Some(key), ..
                }) if key.merge => last.center,
                Some(Gesture::Carry { held: Some(_), .. }) => first.center,
                _ => first.center.midpoint(last.center),
            },
        }
    }

    /// Makes room for dragging, which must not allocate.
    pub(super) fn reserve(&mut self) {
        let count = self.line.len() + 3;
        self.landings
            .reserve(count.saturating_sub(self.landings.len()));
        self.shown.reserve(count.saturating_sub(self.shown.len()));
        self.slots.reserve(count.saturating_sub(self.slots.len()));
        let layers = 2 * (count + self.leaving.len());
        self.drawing_order
            .reserve(layers.saturating_sub(self.drawing_order.len()));
        let lanes = count.saturating_sub(self.empty_lanes.len());
        self.empty_lanes.reserve(lanes);
    }

    /// Works out where the carried gear would end up in each position. This only
    /// changes when something else does, so moving the pointer stays cheap.
    pub(super) fn plan_landings(&mut self) {
        let mut landings = std::mem::take(&mut self.landings);
        landings.clear();
        self.empty_lanes.clear();
        self.held_end = None;
        if matches!(self.gesture, Some(Gesture::Carry { .. })) && !self.moving().is_empty() {
            let (mut shown, mut slots) = self.scratch();
            for index in 0..=self.line.len() - self.group.len() {
                self.compose(index, &mut shown);
                layout::arrange(&shown, self.terminals(), self.width, &mut slots);
                landings.push(self.anchor(&slots, index));
            }
            self.compose(0, &mut shown);
            shown.drain(..self.moving().len());
            let plan = layout::arrange(&shown, self.terminals(), self.width, &mut slots);
            self.resting_ends = plan.ends.map(|slot| slot.center);
            self.find_empty_lanes(&shown, &slots);
            (self.shown, self.slots) = (shown, slots);
        }
        self.landings = landings;
    }

    fn find_empty_lanes(&mut self, line: &[Token], slots: &[Slot]) {
        for open in (0..line.len()).filter(|&index| line[index].kind == Kind::Open) {
            let close = unit_from(line, open).end - 1;
            let left = slots[open].center.x + line[open].size.x / 2.0;
            let right = slots[close].center.x - line[close].size.x / 2.0;
            let lanes = [(open, Kind::Divider, 0), (close - 1, Kind::Close, 1)];
            for (before, end, lane) in lanes {
                let is_divider = lane == 0 || line[before].kind == Kind::Divider;
                if is_divider && line[before + 1].kind == end {
                    let y = slots[open].center.y + slots[open].lanes[lane];
                    self.empty_lanes.push(EmptyLane {
                        index: before + 1,
                        center: Vec2::new(f32::midpoint(left, right), y - EMPTY_JACKS),
                        half: Vec2::new(right - left, EMPTY.y) / 2.0,
                    });
                }
            }
        }
    }

    /// Moves the gap to the place nearest the carried pedal. Because each
    /// place is where the pedal would really land, this works across rows and
    /// lanes and does not depend on neighbours that are still moving.
    pub(super) fn find_landing_place(&mut self) {
        let Some(Gesture::Carry { index, center, .. }) = self.gesture else {
            return;
        };
        let Some(last) = self.landings.len().checked_sub(1) else {
            return;
        };
        if self.moving().is_empty() {
            return;
        }
        let over_lane = self.empty_lanes.iter().find(|lane| {
            let margin = if lane.index == index { HYSTERESIS } else { 0.0 };
            let apart = (center - lane.center).abs();
            apart.cmple(lane.half + margin).all()
        });
        if let Some(EmptyLane { index: lane, .. }) = over_lane.copied() {
            if let Some(Gesture::Carry { index, .. }) = &mut self.gesture {
                *index = lane;
            }
            self.arrange();
            return;
        }
        // On the box where the chain starts or ends, or beyond it, gear goes first
        // or last. The box may then make way for the gear, but the place where
        // they met keeps counting, or the two would chase each other.
        let is_alone = self.group.len() == self.line.len();
        if let Some(faces) = self.ends.filter(|_| self.has_ends && !is_alone) {
            let over = |&(end, place): &(usize, Vec2)| {
                let reach = faces[end].size / 2.0 + GAP / 2.0;
                let apart = center - place;
                let outwards = if end == 0 { -apart.x } else { apart.x };
                outwards > -reach.x && apart.y.abs() < reach.y
            };
            let places = [0, 1].into_iter().flat_map(|end| {
                [self.resting_ends[end], self.leads[end].target].map(|place| (end, place))
            });
            self.held_end = self.held_end.into_iter().chain(places).find(over);
            if let Some((end, _)) = self.held_end {
                if let Some(Gesture::Carry { index, .. }) = &mut self.gesture {
                    *index = end * last;
                }
                self.arrange();
                return;
            }
        }
        // Being level with a row says more than being near its end.
        let distance = |place: Vec2| ((place - center) * Vec2::new(1.0, 2.0)).length();
        let current = index.min(last);
        let mut best = (current, distance(self.landings[current]) - HYSTERESIS);
        for (index, place) in self.landings.iter().enumerate() {
            let distance = distance(*place);
            if index != current && distance < best.1 {
                best = (index, distance);
            }
        }

        // Wide gear can start the same row before or after a neighbour, which
        // then moves to the row above. Passing that neighbour decides.
        let mut landing = best.0;
        let carried = self.moving().len();
        let (mut shown, mut slots) = self.scratch();
        if landing == 0 && self.has_ends {
            // If it is too wide to go next to the box where the chain starts, that
            // box would be left alone. Going first then takes dropping it there.
            self.compose(0, &mut shown);
            layout::arrange(&shown, self.terminals(), self.width, &mut slots);
            let left = slots[0].center.x - shown[0].size.x / 2.0;
            if left < MARGIN.x + 1.0
                && let Some(unit) = unit_after(&shown, carried)
            {
                landing = unit.len();
            }
        }
        for _ in 0..=last {
            self.compose(landing, &mut shown);
            layout::arrange(&shown, self.terminals(), self.width, &mut slots);
            let middle = |unit: &Range<usize>| {
                let (first, last) = (slots[unit.start], slots[unit.end - 1]);
                let is_level = (first.center.y - center.y).abs() < first.below;
                is_level.then_some((first.center.x + last.center.x) / 2.0)
            };
            let next = unit_after(&shown, landing + carried);
            let before = unit_before(&shown, landing);
            let to = if let Some(unit) = &next
                && middle(unit).is_some_and(|x| center.x > x)
            {
                landing + unit.len()
            } else if let Some(unit) = &before
                && middle(unit).is_some_and(|x| center.x < x)
            {
                landing - unit.len()
            } else {
                break;
            };
            if self.landings[to].distance(self.landings[landing]) > 1.0 {
                break;
            }
            landing = to;
        }
        (self.shown, self.slots) = (shown, slots);
        if let Some(Gesture::Carry { index, .. }) = &mut self.gesture {
            *index = landing;
        }
        self.arrange();
    }

    /// Lets everything that is carried fall into place.
    pub(super) fn set_group_down(&mut self) {
        let speed = self.speed.clamp_length_max(THROW);
        let boxes = self.boxes_in_group();
        for pedal in &mut self.pedals[boxes] {
            pedal.set_down(speed);
        }
        self.group = 0..0;
    }

    /// Ends carrying a block at token `to` of the line without it.
    pub(super) fn drop_at(&mut self, id: BlockId, to: usize) {
        let (from, boxes) = (self.group.start, self.boxes_in_group());
        let count = boxes.len();
        if from != to && count > 0 {
            let mut line = Vec::with_capacity(self.line.len());
            self.compose(to, &mut line);
            let place = place(&line, to);
            let is_box = |token: &&Token| token.kind != Kind::Divider;
            let start = line[..to].iter().filter(is_box).count();
            self.set_group_down();
            if start < boxes.start {
                self.pedals[start..boxes.end].rotate_right(count);
            } else {
                self.pedals[boxes.start..start + count].rotate_left(count);
            }
            for (index, token) in line
                .iter_mut()
                .filter(|token| token.kind != Kind::Divider)
                .enumerate()
            {
                token.pedal = index;
            }
            self.line = line;
            for pedal in self.pedals.iter_mut().filter(|p| p.view.id == id) {
                pedal.view.lane = place.lane;
            }
            self.intents.push(Intent::Move { id, to: place });
            self.intents.push(Intent::GestureEnded);
        } else {
            self.set_group_down();
        }
        self.arrange();
    }

    /// Ends carrying the guest at token `index` of the line.
    pub(super) fn drop_guest(&mut self, index: usize) {
        let speed = self.speed.clamp_length_max(THROW);
        self.guest = self.guest.take().filter(|guest| !guest.hidden);
        if let Some(guest) = &mut self.guest {
            let index = index.min(self.line.len());
            guest.index = index;
            guest.place = place(&self.line, index);
            guest.waited = Some(0.0);
            for pedal in &mut guest.pedals {
                pedal.set_down(speed);
            }
            self.intents.push(Intent::Insert { to: guest.place });
            self.intents.push(Intent::GestureEnded);
        }
        self.arrange();
    }

    /// Fades the guest out if it can be seen.
    pub(super) fn dismiss_guest(&mut self) {
        if let Some(guest) = self.guest.take().filter(|guest| !guest.hidden) {
            self.leaving
                .extend(guest.pedals.into_iter().map(|mut pedal| {
                    pedal.leave();
                    pedal
                }));
        }
        self.connect_guest();
        self.arrange();
    }

    /// Returns whether the guest needs another step.
    pub(super) fn step_guest(&mut self, clock: Clock) -> bool {
        let Some(guest) = &mut self.guest else {
            return false;
        };
        let mut moving = false;
        for pedal in &mut guest.pedals {
            moving |= pedal.step(clock);
        }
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
}

/// A box at an end of the chain, for the layout.
pub(super) fn terminal(face: &'static Face) -> layout::Terminal {
    (face.size, jack_line(face))
}
