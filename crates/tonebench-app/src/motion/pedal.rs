//! One pedal: its animated state and which part of it the pointer is over.

use glam::{Vec2, Vec3};
use tonebench_engine::BlockId;

use super::BlockView;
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
    /// Its target is the pedal's place in the layout.
    pub center: Spring<Vec2>,
    pub row_half: f32,
    /// Input and output sockets relative to the centre.
    jacks: [Vec2; 2],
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
    pub fn new(view: &BlockView) -> Self {
        let mut pedal = Self {
            view: BlockView {
                knobs: Vec::new(),
                defaults: Vec::new(),
                ..*view
            },
            center: Spring::default(),
            row_half: 0.0,
            jacks: [false, true].map(|output| find_jack(view.face, output)),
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

    /// A pedal that is not in the chain, with its knobs in the middle.
    pub fn sample(face: &'static Face) -> Self {
        let params = face.parts.iter().map(|part| match part.kind {
            PartKind::Knob { param, .. } | PartKind::Toggle { param, .. } => param + 1,
            _ => 0,
        });
        let mut pedal = Self::new(&BlockView {
            id: BlockId::default(),
            face,
            knobs: vec![0.5; params.max().unwrap_or(0)],
            defaults: Vec::new(),
            bypassed: false,
            lane: tonebench_engine::Lane::Main,
            merge: None,
        });
        pedal.placed = true;
        pedal
    }

    /// Puts a pedal that has just been added straight into its place.
    pub fn appear_in_place(&mut self) {
        if !self.placed {
            self.center.snap();
            self.placed = true;
        }
    }

    /// Lets it fall into its place.
    pub fn set_down(&mut self, velocity: Vec2) {
        self.lift.target = 0.0;
        self.tilt.target = Vec2::ZERO;
        self.center.velocity += velocity;
    }

    /// Fades in, or back in.
    pub fn enter(&mut self) {
        self.lift.target = 0.0;
        self.opacity.target = 1.0;
    }

    /// Lets go of everything and fades out.
    pub fn leave(&mut self) {
        self.center = Spring::at(self.center.value);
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
        if !std::ptr::eq(self.view.face, view.face) {
            self.view.face = view.face;
            self.jacks = [false, true].map(|output| find_jack(view.face, output));
        }
        self.view.defaults.clone_from(&view.defaults);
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
    /// while the pedal is `held`.
    pub fn step(&mut self, clock: Clock, held: bool) -> bool {
        let mut moving = !held && clock.advance(&mut self.center, &SLIDE);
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

    /// Position and height of a cable socket.
    pub fn jack(&self, output: bool) -> Vec3 {
        let offset = self.jacks[usize::from(output)];
        let tilt = self.tilt.value;
        let raise = -offset.x * tilt.x.tan() - offset.y * tilt.y.tan();
        (self.center.value + offset).extend(self.view.face.height / 2.0 + self.lift.value + raise)
    }

    /// Whether `point` is on the pedal, and the control it would operate.
    /// Everything except knobs and footswitches is bare enclosure.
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
            led,
        } = &mut item.controls;
        knobs.clear();
        knobs.extend(self.knobs.iter().map(|knob| knob.value.clamp(0.0, 1.0)));
        *pressed = self.depth.value.clamp(0.0, 1.0);
        *led = self.led.value.clamp(0.0, 1.0);
        item.highlighted = highlighted;
    }
}

pub(super) fn sane_travel(travel: f32) -> f32 {
    if travel.is_nan() {
        0.0
    } else {
        travel.clamp(0.0, 1.0)
    }
}

fn find_jack(face: &Face, output: bool) -> Vec2 {
    let edge = if output { 0.5 } else { -0.5 };
    face.parts
        .iter()
        .find(|part| matches!(part.kind, PartKind::Jack { output: o } if o == output))
        .map_or(Vec2::new(face.size.x * edge, 0.0), |part| part.center)
}

/// Whether a point relative to the centre is within the rounded outline.
fn is_inside(face: &Face, point: Vec2) -> bool {
    let corner = (point.abs() - face.size / 2.0 + face.corner).max(Vec2::ZERO);
    let outside = (point.abs() - face.size / 2.0).max_element() > 0.0;
    !outside && corner.length() <= face.corner.max(0.01)
}
