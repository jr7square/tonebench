//! Patch cables: stiff leads that ease onto a planned route.
//!
//! The route is where the cable lies at rest: a shallow bow between neighbours,
//! wide bends through the space between rows when the chain wraps. A real lead is
//! too stiff to swing. It goes along with the gear it is plugged into, and what
//! is left between its shape and the route fades without ever overshooting.
//!
//! No cable is ever dragged across the board. It is unplugged when gear is picked
//! up or trades places, slips back to the gear at its other end, and is plugged
//! in again once everything is where it belongs.

use glam::{FloatExt, Vec2, Vec3, Vec4};
use tonebench_engine::{BlockId, Side};

use super::layout::{FORK, GAP, WIDE_FORK};
use super::spring::{Clock, Spring, Tuning};
use crate::gear::lane_color;
use crate::scene;

const POINTS: usize = 40;
const RADIUS: f32 = 3.2;
/// Longer frames than this skip to the end of the movement.
const LONGEST_FRAME: f32 = 0.25;
/// How fast the cable takes on the shape of its route, per second.
const EASE: f32 = 16.0;
/// How far a cable leads out of a plug where it has to turn, and how much of that
/// is straight.
const PLUG: f32 = 30.0;
const STRAIGHT: f32 = 14.0;
/// Size of bends in the route where it has to go round something.
const BEND: f32 = 40.0;
/// How far a cable bows between neighbours.
const DROOP: f32 = 2.5;
/// Offset from the route too small to see.
const REST: f32 = 0.05;
/// How a plug goes in and out.
const REACH: Tuning = Tuning {
    speed: 34.0,
    damping: 1.0,
    rest: 0.01,
};
/// The shortest part of a cable worth drawing.
const STUB: f32 = 0.03;
const TINT: Tuning = Tuning {
    speed: 14.0,
    damping: 1.0,
    rest: 0.001,
};
/// How much closer than their sockets the cables of a pair get, and the length
/// that takes.
const CLOSE: f32 = 0.62;
const GATHER: f32 = 40.0;
/// Half the distance between the cables of a pair. Their sockets just fit.
const PAIR: f32 = 6.9;
const COLORS: [Vec3; 3] = [
    Vec3::new(0.012, 0.012, 0.014),
    Vec3::new(0.16, 0.018, 0.014),
    Vec3::new(0.02, 0.05, 0.11),
];

/// What a cable is plugged into. As a source, a block with a side is where that
/// lane of a split begins; as a target, where it ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Socket {
    pub id: BlockId,
    pub side: Option<Side>,
}

/// How a cable leads to or from a lane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Fan {
    /// From where the lanes begin to gear in one. If the lane wraps, there may be
    /// other rows in the way until right next to the box.
    Out { wraps: bool },
    /// From gear in a lane to where the lanes end.
    In { wraps: bool },
    /// Along an empty lane at this height on the board.
    Through(f32),
}

/// Where a cable has to go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Ends {
    pub from: Vec3,
    pub to: Vec3,
    /// Height on the board of the free space below the upper end's row.
    pub channel: f32,
    /// Nothing is in the way, however far apart the ends are.
    pub clear: bool,
    /// How it leads to or from a lane of a split.
    pub fan: Option<Fan>,
    /// How far gear holds the whole cable above the board.
    pub lift: f32,
    /// Whether both ends are part of the same thing being carried.
    pub carried: bool,
}

impl Ends {
    /// What the shape of the route depends on, wherever it is.
    fn shape(&self) -> Vec4 {
        let level = match self.fan {
            Some(Fan::Through(level)) => level - self.from.y,
            _ => 0.0,
        };
        let across = self.to - self.from;
        Vec4::new(across.x, across.y, self.channel - self.from.y, level)
    }
}

pub(super) struct Cable {
    /// The output it is plugged into, or the guitar.
    pub source: Option<Socket>,
    /// The input it is plugged into, or the amplifier.
    pub target: Option<Socket>,
    /// Where it belongs, if it is to be plugged in at all.
    wanted: Option<Option<Socket>>,
    /// How much of it is out, from zero to one. It is plugged in with one.
    reach: Spring<f32>,
    /// Whether the end that stays plugged in is the one at the target.
    from_target: bool,
    /// Colour outside of any lane.
    plain: Vec3,
    color: Spring<Vec3>,
    /// From one cable to a pair for left and right.
    pair: Spring<f32>,
    points: [Vec2; POINTS],
    route: [Vec2; POINTS],
    length: f32,
    ends: Ends,
    /// Shape of the ends that the route was planned for.
    shape: Vec4,
    awake: bool,
}

impl Cable {
    /// A cable that is not plugged in yet.
    pub fn new(source: Option<Socket>, from: Vec3, color: usize) -> Self {
        let points = [from.truncate(); POINTS];
        Self {
            source,
            target: source,
            wanted: None,
            reach: Spring::default(),
            from_target: false,
            plain: COLORS[color % COLORS.len()],
            color: Spring::at(COLORS[color % COLORS.len()]),
            pair: Spring::default(),
            points,
            route: points,
            shape: Vec4::ZERO,
            length: 0.0,
            ends: Ends {
                from,
                to: from,
                channel: from.y,
                clear: true,
                fan: None,
                lift: 0.0,
                carried: false,
            },
            awake: false,
        }
    }

    /// Takes on the colour of the lane it is in, over time unless it is new.
    pub fn tint(&mut self, lane: Option<Side>, is_new: bool) {
        self.color.target = lane.map_or(self.plain, lane_color);
        if is_new || self.is_away() {
            self.color.snap();
        }
    }

    /// Becomes a pair of cables, or a single one again, over time unless it is
    /// new.
    pub fn pair_up(&mut self, stereo: bool, is_new: bool) {
        self.pair.target = if stereo { 1.0 } else { 0.0 };
        if is_new || self.is_away() {
            self.pair.snap();
        }
    }

    /// Half the distance between left and right, or zero for a single cable.
    pub fn spread(&self) -> f32 {
        self.pair.value.clamp(0.0, 1.0) * PAIR
    }

    /// Whether it comes from this block.
    pub fn is_of(&self, id: BlockId) -> bool {
        self.source.is_some_and(|source| source.id == id)
    }

    /// Follows a block whose identifier changed.
    pub fn rename(&mut self, old: BlockId, new: BlockId) {
        for socket in [&mut self.source, &mut self.target].into_iter().flatten() {
            if socket.id == old {
                socket.id = new;
            }
        }
    }

    /// Lies at rest between `ends`, plugged in.
    pub fn lay(&mut self, ends: Ends) {
        self.wanted = Some(self.target);
        self.reach = Spring::at(1.0);
        self.plan(ends);
        self.settle();
    }

    /// Decides where it belongs, or that it is to be left unplugged.
    pub fn want(&mut self, target: Option<Option<Socket>>) {
        self.wanted = target;
    }

    pub fn is_wanted(&self) -> bool {
        self.wanted.is_some()
    }

    /// Whether it leads to where it belongs.
    pub fn is_bound_for_target(&self) -> bool {
        self.wanted == Some(self.target)
    }

    /// Whether nothing of it is to be seen.
    pub fn is_hidden(&self) -> bool {
        self.reach.value <= STUB
    }

    /// Whether it is unplugged and has gone.
    pub fn is_away(&self) -> bool {
        !self.is_plugged() && self.is_hidden()
    }

    /// Whether both of its plugs are in, or on their way.
    pub fn is_plugged(&self) -> bool {
        self.reach.target > 0.0
    }

    /// Pulls one plug out. The other one stays in.
    pub fn unplug(&mut self, from_target: bool) {
        if self.is_plugged() {
            self.reach.target = 0.0;
            self.from_target = from_target;
        }
    }

    /// Goes back in, if it is at the socket where it belongs. Returns whether it
    /// has changed.
    pub fn plug_in(&mut self) -> bool {
        if self.is_plugged() || !self.is_bound_for_target() {
            return false;
        }
        if self.is_away() {
            self.from_target = false;
        }
        self.reach.target = 1.0;
        true
    }

    /// Goes to another socket while nobody can see it.
    pub fn retarget(&mut self) {
        if let Some(wanted) = self.wanted
            && self.is_away()
        {
            self.target = wanted;
        }
    }

    /// Returns whether it is still moving.
    pub fn step(&mut self, ends: Ends, clock: Clock) -> bool {
        let was_hidden = self.is_hidden();
        let mut changing = clock.advance(&mut self.reach, &REACH);
        changing |= clock.advance(&mut self.color, &TINT);
        changing |= clock.advance(&mut self.pair, &TINT);
        if !self.is_plugged() {
            // Whatever the loose end was plugged into, it goes its own way.
            let distance = if self.from_target {
                ends.to - self.ends.to
            } else {
                ends.from - self.ends.from
            };
            self.move_by(distance);
            self.awake = false;
            return changing;
        }
        if was_hidden {
            self.plan(ends);
            self.settle();
        }
        if ends != self.ends {
            let apart = (ends.shape() - self.shape).abs().max_element();
            if ends.carried && self.ends.carried && apart < REST {
                self.move_by(ends.from - self.ends.from);
                self.ends = ends;
            } else {
                self.follow(ends);
                self.plan(ends);
                self.awake = true;
            }
        }
        if !self.awake {
            return changing;
        }
        if clock.reduced || clock.seconds > LONGEST_FRAME {
            self.settle();
            return changing;
        }
        let left = (-EASE * clock.seconds).exp();
        for (point, route) in self.points.iter_mut().zip(&self.route) {
            *point = route.lerp(*point, left);
        }
        if is_close(&self.points, &self.route, REST) {
            self.settle();
        }
        changing || self.awake
    }

    fn plan(&mut self, ends: Ends) {
        self.ends = ends;
        self.shape = ends.shape();
        self.length = trace(&ends, &mut self.route);
    }

    /// Goes along with what it is plugged into, without changing its shape.
    fn move_by(&mut self, distance: Vec3) {
        self.ends.from += distance;
        self.ends.to += distance;
        let all = [&mut self.points, &mut self.route];
        for point in all.into_iter().flatten() {
            *point += distance.truncate();
        }
    }

    /// Goes along with each end, the more the nearer it is.
    fn follow(&mut self, ends: Ends) {
        let from = ends.from.truncate() - self.points[0];
        let to = ends.to.truncate() - self.points[POINTS - 1];
        for (i, point) in self.points.iter_mut().enumerate() {
            *point += from.lerp(to, ramp(i as f32, 0.0, (POINTS - 1) as f32));
        }
    }

    fn settle(&mut self) {
        self.points = self.route;
        self.awake = false;
    }

    /// Writes the cable, with its plugs exactly at `ends` unless one is loose.
    pub fn write(&self, ends: Ends, out: &mut scene::Cable) {
        let ends = if self.is_plugged() { ends } else { self.ends };
        let segment = self.length / (POINTS - 1) as f32;
        let low = RADIUS + ends.lift.max(0.0);
        // It is too stiff to drop to the board right at a plug.
        let hang = |end: f32, points: f32| {
            let distance = points * segment / 45.0;
            (end - low) * (-distance * distance).exp()
        };
        let last = (POINTS - 1) as f32;
        let reach = self.reach.value.clamp(0.0, 1.0);
        out.radius = RADIUS;
        out.color = self.color.value;
        // Without points there is nothing to draw, and their space is kept.
        out.points.clear();
        if self.is_hidden() {
            return;
        }
        out.points.extend((0..POINTS).map(|i| {
            let along = if self.from_target {
                last - (last - i as f32) * reach
            } else {
                i as f32 * reach
            };
            let (before, share) = ((along as usize).min(POINTS - 2), along.fract());
            let share = if along >= last { 1.0 } else { share };
            let point = self.points[before].lerp(self.points[before + 1], share);
            let height = hang(ends.from.z, along).max(hang(ends.to.z, last - along));
            point.extend(low + height)
        }));
        if self.from_target || reach >= 1.0 {
            out.points[POINTS - 1] = ends.to;
        }
        if !self.from_target || reach >= 1.0 {
            out.points[0] = ends.from;
        }
    }
}

/// Turns a cable into two that run side by side, each `spread` from where it was.
/// Both leave and enter gear level, one socket above the other.
pub(super) fn split(first: &mut scene::Cable, second: &mut scene::Cable, spread: f32) {
    second.clone_from(first);
    let count = first.points.len();
    if count == 0 {
        return;
    }
    let line = |i: usize| second.points[i].truncate();
    // Between the plugs they lie closer together than their sockets.
    let mut along = [0.0; POINTS];
    for i in 1..count {
        along[i] = along[i - 1] + line(i).distance(line(i - 1));
    }
    let length = along[count - 1];
    let offsets: [Vec2; POINTS] = std::array::from_fn(|i| {
        if i == 0 || i + 1 >= count {
            return Vec2::Y * spread;
        }
        let from_plug = along[i].min(length - along[i]);
        let t = ((from_plug - PLUG) / GATHER).clamp(0.0, 1.0);
        let closer = 1.0 - (1.0 - CLOSE) * t * t * (3.0 - 2.0 * t);
        (line(i + 1) - line(i - 1)).normalize_or(Vec2::X).perp() * spread * closer
    });
    for (i, offset) in offsets.iter().enumerate().take(count) {
        first.points[i] -= offset.extend(0.0);
        second.points[i] += offset.extend(0.0);
    }
}

fn is_close(a: &[Vec2], b: &[Vec2], limit: f32) -> bool {
    a.iter()
        .zip(b)
        .all(|(a, b)| a.distance_squared(*b) < limit * limit)
}

fn ramp(x: f32, from: f32, to: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Points of a planned path before they are evenly spaced.
const BEND_POINTS: usize = 8;
type Path = [Vec2; 4 * BEND_POINTS + 2];

/// Plans the resting shape as evenly spaced points and returns its length.
fn trace(ends: &Ends, route: &mut [Vec2; POINTS]) -> f32 {
    let (a, b) = (ends.from.truncate(), ends.to.truncate());
    let path = match ends.fan {
        Some(fan) => {
            // Too close to fan out, it takes whatever way there is.
            let fans = ramp(b.x - a.x, 0.0, FORK / 2.0);
            blend(fans, || around(a, b, ends), || spread(a, b, fan))
        }
        None if ends.clear => sweep(a, b),
        None => blend(detour(a, b, ends), || droop(a, b), || around(a, b, ends)),
    };

    let length: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
    let (mut from, mut passed) = (0, 0.0);
    for (i, point) in route.iter_mut().enumerate() {
        let wanted = length * i as f32 / (POINTS - 1) as f32;
        let mut span = path[from].distance(path[from + 1]);
        while passed + span < wanted && from + 2 < path.len() {
            passed += span;
            from += 1;
            span = path[from].distance(path[from + 1]);
        }
        let t = if span > 0.0 {
            ((wanted - passed) / span).min(1.0)
        } else {
            0.0
        };
        *point = path[from].lerp(path[from + 1], t);
    }
    route[0] = a;
    route[POINTS - 1] = b;
    length
}

/// Goes from one path to the other as `t` goes from zero to one.
fn blend(t: f32, from: impl Fn() -> Path, to: impl Fn() -> Path) -> Path {
    if t <= 0.0 {
        return from();
    }
    let mut path = to();
    if t < 1.0 {
        for (point, from) in path.iter_mut().zip(from()) {
            *point = from.lerp(*point, t);
        }
    }
    path
}

/// How much a cable has to go round something, from zero to one.
fn detour(a: Vec2, b: Vec2, ends: &Ends) -> f32 {
    if ends.clear {
        return 0.0;
    }
    let across = b.x - a.x;
    (1.0 - ramp(across, -10.0, 8.0)).max(ramp(across, GAP * 2.0, GAP * 3.5))
}

/// One wide curve through open space, level at both plugs.
fn sweep(a: Vec2, b: Vec2) -> Path {
    let reach = ((b.x - a.x) * 0.5).max(PLUG).min(a.distance(b));
    let lead = Vec2::new(reach, 0.0);
    std::array::from_fn(|i| {
        let t = i as f32 / (4 * BEND_POINTS + 1) as f32;
        let (first, last) = (a.lerp(a + lead, t), (b - lead).lerp(b, t));
        let middle = (a + lead).lerp(b - lead, t);
        first.lerp(middle, t).lerp(middle.lerp(last, t), t)
    })
}

/// Bows a short lead slightly. It leaves both plugs level.
fn droop(a: Vec2, b: Vec2) -> Path {
    let slack = ((b.x - a.x) / GAP).clamp(0.0, 1.0);
    std::array::from_fn(|i| {
        let t = i as f32 / (4 * BEND_POINTS + 1) as f32;
        let u = 2.0 * t - 1.0;
        let arch = (1.0 - u * u) * (1.0 - u * u);
        Vec2::new(
            a.x.lerp(b.x, t),
            a.y.lerp(b.y, ramp(t, 0.0, 1.0)) + DROOP * arch * slack,
        )
    })
}

/// Leads a cable between a split and its lane: it changes height next to the box,
/// where nothing is in the way, and runs level along the lane.
fn spread(a: Vec2, b: Vec2, fan: Fan) -> Path {
    const LAST: usize = 4 * BEND_POINTS + 1;
    let across = (b.x - a.x).max(0.0);
    match fan {
        Fan::Out { wraps } => {
            let to = Vec2::new(
                if wraps {
                    across.min(WIDE_FORK)
                } else {
                    b.x - a.x
                },
                b.y - a.y,
            );
            let bend = bend(to, ramp(to.x, FORK, FORK * 2.0), wraps);
            std::array::from_fn(|i| match i {
                LAST => b,
                _ => a + bend(i as f32 / (LAST - 1) as f32),
            })
        }
        Fan::In { wraps } => {
            let mut path = spread(-b, -a, Fan::Out { wraps });
            path.reverse();
            path.map(|point| -point)
        }
        Fan::Through(level) => {
            let half = Vec2::new(a.x + across / 2.0, level);
            let (out, back) = (bend(half - a, 1.0, false), bend(half - b, 1.0, false));
            std::array::from_fn(|i| {
                let t = 2.0 * i as f32 / LAST as f32;
                if t < 1.0 {
                    a + out(t)
                } else {
                    b + back(2.0 - t)
                }
            })
        }
    }
}

/// A curve from a plug to somewhere at another height, level at both ends. It
/// gets there early if there is room. The more `free` the far end is of another
/// plug, the less slack it needs. Where a `crowded` lane wraps, cables stand up
/// steeply to stay clear of each other.
fn bend(to: Vec2, free: f32, crowded: bool) -> impl Fn(f32) -> Vec2 {
    let across = to.x.signum() * to.x.abs().min(FORK * 1.5);
    let (near, far) = if crowded {
        (1.3.lerp(1.0, free), 1.3.lerp(0.6, free))
    } else {
        (0.8, 0.8.lerp(0.6, free))
    };
    move |t| {
        // A cubic Bézier curve.
        let rest = 1.0 - t;
        let (first, second, end) = (3.0 * rest * rest * t, 3.0 * rest * t * t, t * t * t);
        Vec2::new(
            across * (first * near + second * (1.0 - far) + end),
            to.y * (second + end),
        )
    }
}

/// Leads a cable past other gear: a droop between neighbours, or a detour
/// through the channel.
fn around(a: Vec2, b: Vec2, ends: &Ends) -> Path {
    let across = b.x - a.x;
    let detour = detour(a, b, ends);
    // Shrinks the detours of a cable that is being coiled up.
    let spread = (a.distance(b) / GAP).min(1.0);
    let stub = (across / 4.0).max(0.0).lerp(PLUG, detour) * spread;
    // A free cable slopes; one that goes round something drops straight.
    let inner = (across * 0.36).max(0.0).lerp(PLUG, detour) * spread;
    let bend = BEND + (1.0 - detour) * GAP * 10.0;
    let lower = a.y.max(b.y);
    let y = lower + (DROOP.lerp(ends.channel - lower, detour)) * spread;
    let corners = [
        a,
        a + Vec2::new(stub, 0.0),
        Vec2::new(a.x + inner, y),
        Vec2::new(b.x - inner, y),
        b - Vec2::new(stub, 0.0),
        b,
    ];

    let mut path: Path = [a; 4 * BEND_POINTS + 2];
    let mut used = 1;
    for (index, corner) in corners.windows(3).enumerate() {
        let (into, out) = (corner[0] - corner[1], corner[2] - corner[1]);
        // Bends share the stretch between them, but not the ones at the plugs.
        let room = |side: Vec2, at_plug: bool| {
            let length = side.length();
            let straight = STRAIGHT.min(length * 0.5);
            bend.min(if at_plug {
                length - straight
            } else {
                length * 0.5
            })
        };
        let start = corner[1] + into.clamp_length_max(room(into, index == 0));
        let end = corner[1] + out.clamp_length_max(room(out, index == 3));
        for i in 0..BEND_POINTS {
            let t = i as f32 / (BEND_POINTS - 1) as f32;
            path[used] = start.lerp(corner[1], t).lerp(corner[1].lerp(end, t), t);
            used += 1;
        }
    }
    path[used] = b;
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ends(from: Vec2, to: Vec2, channel: f32) -> Ends {
        Ends {
            from: from.extend(16.0),
            to: to.extend(16.0),
            channel,
            clear: false,
            fan: None,
            lift: 0.0,
            carried: false,
        }
    }

    #[test]
    fn neighbours_are_joined_by_a_shallow_bow_inside_the_gap() {
        let mut route = [Vec2::ZERO; POINTS];
        let (a, b) = (Vec2::new(100.0, 50.0), Vec2::new(100.0 + GAP, 54.0));
        let length = trace(&ends(a, b, 130.0), &mut route);
        assert_eq!((route[0], route[POINTS - 1]), (a, b));
        assert!(route.iter().all(|p| p.x >= a.x - 0.01 && p.x <= b.x + 0.01));
        let lowest = route.iter().map(|p| p.y).fold(0.0, f32::max);
        assert!((54.0..57.0).contains(&lowest), "{lowest}");
        assert!(length < a.distance(b) * 1.1);
    }

    #[test]
    fn a_row_change_runs_between_the_rows() {
        let mut route = [Vec2::ZERO; POINTS];
        let (a, b) = (Vec2::new(600.0, 60.0), Vec2::new(40.0, 230.0));
        trace(&ends(a, b, 150.0), &mut route);
        for p in &route {
            assert!(p.x > b.x - PLUG - 1.0 && p.x < a.x + PLUG + 1.0);
            // Between the plugs' columns it must stay in the channel.
            if p.x > b.x + BEND && p.x < a.x - BEND {
                assert!((p.y - 150.0).abs() < 0.01, "{p}");
            }
        }
    }

    #[test]
    fn eases_onto_its_route_without_swinging() {
        let place = |x: f32| ends(Vec2::new(x, 50.0), Vec2::new(x + 40.0, 50.0), 130.0);
        for rate in [30.0, 60.0, 144.0] {
            let clock = Clock {
                seconds: 1.0 / rate,
                reduced: false,
            };
            let mut cable = Cable::new(None, place(0.0).to, 0);
            cable.lay(place(0.0));
            // Only one end moves, so that it has to change its shape.
            let mut moved = place(0.0);
            moved.to.y += 60.0;
            let mut left = f32::INFINITY;
            let mut frames = 0;
            while cable.step(moved, clock) {
                frames += 1;
                assert_eq!(cable.points[POINTS - 1], moved.to.truncate());
                let offsets = cable.points.iter().zip(&cable.route);
                let now = offsets.map(|(a, b)| a.distance(*b)).fold(0.0, f32::max);
                assert!(now < left, "swings at {rate} Hz");
                left = now;
            }
            assert!(frames as f32 / rate < 0.6, "{frames} frames at {rate} Hz");
            assert_eq!(cable.points, cable.route);
        }
    }
}
