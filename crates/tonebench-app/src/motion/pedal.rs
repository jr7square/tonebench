//! One box: its animated state and which part of it the pointer is over.

use glam::{Vec2, Vec3};
use tonebench_engine::{BlockId, Side};

use super::BlockView;
use super::line::Key;
use super::spring::{Clock, Spring, Tuning};
use crate::scene::{Controls, Face, Item, PartKind, Pose};

const SLIDE: Tuning = Tuning {
    speed: 21.0,
    damping: 0.82,
    rest: 0.02,
};
const LIFT: Tuning = Tuning {
    speed: 32.0,
    damping: 0.5,
    rest: 0.02,
};
const TILT: Tuning = Tuning {
    speed: 18.0,
    damping: 0.6,
    rest: 0.0003,
};
const FADE: Tuning = Tuning {
    speed: 24.0,
    damping: 1.0,
    rest: 0.004,
};
const TURN: Tuning = Tuning {
    speed: 32.0,
    damping: 1.0,
    rest: 0.0003,
};
const STOMP: Tuning = Tuning {
    speed: 85.0,
    damping: 0.9,
    rest: 0.004,
};
const GLOW: Tuning = Tuning {
    speed: 45.0,
    damping: 1.0,
    rest: 0.003,
};
/// Height from which new pedals are set down, and to which old ones rise.
const ENTRY_LIFT: f32 = 14.0;

pub(super) struct Pedal {
    pub view: BlockView,
    /// Whether it is the box that joins the lanes of a split. Then `view.face`
    /// is the design of that box.
    pub merge: bool,
    /// Its target is the pedal's place in the layout.
    pub center: Spring<Vec2>,
    /// Position relative to what is being carried, if it is part of that.
    pub carried: Option<Spring<Vec2>>,
    /// Distance from its place down to the end of its row.
    pub below: f32,
    /// Height of the lanes relative to the centre, at the boxes of a split.
    pub lanes: [f32; 2],
    /// Input and output sockets relative to the centre, for lane A and lane B.
    jacks: [[Vec2; 2]; 2],
    pub lift: Spring<f32>,
    pub tilt: Spring<Vec2>,
    opacity: Spring<f32>,
    /// Visible knob travel.
    pub knobs: Vec<Spring<f32>>,
    depth: Spring<f32>,
    /// Whether a foot is on the switch.
    pub stomped: bool,
    led: Spring<f32>,
    /// Orders pedals that were picked up above the rest. Zero is on the board.
    pub raised: u32,
    /// Whether it already has a position to move from.
    placed: bool,
}

impl Pedal {
    pub fn new(view: &BlockView, merge: bool) -> Self {
        let face = face_of(view, merge);
        let mut pedal = Self {
            view: BlockView {
                knobs: Vec::new(),
                defaults: Vec::new(),
                notches: Vec::new(),
                face,
                ..*view
            },
            merge,
            center: Spring::default(),
            carried: None,
            below: 0.0,
            lanes: [0.0; 2],
            jacks: [false, true].map(|output| find_jacks(face, output)),
            lift: Spring::at(ENTRY_LIFT),
            tilt: Spring::default(),
            opacity: Spring::default(),
            knobs: Vec::new(),
            depth: Spring::default(),
            stomped: false,
            led: Spring::default(),
            raised: 0,
            placed: false,
        };
        pedal.update(view, None);
        pedal.led.snap();
        pedal.enter();
        pedal
    }

    /// The box this is.
    pub fn key(&self) -> Key {
        Key {
            id: self.view.id,
            merge: self.merge,
        }
    }

    /// A pedal that is not in the chain, with its knobs in the middle.
    pub fn sample(face: &'static Face, merge: bool) -> Self {
        let params = face.parts.iter().map(|part| match part.kind {
            PartKind::Knob { param, .. } | PartKind::Toggle { param, .. } => param + 1,
            _ => 0,
        });
        let view = BlockView {
            id: BlockId::default(),
            face,
            knobs: vec![0.5; params.max().unwrap_or(0)],
            defaults: Vec::new(),
            notches: Vec::new(),
            bypassed: false,
            lane: tonebench_engine::Lane::Main,
            merge: None,
            stereo: [false; 2],
        };
        let mut pedal = Self::new(&view, merge);
        pedal.placed = true;
        pedal
    }

    /// Puts a pedal that has just been added straight into its place.
    pub fn appear_in_place(&mut self) {
        if !self.placed {
            self.center.snap();
            if let Some(offset) = &mut self.carried {
                offset.snap();
            }
            self.placed = true;
        }
    }

    /// Lifts it to be carried by something at `origin`.
    pub fn pick_up(&mut self, origin: Vec2, lift: f32, raised: u32) {
        self.lift.target = lift;
        self.raised = raised;
        self.center.velocity = Vec2::ZERO;
        self.carried = Some(Spring::at(self.center.value - origin));
    }

    /// Lets it fall into its place.
    pub fn set_down(&mut self, velocity: Vec2) {
        self.lift.target = 0.0;
        self.tilt.target = Vec2::ZERO;
        self.center.velocity += velocity;
        if let Some(offset) = self.carried.take() {
            self.center.velocity += offset.velocity;
        }
    }

    /// Fades in, or back in.
    pub fn enter(&mut self) {
        self.lift.target = 0.0;
        self.opacity.target = 1.0;
    }

    /// Lets go of everything and fades out.
    pub fn leave(&mut self) {
        self.center = Spring::at(self.center.value);
        self.carried = None;
        self.lift.target = ENTRY_LIFT;
        self.tilt.target = Vec2::ZERO;
        self.opacity.target = 0.0;
        self.stomped = false;
    }

    pub fn is_gone(&self) -> bool {
        self.opacity.target <= 0.0 && self.opacity.value <= 0.0
    }

    /// Takes over the engine's state, except for the `held` parameter.
    pub fn update(&mut self, view: &BlockView, held: Option<usize>) {
        let face = face_of(view, self.merge);
        if !std::ptr::eq(self.view.face, face) {
            self.view.face = face;
            self.jacks = [false, true].map(|output| find_jacks(face, output));
        }
        self.view.lane = view.lane;
        self.view.stereo = view.stereo;
        self.view.defaults.clone_from(&view.defaults);
        self.view.notches.clone_from(&view.notches);
        self.set_bypassed(view.bypassed);
        self.view.knobs.resize(view.knobs.len(), 0.0);
        self.knobs.truncate(view.knobs.len());
        for (param, travel) in view.knobs.iter().enumerate() {
            let travel = sane_travel(*travel);
            if self.knobs.len() <= param {
                self.knobs.push(Spring::at(travel));
            } else if held == Some(param) {
                continue;
            }
            self.view.knobs[param] = travel;
            self.knobs[param].target = travel;
        }
    }

    pub fn set_bypassed(&mut self, bypassed: bool) {
        self.view.bypassed = bypassed;
        self.led.target = if bypassed { 0.0 } else { 1.0 };
    }

    /// Returns whether anything still moves. Position belongs to the pointer
    /// while the pedal is carried.
    pub fn step(&mut self, clock: Clock) -> bool {
        let held = self.carried.is_some();
        let mut moving = match &mut self.carried {
            Some(offset) => clock.advance(offset, &SLIDE),
            None => clock.advance(&mut self.center, &SLIDE),
        };
        moving |= clock.advance(&mut self.lift, &LIFT);
        if self.lift.value < 0.0 {
            // It hit the board, and bounces.
            self.lift.value = -self.lift.value;
            self.lift.velocity = -self.lift.velocity;
        }
        if !moving && !held && self.lift.target <= 0.0 {
            self.raised = 0;
        }
        moving |= clock.advance(&mut self.tilt, &TILT);
        moving |= clock.advance(&mut self.opacity, &FADE);
        moving |= clock.advance(&mut self.led, &GLOW);
        for knob in &mut self.knobs {
            moving |= clock.advance(knob, &TURN);
        }
        if self.is_switch_released() {
            self.depth.target = 0.0;
        }
        moving |= clock.advance(&mut self.depth, &STOMP);
        moving || self.is_switch_released()
    }

    /// Even the quickest tap travels all the way down before coming up, so it
    /// can be seen.
    fn is_switch_released(&self) -> bool {
        !self.stomped && self.depth.target > 0.0 && self.depth.value > 0.9
    }

    /// Starts pressing or releasing the footswitch.
    pub fn stomp(&mut self, down: bool) {
        self.stomped = down;
        if down {
            self.depth.target = 1.0;
        }
    }

    /// Whether a box of a split belongs level with the row of `other`, as far as
    /// a lane is concerned.
    pub fn is_level(&self, side: Side, other: &Self) -> bool {
        let lane = self.center.target.y + self.lanes[usize::from(side == Side::B)];
        (lane - other.center.target.y - jack_line(other.view.face)).abs() < 1.0
    }

    /// Position and height of a cable socket. Where a box has one for each lane,
    /// it is that of lane A unless `side` says otherwise.
    pub fn jack(&self, output: bool, side: Option<Side>) -> Vec3 {
        let lane = usize::from(side == Some(Side::B));
        let offset = self.jacks[usize::from(output)][lane];
        let tilt = self.tilt.value;
        let raise = -offset.x * tilt.x.tan() - offset.y * tilt.y.tan();
        (self.center.value + offset).extend(self.view.face.height / 2.0 + self.lift.value + raise)
    }

    /// Whether `point` is on the pedal, and the control it would operate.
    /// Everything except knobs and switches is bare enclosure.
    pub fn hit(&self, point: Vec2) -> Option<Option<usize>> {
        let point = point - self.center.value;
        is_inside(self.view.face, point).then(|| {
            self.view
                .face
                .parts
                .iter()
                .enumerate()
                .filter_map(|(index, part)| {
                    let (radius, reach) = match part.kind {
                        PartKind::Knob { param, radius, .. } if param < self.knobs.len() => {
                            (radius, (radius + 2.5).max(7.0))
                        }
                        PartKind::Toggle { param, radius } if param < self.knobs.len() => {
                            (radius, radius + 2.0)
                        }
                        PartKind::Footswitch { radius } => (radius, (radius + 4.0).max(9.0)),
                        _ => return None,
                    };
                    let distance = point.distance(part.center);
                    (distance <= reach).then_some((index, distance - radius))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(index, _)| index)
        })
    }

    pub fn write(&self, highlighted: Option<usize>, item: &mut Item) {
        item.face = self.view.face;
        item.pose = Pose {
            center: self.center.value,
            lift: self.lift.value,
            tilt: self.tilt.value,
            opacity: self.opacity.value.clamp(0.0, 1.0),
        };
        let Controls {
            knobs,
            pressed,
            tapped: _,
            led,
        } = &mut item.controls;
        knobs.clear();
        knobs.extend(self.knobs.iter().map(|knob| knob.value.clamp(0.0, 1.0)));
        *pressed = self.depth.value.clamp(0.0, 1.0);
        *led = self.led.value.clamp(0.0, 1.0);
        item.highlighted = highlighted;
        item.spread = [[0.0; 2]; 2];
    }
}

pub(super) fn sane_travel(travel: f32) -> f32 {
    if travel.is_nan() {
        0.0
    } else {
        travel.clamp(0.0, 1.0)
    }
}

/// The design of one of a block's boxes.
pub(super) fn face_of(view: &BlockView, merge: bool) -> &'static Face {
    view.merge.filter(|_| merge).unwrap_or(view.face)
}

/// The upper and the lower socket on one side, which may be the same.
pub(super) fn find_jacks(face: &Face, output: bool) -> [Vec2; 2] {
    let is_wanted = |kind: &PartKind| matches!(kind, PartKind::Jack { output: o } if *o == output);
    let jacks = || {
        let parts = face.parts.iter().filter(|part| is_wanted(&part.kind));
        parts.map(|part| part.center)
    };
    let edge = Vec2::new(face.size.x * if output { 0.5 } else { -0.5 }, 0.0);
    [
        jacks().min_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or(edge),
        jacks().max_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or(edge),
    ]
}

/// Height of the line that a face's cables are on, relative to its centre.
pub(super) fn jack_line(face: &Face) -> f32 {
    let [upper, lower] = find_jacks(face, false);
    f32::midpoint(upper.y, lower.y)
}

/// Whether a point relative to the centre is within the rounded outline.
fn is_inside(face: &Face, point: Vec2) -> bool {
    let corner = (point.abs() - face.size / 2.0 + face.corner).max(Vec2::ZERO);
    let outside = (point.abs() - face.size / 2.0).max_element() > 0.0;
    !outside && corner.length() <= face.corner.max(0.01)
}
