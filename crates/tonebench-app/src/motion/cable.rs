//! Patch cables: Verlet ropes that settle onto a planned route.
//!
//! The route is where the cable lies at rest. It droops between neighbours and
//! runs through the space between rows when the chain wraps. The rope is pulled
//! towards it, so a swinging cable always ends up somewhere sensible.

use glam::{FloatExt, Vec2, Vec3, Vec4};
use tonebench_engine::{BlockId, Side};

use super::layout::{FORK, GAP};
use super::spring::{Clock, Spring, Tuning};
use crate::gear::lane_color;
use crate::scene;

const POINTS: usize = 40;
const RADIUS: f32 = 2.8;
/// Simulation step in seconds.
const STEP: f32 = 1.0 / 160.0;
/// Longer frames than this skip to the end of the swing.
const LONGEST_FRAME: f32 = 0.25;
/// Pull towards the route, per second squared.
const PULL: f32 = 170.0;
/// Air resistance, per second.
const DRAG: f32 = 7.0;
/// How fast surplus length is taken up, per second.
const REEL: f32 = 20.0;
/// Passes per step that shorten overstretched segments.
const TIGHTENING_PASSES: usize = 2;
/// Length of cable held straight by the plug.
const PLUG: f32 = 22.0;
/// Size of bends in the route where it has to go round something.
const BEND: f32 = 26.0;
/// Resistance to bending away from the shape of the route.
const STIFFNESS: f32 = 0.45;
/// How far a cable droops between neighbours.
const DROOP: f32 = 16.0;
/// How far the sides of the droop are pushed apart.
const BULGE: f32 = 14.0;
/// Offset from the route too small to see.
const REST: f32 = 0.05;
/// Steps without movement after which rounding must have stopped a very long
/// cable just short of its route.
const STUCK: u32 = 40;
const FLIGHT: Tuning = Tuning {
    speed: 20.0,
    damping: 0.85,
    rest: 0.02,
};
const TINT: Tuning = Tuning {
    speed: 14.0,
    damping: 1.0,
    rest: 0.001,
};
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
    /// Whether it is coiled up at its source instead of plugged in.
    pub coiled: bool,
    /// Offset of the target plug while it moves to another socket.
    flight: Spring<Vec2>,
    /// Colour outside of any lane.
    plain: Vec3,
    color: Spring<Vec3>,
    points: [Vec2; POINTS],
    previous: [Vec2; POINTS],
    route: [Vec2; POINTS],
    route_length: f32,
    length: f32,
    ends: Ends,
    /// Shape of the ends that the route was planned for.
    shape: Vec4,
    /// Time not yet simulated.
    pending: f32,
    awake: bool,
    /// Consecutive steps without movement.
    still: u32,
}

impl Cable {
    /// A cable coiled up at its source.
    pub fn new(source: Option<Socket>, from: Vec3, color: usize) -> Self {
        let points = [from.truncate(); POINTS];
        Self {
            source,
            target: source,
            coiled: true,
            flight: Spring::default(),
            plain: COLORS[color % COLORS.len()],
            color: Spring::at(COLORS[color % COLORS.len()]),
            points,
            previous: points,
            route: points,
            route_length: 0.0,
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
            pending: 0.0,
            awake: false,
            still: 0,
        }
    }

    /// Takes on the colour of the lane it is in, over time unless it is new.
    pub fn tint(&mut self, lane: Option<Side>, is_new: bool) {
        self.color.target = lane.map_or(self.plain, lane_color);
        if is_new {
            self.color.snap();
        }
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

    /// Lies at rest between `ends`.
    pub fn lay(&mut self, ends: Ends) {
        self.plan(ends);
        self.settle();
    }

    /// Moves the plug from where it is to the socket at `to`.
    pub fn plug_into(&mut self, target: Option<Socket>, to: Vec3) {
        self.target = target;
        self.coiled = false;
        self.flight.value = self.ends.to.truncate() - to.truncate();
    }

    /// Pulls the plug back to the source, at `from`.
    pub fn coil_up(&mut self, from: Vec3) {
        self.plug_into(self.source, from);
        self.coiled = true;
    }

    /// Applies the plug's flight, which arcs over the board.
    fn fly(&self, mut ends: Ends) -> Ends {
        let offset = self.flight.value;
        ends.to += offset.extend((offset.length() * 0.2).min(25.0));
        ends
    }

    /// Returns whether it is still moving.
    pub fn step(&mut self, ends: Ends, clock: Clock) -> bool {
        let mut flying = clock.advance(&mut self.flight, &FLIGHT);
        flying |= clock.advance(&mut self.color, &TINT);
        let ends = self.fly(ends);
        if ends != self.ends {
            let apart = (ends.shape() - self.shape).abs().max_element();
            if ends.carried && self.ends.carried && apart < REST {
                self.move_by((ends.from - self.ends.from).truncate());
                self.ends = ends;
            } else {
                self.plan(ends);
                self.awake = true;
            }
        }
        if !self.awake {
            return flying;
        }
        if clock.reduced || clock.seconds > LONGEST_FRAME {
            self.settle();
            return flying;
        }
        self.pending += clock.seconds;
        let steps = (self.pending / STEP) as usize;
        self.pending = (self.pending - steps as f32 * STEP).max(0.0);
        let (first, last) = (self.points[0], self.points[POINTS - 1]);
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            self.simulate(
                first.lerp(ends.from.truncate(), t),
                last.lerp(ends.to.truncate(), t),
            );
            let limit = REST * 0.1;
            self.still = if is_close(&self.points, &self.previous, limit) {
                self.still + 1
            } else {
                0
            };
        }
        let arrived = self.still > 0 && is_close(&self.points, &self.route, REST);
        if arrived || self.still > STUCK {
            self.settle();
        }
        flying || self.awake
    }

    fn plan(&mut self, ends: Ends) {
        self.ends = ends;
        self.shape = ends.shape();
        self.route_length = trace(&ends, &mut self.route);
    }

    /// Goes along with the gear at both ends, which is one group.
    fn move_by(&mut self, distance: Vec2) {
        let all = [&mut self.points, &mut self.previous, &mut self.route];
        for point in all.into_iter().flatten() {
            *point += distance;
        }
    }

    fn simulate(&mut self, from: Vec2, to: Vec2) {
        let surplus = (self.length - self.route_length).max(0.0);
        self.length = self.route_length + surplus * (1.0 - REEL * STEP);
        let segment = self.length / (POINTS - 1) as f32;
        let damping = 1.0 - DRAG * STEP;
        let points = self.points.iter_mut().zip(&mut self.previous);
        for ((point, previous), route) in points.zip(&self.route) {
            let velocity = (*point - *previous) * damping;
            *previous = *point;
            *point += velocity + (*route - *point) * (PULL * STEP * STEP);
        }
        for i in 0..POINTS / 2 {
            let to_plug = i as f32 * segment;
            if to_plug >= PLUG {
                break;
            }
            let held = (1.0 - to_plug / PLUG) * (1.0 - to_plug / PLUG);
            for i in [i, POINTS - 1 - i] {
                self.points[i] = self.points[i].lerp(self.route[i], held);
            }
        }
        self.points[0] = from;
        self.points[POINTS - 1] = to;
        // Evening out the offsets from the route avoids kinks, and leaves the
        // bends of the route itself alone.
        let mut offsets = self.points;
        for (offset, route) in offsets.iter_mut().zip(&self.route) {
            *offset -= *route;
        }
        for (point, near) in self.points[1..].iter_mut().zip(offsets.windows(3)) {
            *point += ((near[0] + near[2]) * 0.5 - near[1]) * STIFFNESS;
        }
        for _ in 0..TIGHTENING_PASSES {
            self.tighten(segment);
        }
    }

    /// Shortens overstretched segments, leaving the plugs where they are.
    fn tighten(&mut self, segment: f32) {
        // How much of a segment is too long. Not branching lets the compiler
        // work on several segments at once.
        let excess = |a: Vec2, b: Vec2| {
            let along = b - a;
            along * (1.0 - segment / along.length()).max(0.0)
        };
        // Neighbours share a point, so every other segment goes first.
        for first in [1, 2] {
            for [a, b] in self.points[first..POINTS - 1].as_chunks_mut().0 {
                let half = excess(*a, *b) * 0.5;
                *a += half;
                *b -= half;
            }
        }
        self.points[1] -= excess(self.points[0], self.points[1]);
        self.points[POINTS - 2] += excess(self.points[POINTS - 2], self.points[POINTS - 1]);
    }

    fn settle(&mut self) {
        self.points = self.route;
        self.previous = self.route;
        self.length = self.route_length;
        self.pending = 0.0;
        self.awake = false;
        self.still = 0;
    }

    /// Writes the cable, with its plugs exactly at `ends`.
    pub fn write(&self, ends: Ends, out: &mut scene::Cable) {
        let ends = self.fly(ends);
        let blend = self.pending / STEP;
        let segment = self.length / (POINTS - 1) as f32;
        let low = RADIUS + ends.lift.max(0.0);
        out.radius = RADIUS;
        out.color = self.color.value;
        out.points.clear();
        out.points.extend((0..POINTS).map(|i| {
            // The cable drops to the board within a few centimetres of a plug.
            let hang = |end: f32, points: usize| {
                let distance = points as f32 * segment / 18.0;
                (end - low) * (-distance * distance).exp()
            };
            let height = hang(ends.from.z, i).max(hang(ends.to.z, POINTS - 1 - i));
            self.previous[i]
                .lerp(self.points[i], blend)
                .extend(low + height)
        }));
        out.points[0] = ends.from;
        out.points[POINTS - 1] = ends.to;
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
        None if ends.clear => around(a, b, ends),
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

/// Lets a short lead hang in a round loop. Its sides stand well apart, because
/// the plugs are drawn straight and take up most of the gap.
fn droop(a: Vec2, b: Vec2) -> Path {
    let slack = ((b.x - a.x) / GAP).clamp(0.0, 1.0);
    std::array::from_fn(|i| {
        let t = i as f32 / (4 * BEND_POINTS + 1) as f32;
        let (u, sin) = (2.0 * t - 1.0, (t * std::f32::consts::TAU).sin());
        let arch = 1.0 - u * u;
        let loose = Vec2::new(-BULGE * sin, DROOP * arch * arch.sqrt());
        let point = a.lerp(b, t) + loose * slack;
        Vec2::new(point.x.clamp(a.x.min(b.x), a.x.max(b.x)), point.y)
    })
}

/// Leads a cable between a split and its lane: it changes height next to the box,
/// where nothing is in the way, and runs level along the lane.
fn spread(a: Vec2, b: Vec2, fan: Fan) -> Path {
    const LAST: usize = 4 * BEND_POINTS + 1;
    let across = (b.x - a.x).max(0.0);
    match fan {
        Fan::Out { wraps } => {
            let to = Vec2::new(if wraps { across.min(FORK) } else { b.x - a.x }, b.y - a.y);
            let bend = bend(to, ramp(to.x, FORK, FORK * 2.0));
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
            let (out, back) = (bend(half - a, 1.0), bend(half - b, 1.0));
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
/// plug, the less slack it needs.
fn bend(to: Vec2, free: f32) -> impl Fn(f32) -> Vec2 {
    let across = to.x.signum() * to.x.abs().min(FORK * 1.5);
    let (near, far) = (1.3.lerp(1.0, free), 1.3.lerp(0.6, free));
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
        let into_share = if index == 0 { 1.0 } else { 0.5 };
        let out_share = if index == 3 { 1.0 } else { 0.5 };
        let start = corner[1] + into.clamp_length_max(bend.min(into.length() * into_share));
        let end = corner[1] + out.clamp_length_max(bend.min(out.length() * out_share));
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
    fn neighbours_are_joined_by_a_droop_inside_the_gap() {
        let mut route = [Vec2::ZERO; POINTS];
        let (a, b) = (Vec2::new(100.0, 50.0), Vec2::new(100.0 + GAP, 54.0));
        let length = trace(&ends(a, b, 130.0), &mut route);
        assert_eq!((route[0], route[POINTS - 1]), (a, b));
        assert!(route.iter().all(|p| p.x >= a.x - 0.01 && p.x <= b.x + 0.01));
        let lowest = route.iter().map(|p| p.y).fold(0.0, f32::max);
        assert!((60.0..72.0).contains(&lowest), "{lowest}");
        assert!(length > a.distance(b) * 1.3);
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
    fn swings_after_a_jolt_and_comes_to_rest_on_its_route() {
        let place = |x: f32| ends(Vec2::new(x, 50.0), Vec2::new(x + 40.0, 50.0), 130.0);
        for rate in [30.0, 60.0, 144.0] {
            let clock = Clock {
                seconds: 1.0 / rate,
                reduced: false,
            };
            let mut cable = Cable::new(None, place(0.0).to, 0);
            for _ in 0..(rate as usize * 4) {
                cable.step(place(0.0), clock);
            }
            let (mut frames, mut overshot) = (0, false);
            while cable.step(place(60.0), clock) {
                frames += 1;
                overshot |= cable.points[POINTS / 2].x > cable.route[POINTS / 2].x + 1.0;
                assert!(frames < rate as usize * 4, "never rests at {rate} Hz");
            }
            assert!(overshot, "no swing at {rate} Hz");
            assert!(frames > rate as usize / 5);
            assert_eq!(cable.points, cable.route);
        }
    }
}
