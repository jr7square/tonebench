//! Patch cables: Verlet ropes that settle onto a planned route.
//!
//! The route is where the cable lies at rest. It droops between neighbours and
//! runs through the space between rows when the chain wraps. The rope is pulled
//! towards it, so a swinging cable always ends up somewhere sensible.

use glam::{FloatExt, Vec2, Vec3};
use tonebench_engine::BlockId;

use super::layout::GAP;
use super::spring::{Clock, Spring, Tuning};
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
/// Most passes per step that shorten overstretched segments.
const TIGHTENING_PASSES: usize = 2;
/// Length of cable held straight by the plug.
const PLUG: f32 = 12.0;
/// Size of bends in the route where it has to go round something.
const BEND: f32 = 26.0;
/// Resistance to bending away from the shape of the route.
const STIFFNESS: f32 = 0.45;
/// How far a cable droops between neighbours.
const DROOP: f32 = 16.0;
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
const COLORS: [Vec3; 3] = [
    Vec3::new(0.012, 0.012, 0.014),
    Vec3::new(0.16, 0.018, 0.014),
    Vec3::new(0.02, 0.05, 0.11),
];

/// Where a cable has to go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Ends {
    pub from: Vec3,
    pub to: Vec3,
    /// Height on the board of the free space below the upper end's row.
    pub channel: f32,
    /// Nothing is in the way, however far apart the ends are.
    pub clear: bool,
}

pub(super) struct Cable {
    /// The block whose output it is plugged into, or the guitar.
    pub source: Option<BlockId>,
    /// The block whose input it is plugged into, or the amplifier. A cable
    /// back to its own source is coiled up.
    pub target: Option<BlockId>,
    /// Offset of the target plug while it moves to another socket.
    flight: Spring<Vec2>,
    color: Vec3,
    points: [Vec2; POINTS],
    previous: [Vec2; POINTS],
    route: [Vec2; POINTS],
    route_length: f32,
    length: f32,
    ends: Ends,
    /// Time not yet simulated.
    pending: f32,
    awake: bool,
    /// Consecutive steps without movement.
    still: u32,
}

impl Cable {
    /// A cable coiled up at its source.
    pub fn new(source: Option<BlockId>, from: Vec3, color: usize) -> Self {
        let points = [from.truncate(); POINTS];
        Self {
            source,
            target: source,
            flight: Spring::default(),
            color: COLORS[color % COLORS.len()],
            points,
            previous: points,
            route: points,
            route_length: 0.0,
            length: 0.0,
            ends: Ends {
                from,
                to: from,
                channel: from.y,
                clear: true,
            },
            pending: 0.0,
            awake: false,
            still: 0,
        }
    }

    /// Moves the plug from where it is to the socket at `to`.
    pub fn plug_into(&mut self, target: Option<BlockId>, to: Vec3) {
        self.target = target;
        self.flight.value = self.ends.to.truncate() - to.truncate();
    }

    /// Applies the plug's flight, which arcs over the board.
    fn fly(&self, mut ends: Ends) -> Ends {
        let offset = self.flight.value;
        ends.to += offset.extend((offset.length() * 0.2).min(25.0));
        ends
    }

    /// Returns whether it is still moving.
    pub fn step(&mut self, ends: Ends, clock: Clock) -> bool {
        let flying = clock.advance(&mut self.flight, &FLIGHT);
        let ends = self.fly(ends);
        if ends != self.ends {
            self.ends = ends;
            self.route_length = trace(&ends, &mut self.route);
            self.awake = true;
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

    fn simulate(&mut self, from: Vec2, to: Vec2) {
        let surplus = (self.length - self.route_length).max(0.0);
        self.length = self.route_length + surplus * (1.0 - REEL * STEP);
        let segment = self.length / (POINTS - 1) as f32;
        let damping = 1.0 - DRAG * STEP;
        for (i, point) in self.points.iter_mut().enumerate() {
            let route = self.route[i];
            let velocity = (*point - self.previous[i]) * damping;
            self.previous[i] = *point;
            *point += velocity + (route - *point) * (PULL * STEP * STEP);
            let to_plug = i.min(POINTS - 1 - i) as f32 * segment;
            if to_plug < PLUG {
                let held = 1.0 - to_plug / PLUG;
                *point = point.lerp(route, held * held);
            }
        }
        self.points[0] = from;
        self.points[POINTS - 1] = to;
        // Evening out the offsets from the route avoids kinks, and leaves the
        // bends of the route itself alone.
        let mut before = from - self.route[0];
        let mut offset = self.points[1] - self.route[1];
        for i in 1..POINTS - 1 {
            let after = self.points[i + 1] - self.route[i + 1];
            self.points[i] += ((before + after) * 0.5 - offset) * STIFFNESS;
            (before, offset) = (offset, after);
        }
        for _ in 0..TIGHTENING_PASSES {
            let mut stretched = false;
            for i in 1..POINTS {
                let along = self.points[i] - self.points[i - 1];
                if along.length_squared() <= segment * segment {
                    continue;
                }
                stretched = true;
                let distance = along.length();
                let excess = along * ((distance - segment) / distance);
                match i {
                    1 => self.points[i] -= excess,
                    _ if i == POINTS - 1 => self.points[i - 1] += excess,
                    _ => {
                        self.points[i - 1] += excess * 0.5;
                        self.points[i] -= excess * 0.5;
                    }
                }
            }
            if !stretched {
                break;
            }
        }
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
        out.radius = RADIUS;
        out.color = self.color;
        out.points.clear();
        out.points.extend((0..POINTS).map(|i| {
            // The cable drops to the board within a few centimetres of a plug.
            let hang = |end: f32, points: usize| {
                let distance = points as f32 * segment / 18.0;
                (end - RADIUS) * (-distance * distance).exp()
            };
            let height = hang(ends.from.z, i).max(hang(ends.to.z, POINTS - 1 - i));
            self.previous[i]
                .lerp(self.points[i], blend)
                .extend(RADIUS + height)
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

/// Plans the resting shape as evenly spaced points and returns its length.
fn trace(ends: &Ends, route: &mut [Vec2; POINTS]) -> f32 {
    const BEND_POINTS: usize = 8;
    let (a, b) = (ends.from.truncate(), ends.to.truncate());
    let across = b.x - a.x;
    let detour = if ends.clear {
        0.0
    } else {
        (1.0 - ramp(across, -10.0, 8.0)).max(ramp(across, GAP * 2.0, GAP * 3.5))
    };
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

    let mut path = [a; 4 * BEND_POINTS + 2];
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

#[cfg(test)]
mod tests {
    use super::*;

    fn ends(from: Vec2, to: Vec2, channel: f32) -> Ends {
        Ends {
            from: from.extend(16.0),
            to: to.extend(16.0),
            channel,
            clear: false,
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
