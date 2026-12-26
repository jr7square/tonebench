//! Splits and their lanes.

use std::collections::BTreeMap;

use super::*;
use crate::motion::layout::arrange;

const FRONT_SIZE: Vec2 = Vec2::new(46.0, 100.0);
const MERGE_SIZE: Vec2 = Vec2::new(66.0, 100.0);
const MERGE_KNOB: Vec2 = Vec2::new(-14.0, -30.0);
const MERGE_SWITCH: Vec2 = Vec2::new(0.0, 32.0);
const MERGE_TOGGLE: Vec2 = Vec2::new(-14.0, 0.0);
const MERGE_BODY: Vec2 = Vec2::new(28.0, 44.0);

/// Two outputs and no controls.
static FRONT: LazyLock<Face> = LazyLock::new(|| {
    let mut face = make_face(FRONT_SIZE);
    face.parts = vec![
        jack(23.0, 14.0, true),
        jack(-23.0, 0.0, false),
        jack(23.0, -14.0, true),
    ];
    face
});
/// Two inputs, and the controls of the split.
static MERGE: LazyLock<Face> = LazyLock::new(|| {
    let mut face = make_face(MERGE_SIZE);
    let part = |center, kind| Part { center, kind };
    let knob = |param| PartKind::Knob {
        param,
        radius: 7.0,
        style: KnobStyle::Fluted,
    };
    face.parts = vec![
        jack(33.0, 0.0, true),
        jack(-33.0, -14.0, false),
        jack(-33.0, 14.0, false),
        part(MERGE_SWITCH, PartKind::Footswitch { radius: 6.0 }),
        part(MERGE_KNOB, knob(0)),
        part(MERGE_KNOB * Vec2::new(-1.0, 1.0), knob(1)),
        part(
            MERGE_TOGGLE,
            PartKind::Toggle {
                param: 2,
                radius: 6.0,
            },
        ),
    ];
    face
});

fn jack(x: f32, y: f32, output: bool) -> Part {
    Part {
        center: Vec2::new(x, y),
        kind: PartKind::Jack { output },
    }
}

fn split(id: BlockId) -> BlockView {
    BlockView {
        merge: Some(&MERGE),
        knobs: vec![0.5, 0.25, 0.0],
        defaults: vec![0.5, 0.5, 0.0],
        ..block(id, &FRONT)
    }
}

/// Builds a chain from a picture such as `.[.|..].`, where a dot is a pedal and
/// `w` a wide one.
fn chain(picture: &str) -> Vec<BlockView> {
    let count = picture.chars().filter(|c| ".w[".contains(*c)).count();
    let mut ids = ids(count).into_iter();
    let mut lanes = vec![Lane::Main];
    let mut blocks = Vec::new();
    for symbol in picture.chars() {
        let lane = *lanes.last().unwrap();
        let mut add = |view: fn(BlockId) -> BlockView| {
            let id = ids.next().unwrap();
            blocks.push(BlockView { lane, ..view(id) });
            id
        };
        match (symbol, lane) {
            ('.', _) => {
                add(|id| block(id, &NARROW));
            }
            ('w', _) => {
                add(|id| block(id, &WIDE));
            }
            ('[', _) => {
                let id = add(split);
                lanes.push(Lane::Branch(id, Side::A));
            }
            ('|', Lane::Branch(id, _)) => *lanes.last_mut().unwrap() = Lane::Branch(id, Side::B),
            (']', _) => {
                lanes.pop();
            }
            other => panic!("{other:?}"),
        }
    }
    blocks
}

/// The picture of a chain, written without using the board's own code.
fn picture(blocks: &[BlockView]) -> String {
    fn draw(blocks: &[BlockView], lane: Lane, out: &mut String) {
        for view in blocks.iter().filter(|view| view.lane == lane) {
            if view.merge.is_some() {
                out.push('[');
                draw(blocks, Lane::Branch(view.id, Side::A), out);
                out.push('|');
                draw(blocks, Lane::Branch(view.id, Side::B), out);
                out.push(']');
            } else {
                let wide = std::ptr::eq(view.face, &raw const *WIDE);
                out.push(if wide { 'w' } else { '.' });
            }
        }
    }
    let mut out = String::new();
    draw(blocks, Lane::Main, &mut out);
    out
}

fn is_inside(blocks: &[BlockView], mut lane: Lane, split: BlockId) -> bool {
    while let Lane::Branch(id, _) = lane {
        if id == split {
            return true;
        }
        let parent = blocks.iter().find(|view| view.id == id);
        lane = parent.map_or(Lane::Main, |view| view.lane);
    }
    false
}

/// Removes a block with everything in its lanes, like the engine.
pub(super) fn take(blocks: &mut Vec<BlockView>, id: BlockId) -> Vec<BlockView> {
    let all = std::mem::take(blocks);
    let (taken, left) = (all.iter().cloned())
        .partition(|view: &BlockView| view.id == id || is_inside(&all, view.lane, id));
    *blocks = left;
    taken
}

/// Adds blocks at a place, like the engine. Panics if there is no such lane.
pub(super) fn put(blocks: &mut Vec<BlockView>, mut moved: Vec<BlockView>, to: Place) {
    moved[0].lane = to.lane;
    let all = blocks.as_slice();
    let siblings = |lane| (0..all.len()).filter(move |i| all[*i].lane == lane);
    let sibling = siblings(to.lane).nth(to.index);
    let at = sibling.unwrap_or_else(|| match to.lane {
        Lane::Main => all.len(),
        Lane::Branch(id, side) => {
            let split = all.iter().position(|view| view.id == id).unwrap();
            let after = |i: &usize| !is_inside(all, all[*i].lane, id);
            let end = (split + 1..all.len()).find(after);
            let end = end.unwrap_or(all.len());
            let next = siblings(Lane::Branch(id, Side::B)).next();
            next.filter(|_| side == Side::A).unwrap_or(end)
        }
    });
    blocks.splice(at..at, moved);
}

fn rig(picture: &str, width: f32, rate: f32) -> Rig {
    let mut rig = Rig::new(0, 1, rate);
    rig.blocks = chain(picture);
    rig.board.set_width(width);
    rig.board.sync(&rig.blocks);
    rig.settle();
    rig
}

impl Rig {
    fn pedal(&self, id: BlockId, merge: bool) -> &Pedal {
        &self.board.pedals[self.board.index(Key { id, merge }).unwrap()]
    }

    fn merge(&self, index: usize) -> Vec2 {
        self.pedal(self.id(index), true).center.value
    }

    fn find(&self, id: BlockId) -> usize {
        self.blocks.iter().position(|view| view.id == id).unwrap()
    }

    fn landing(&self) -> Place {
        let Some(Gesture::Carry { index, .. }) = self.board.gesture else {
            panic!("not carrying");
        };
        line::place(&self.board.shown, index)
    }
}

/// Where everything is, by block and box.
fn positions(rig: &Rig) -> Vec<(BlockId, bool, Vec2)> {
    let pedals = rig.board.pedals.iter();
    pedals
        .map(|p| (p.view.id, p.merge, p.center.value))
        .collect()
}

fn assert_nothing_overlaps(rig: &Rig) {
    let pedals = &rig.board.pedals;
    for (i, a) in pedals.iter().enumerate() {
        for b in &pedals[..i] {
            let apart = (a.center.value - b.center.value).abs();
            let reach = (a.view.face.size + b.view.face.size) / 2.0 + 20.0;
            assert!(apart.x >= reach.x || apart.y >= reach.y, "{apart}");
        }
    }
}

const PICTURES: [&str; 9] = [
    "[|]",
    ".[.|.].",
    ".[..|].",
    ".[|w...]w",
    "[[|.]|[.|]]",
    ".[.[.|w]|..].",
    "[.[.[.|.].|.].|.]",
    "..[...|.....]...[.|.]..",
    "[.....|[..|......].]",
];

#[test]
fn lanes_lie_parallel_between_the_boxes() {
    let rig = rig(".[..|w].", 2000.0, 60.0);
    let (front, merge) = (rig.center(1), rig.merge(1));
    let (a, b) = ([rig.center(2), rig.center(3)], rig.center(4));
    assert_eq!(front.y, merge.y);
    // Pedals have their sockets 30 mm above the centre, the boxes halfway.
    let jacks = -30.0;
    assert_eq!(front.y, rig.center(0).y + jacks);
    assert_eq!(a[0].y, a[1].y);
    // Lane A is above and lane B below, equally far and centred.
    assert!(a[0].y + 118.0 < b.y);
    assert_close(a[0].midpoint(a[1]).with_y(0.0), b.with_y(0.0), 0.01);
    assert!(((a[0].y + b.y) / 2.0 + jacks - front.y).abs() < 0.01);
    assert!(front.x < a[0].x && a[1].x < merge.x && merge.x < rig.center(5).x);
}

#[test]
fn no_split_is_broken_and_nothing_overlaps_at_any_width() {
    for picture in PICTURES {
        for width in [300.0, 700.0, 1100.0, 1800.0, 4000.0] {
            let rig = rig(picture, width, 60.0);
            assert_nothing_overlaps(&rig);
            for (index, view) in rig.blocks.iter().enumerate() {
                if view.merge.is_none() {
                    continue;
                }
                let (front, merge) = (rig.center(index), rig.merge(index));
                assert_eq!(front.y, merge.y, "{picture} at {width}");
                let boxes = |side| {
                    let lane = Lane::Branch(view.id, side);
                    let inside = (rig.board.pedals.iter()).filter(move |p| p.view.lane == lane);
                    inside.map(|p| p.center.value)
                };
                assert!(boxes(Side::A).all(|p| p.y < front.y));
                assert!(boxes(Side::B).all(|p| p.y > front.y));
                let mut all = boxes(Side::A).chain(boxes(Side::B));
                assert!(all.all(|p| p.x > front.x && p.x < merge.x));
            }
        }
    }
}

#[test]
fn a_split_moves_to_the_next_row_before_its_lanes_wrap() {
    let mut rig = rig("..[..|.]", 700.0, 60.0);
    assert!(rig.center(2).y > rig.center(0).y + 118.0);
    assert_eq!(rig.center(3).y, rig.center(4).y);
    assert!(rig.board.size().x <= 700.0);
    // Too wide for any row, lane A wraps. Lane B stays in one row.
    rig.board.set_width(480.0);
    rig.settle();
    assert!(rig.center(4).y > rig.center(3).y + 118.0);
    assert!(rig.center(5).y > rig.center(4).y + 118.0);
    assert!(rig.board.size().x <= 480.0);
}

#[test]
fn cables_follow_the_signal() {
    let rig = rig(".[.[|.].|].", 1500.0, 60.0);
    let id = |index: usize| rig.id(index);
    let joined: Vec<_> = (rig.board.cables.iter())
        .map(|cable| {
            let name = |socket: Option<Socket>| {
                socket.map(|s| (rig.find(s.id), s.side.map(|side| side == Side::B)))
            };
            (name(cable.source), name(cable.target))
        })
        .collect();
    let (a, b) = (Some(false), Some(true));
    for wire in [
        (None, Some((0, None))),
        (Some((0, None)), Some((1, None))),
        (Some((1, a)), Some((2, None))),
        (Some((2, None)), Some((3, None))),
        (Some((3, a)), Some((3, a))),
        (Some((3, b)), Some((4, None))),
        (Some((4, None)), Some((3, b))),
        (Some((3, None)), Some((5, None))),
        (Some((5, None)), Some((1, a))),
        (Some((1, b)), Some((1, b))),
        (Some((1, None)), Some((6, None))),
        (Some((6, None)), None),
    ] {
        assert!(joined.contains(&wire), "{wire:?}");
    }
    assert_eq!(joined.len(), 12);

    // The upper socket is lane A, whatever the order of the parts.
    let scene = rig.scene();
    let ends = |source: Socket| {
        let mut cables = rig.board.cables.iter();
        let index = cables.position(|cable| cable.source == Some(source));
        let points = &scene.cables[index.unwrap()].points;
        [points[0], points[points.len() - 1]].map(|p| p.truncate())
    };
    for (side, y) in [(Side::A, -14.0), (Side::B, 14.0)] {
        let [from, to] = ends(Socket {
            id: id(3),
            side: Some(side),
        });
        assert_eq!(from, rig.center(3) + Vec2::new(23.0, y));
        if side == Side::A {
            assert_eq!(to, rig.merge(3) + Vec2::new(-33.0, y));
        }
    }
}

fn cross(a: [Vec2; 2], b: [Vec2; 2]) -> bool {
    let side = |line: [Vec2; 2], p: Vec2| (line[1] - line[0]).perp_dot(p - line[0]) > 0.0;
    side(a, b[0]) != side(a, b[1]) && side(b, a[0]) != side(b, a[1])
}

#[test]
fn resting_cables_neither_cross_nor_run_under_pedals() {
    for picture in PICTURES {
        for width in [700.0, 1100.0, 1800.0, 4000.0] {
            let rig = rig(picture, width, 60.0);
            let scene = rig.scene();
            // The leads leave the board wherever there is room.
            let cables: Vec<_> = (rig.board.cables.iter().zip(&scene.cables))
                .filter(|(cable, _)| cable.source.is_some() && cable.target.is_some())
                .map(|(_, drawn)| {
                    let points = drawn.points.iter().map(|p| p.truncate());
                    points.collect::<Vec<_>>()
                })
                .collect();
            for (index, cable) in cables.iter().enumerate() {
                for item in &scene.items {
                    let half = item.face.size / 2.0 - 2.0;
                    let covered = |p: &&Vec2| (**p - item.pose.center).abs().cmplt(half).all();
                    let hidden = cable.iter().find(covered);
                    assert_eq!(hidden, None, "{picture} at {width}");
                }
                for other in &cables[..index] {
                    for a in cable.windows(2) {
                        let mut others = other.windows(2);
                        let crossing = others.any(|b| cross([a[0], a[1]], [b[0], b[1]]));
                        assert!(!crossing, "{picture} at {width}: {}", a[0]);
                    }
                }
            }
        }
    }
}

/// Everything that can be dragged can be dropped everywhere, and lands where the
/// gap was.
#[test]
fn every_place_can_be_reached_by_dragging() {
    for picture in [".[.|[|.]].", "[..|]w[|]"] {
        let start = rig(picture, 1700.0, 60.0);
        for index in 0..start.blocks.len() {
            let id = start.id(index);
            let mut left = start.blocks.clone();
            let moved = take(&mut left, id);
            let mut lanes = vec![Lane::Main];
            for view in left.iter().filter(|view| view.merge.is_some()) {
                lanes.extend([Side::A, Side::B].map(|side| Lane::Branch(view.id, side)));
            }
            for lane in lanes {
                let count = left.iter().filter(|view| view.lane == lane).count();
                for place in (0..=count).map(|index| Place { lane, index }) {
                    let mut wanted = left.clone();
                    put(&mut wanted, moved.clone(), place);
                    let mut goal = rig(".", 1700.0, 60.0);
                    goal.blocks.clone_from(&wanted);
                    goal.board.sync(&wanted);
                    goal.settle();

                    let mut rig = rig(picture, 1700.0, 60.0);
                    // The same identifiers in every rig.
                    rig.blocks.clone_from(&start.blocks);
                    rig.board.sync(&rig.blocks);
                    rig.settle();
                    let grab = Vec2::new(15.0, 44.0);
                    rig.press(rig.center(index) + grab);
                    rig.glide(rig.pointer + Vec2::new(0.0, 30.0), 0.1);
                    rig.glide(goal.center(goal.find(id)) + grab, 0.2);
                    assert_eq!(rig.landing(), place, "{picture}");
                    let marked = rig.board.landing().unwrap().center;
                    rig.input(Input::Released);
                    rig.settle();
                    let order: Vec<_> = wanted.iter().map(|view| view.id).collect();
                    assert_eq!(rig.order(), order);
                    assert_eq!(positions(&rig), positions(&goal));
                    assert_eq!(rig.center(rig.find(id)), marked);
                }
            }
        }
    }
}

#[test]
fn dragging_through_lanes_ends_the_same_at_every_frame_rate() {
    let results = RATES.map(|rate| {
        let mut rig = rig(".[..|[|.]].", 1400.0, rate);
        let (moved, nested) = (rig.id(0), rig.id(4));
        let grab = rig.center(0) + BODY;
        rig.press(grab);
        rig.glide(rig.center(2) + BODY, 0.3);
        rig.glide(rig.center(4) + Vec2::new(90.0, -70.0), 0.4);
        rig.settle();
        let lane = Lane::Branch(nested, Side::A);
        assert_eq!(rig.landing(), Place { lane, index: 0 });
        assert_eq!(rig.take_log(), [], "nothing is sent while hovering");
        rig.input(Input::Released);
        let to = Place { lane, index: 0 };
        assert_eq!(
            rig.take_log(),
            [Intent::Move { id: moved, to }, Intent::GestureEnded]
        );
        rig.settle();
        let cables: Vec<_> = rig.scene().cables.into_iter().map(|c| c.points).collect();
        (positions(&rig), cables)
    });
    assert_eq!(results[0], results[1]);
    assert_eq!(results[0], results[2]);
}

#[test]
fn a_split_moves_as_one_with_everything_in_it() {
    for merge in [false, true] {
        let mut rig = rig(".[.[.|]|..]..", 2200.0, 60.0);
        let id = rig.id(1);
        let group: Vec<_> = positions(&rig).into_iter().skip(1).take(8).collect();
        let start = rig.pedal(id, merge).center.value + MERGE_BODY * Vec2::new(0.5, 1.0);
        rig.press(start);
        for step in 1..=60 {
            let by = Vec2::new(12.0, 1.5) * step as f32;
            rig.input(Input::Moved(Some(start + by)));
            if step % 2 == 0 {
                rig.frame();
            }
            for (id, merge, home) in &group {
                let pedal = rig.pedal(*id, *merge);
                assert_close(pedal.center.value, *home + by, 0.01);
            }
            let hover = rig.board.hover().unwrap();
            assert_eq!((hover.id, hover.merge, hover.part), (id, merge, None));
        }
        // The cables between them come along as well.
        rig.run(0.5);
        for (cable, drawn) in rig.board.cables.iter().zip(rig.scene().cables) {
            if cable.source.is_some_and(|s| s.id == id && s.side.is_some()) {
                assert!(drawn.points.iter().all(|p| p.z > 10.0));
            }
        }
        rig.input(Input::Released);
        assert_eq!(picture(&rig.blocks), "...[.[.|]|..]");
        assert_eq!(rig.log[0], Intent::Move { id, to: 3.into() });
        rig.settle();
        assert_nothing_overlaps(&rig);
    }
}

#[test]
fn cancelling_brings_a_whole_split_home() {
    let mut rig = rig(".[.|.].", 1200.0, 60.0);
    let before = positions(&rig);
    let start = rig.merge(1) + MERGE_BODY;
    rig.press(start);
    rig.glide(start + Vec2::new(-300.0, 200.0), 0.2);
    rig.input(Input::Cancel);
    rig.input(Input::Released);
    rig.settle();
    assert_eq!((positions(&rig), rig.take_log()), (before, vec![]));
}

#[test]
fn the_gap_does_not_flicker_between_lanes() {
    let mut rig = rig(".[.|]..", 1500.0, 144.0);
    let start = rig.center(0) + BODY;
    rig.press(start);
    rig.glide(rig.center(2) + BODY, 0.3);
    let [upper, lower] = [Side::A, Side::B].map(|side| Lane::Branch(rig.id(1), side));
    assert_eq!(rig.landing().lane, upper);
    let mut y = 0.0;
    while rig.landing().lane != lower {
        y += 0.5;
        rig.input(Input::Moved(Some(rig.pointer + Vec2::new(0.0, y))));
        assert!(y < 200.0);
    }
    let edge = rig.pointer + Vec2::new(0.0, y);
    let landing = rig.landing();
    for i in 0..500 {
        let tremble = 1.2 * (i as f32 * 1.7).sin();
        rig.input(Input::Moved(Some(edge + Vec2::splat(tremble))));
        rig.frame();
        assert_eq!(rig.landing(), landing);
    }
}

/// All of the space between the boxes at the height of an empty lane counts.
#[test]
fn an_empty_lane_is_easy_to_hit() {
    let probe = rig("[|]..", 900.0, 60.0);
    let (front, merge) = (probe.center(0), probe.merge(0));
    let lanes = probe.pedal(probe.id(0), false).lanes;
    for (side, lane) in [(Side::A, lanes[0]), (Side::B, lanes[1])] {
        for x in [front.x + 60.0, front.midpoint(merge).x, merge.x - 60.0] {
            for y in [-50.0, 0.0, 50.0] {
                let mut rig = rig("[|]..", 900.0, 60.0);
                let start = rig.center(2) + BODY;
                rig.press(start);
                let target = Vec2::new(x, front.y + lane + 25.0 + y);
                rig.glide(target + BODY, 0.3);
                let split = Lane::Branch(rig.id(0), side);
                assert_eq!(rig.landing().lane, split, "{x} {y}");
                // Aiming at it does not make it run away.
                rig.run(0.5);
                assert_close(rig.center(0), front, 12.0);
            }
        }
    }
}

#[test]
fn cables_take_on_the_colour_of_their_lane() {
    use crate::gear::lane_color;
    let mut rig = rig(".[.|[.|]]", 1800.0, 60.0);
    let colors = |rig: &Rig| -> Vec<_> {
        let cables = rig.board.cables.iter().zip(rig.scene().cables);
        cables
            .filter_map(|(cable, drawn)| {
                Some((rig.find(cable.source?.id), cable.source?.side, drawn.color))
            })
            .collect()
    };
    let color = |rig: &Rig, index, side| {
        let all = colors(rig);
        all.iter().find(|c| (c.0, c.1) == (index, side)).unwrap().2
    };
    let (a, b) = (lane_color(Side::A), lane_color(Side::B));
    for (index, side, wanted) in [
        (1, Some(Side::A), a),
        (1, Some(Side::B), b),
        (2, None, a),
        // The merge box of the inner split is in lane B of the outer one.
        (3, None, b),
        (4, None, a),
    ] {
        assert_eq!(color(&rig, index, side), wanted, "{index} {side:?}");
    }
    let plain = color(&rig, 1, None);
    assert!(plain != a && plain != b);

    // A pedal that leaves its lane keeps its cable, whose colour changes slowly.
    let id = rig.id(2);
    let mut left = rig.blocks.clone();
    let moved = take(&mut left, id);
    put(&mut left, moved, 0.into());
    rig.blocks = left;
    rig.board.sync(&rig.blocks);
    assert_eq!(color(&rig, 0, None), a);
    rig.run(0.1);
    let now = color(&rig, 0, None);
    assert!(now.distance(a) > 0.01);
    rig.settle();
    assert!(![a, b, now].contains(&color(&rig, 0, None)));
}

/// Wrapping existing pedals in a split and taking it away again never makes
/// anything jump.
#[test]
fn a_split_appears_around_pedals_and_dissolves_smoothly() {
    let mut rig = rig("....", 1500.0, 60.0);
    let series = rig.blocks.clone();
    let new = ids(5)[4];
    let mut wrapped = series.clone();
    let mut around = split(new);
    around.lane = Lane::Main;
    wrapped.insert(1, around);
    wrapped[2].lane = Lane::Branch(new, Side::A);
    wrapped[3].lane = Lane::Branch(new, Side::B);
    assert_eq!(picture(&wrapped), ".[.|.].");
    for next in [wrapped, series] {
        let before: BTreeMap<_, _> = (rig.blocks.iter().enumerate())
            .map(|(index, view)| (format!("{:?}", view.id), rig.center(index)))
            .collect();
        rig.blocks = next;
        rig.board.sync(&rig.blocks);
        let mut last = before;
        let mut farthest = 0.0_f32;
        let mut frame = 0;
        loop {
            for (index, view) in rig.blocks.iter().enumerate() {
                let now = rig.center(index);
                if let Some(old) = last.insert(format!("{:?}", view.id), now) {
                    farthest = farthest.max(old.distance(now));
                    assert!(frame > 0 || old == now, "jumped");
                }
            }
            if !rig.frame() {
                break;
            }
            frame += 1;
            assert!(frame < 300);
        }
        assert!((5.0..60.0).contains(&farthest), "{farthest}");
        assert_nothing_overlaps(&rig);
        let sockets = rig.board.line.len() + 1;
        assert_eq!(rig.board.cables.len(), sockets);
    }
}

#[test]
fn both_boxes_report_the_split_and_their_own_parts() {
    let mut rig = rig(".[.|]", 1000.0, 60.0);
    let id = rig.id(1);
    let merge = rig.merge(1);
    rig.input(Input::Moved(Some(rig.center(1))));
    let hover = |part, active, merge| {
        Some(Hover {
            id,
            part,
            active,
            merge,
        })
    };
    assert_eq!(rig.board.hover(), hover(None, false, false));

    rig.input(Input::Moved(Some(merge + MERGE_KNOB)));
    assert_eq!(rig.board.hover(), hover(Some(4), false, true));
    let marks = |rig: &Rig| -> Vec<_> {
        let items = rig.scene().items.into_iter();
        items
            .map(|item| (item.face.size, item.highlighted))
            .collect()
    };
    assert!(marks(&rig).contains(&(MERGE_SIZE, Some(4))));
    assert!(marks(&rig).contains(&(FRONT_SIZE, None)));

    // The knob, focus and switch are on the box that has them.
    rig.press(merge + MERGE_KNOB);
    rig.glide(merge + MERGE_KNOB - Vec2::new(0.0, 12.0 + TURN_SLOP), 0.1);
    rig.input(Input::Released);
    assert!((rig.blocks[1].knobs[0] - 0.7).abs() < 1e-4);
    rig.settle();
    assert!((rig.pedal(id, true).knobs[0].value - 0.7).abs() < 1e-3);

    rig.take_log();
    rig.press(merge + MERGE_SWITCH);
    rig.input(Input::Released);
    let bypassed = Intent::SetBypassed { id, bypassed: true };
    assert_eq!(rig.take_log(), [bypassed, Intent::GestureEnded]);
    rig.press(merge + MERGE_BODY);
    rig.input(Input::Released);
    assert_eq!(rig.take_log(), [Intent::Select(Some(id))]);

    rig.input(Input::Moved(None));
    rig.board.focus_knob(Some((id, 1)));
    assert!(marks(&rig).contains(&(MERGE_SIZE, Some(5))));
    assert!(marks(&rig).contains(&(FRONT_SIZE, None)));
    let (center, radius) = rig.board.knob_placement(id, 0).unwrap();
    assert_eq!(
        (center, radius.to_bits()),
        (merge + MERGE_KNOB, 7.0_f32.to_bits())
    );
    let front = rig.board.placement(id, false).unwrap();
    assert_eq!((front.center, front.face.size), (rig.center(1), FRONT_SIZE));
    assert_eq!(rig.board.placement(id, true).unwrap().center, merge);
    assert!(rig.board.placement(rig.id(0), true).is_none());
}

#[test]
fn a_toggle_flips_on_press_and_does_not_turn() {
    for rate in RATES {
        let mut rig = rig("[|]", 1000.0, rate);
        let id = rig.id(0);
        let at = rig.merge(0) + MERGE_TOGGLE;
        let set = |travel| Intent::SetKnob {
            id,
            param: 2,
            travel,
        };
        rig.press(at);
        assert_eq!(rig.take_log(), [set(1.0), Intent::GestureEnded]);
        // The lever moves quickly, but it does move.
        rig.frame();
        let lever = rig.pedal(id, true).knobs[2].value;
        assert!(lever > 0.0 && lever < 1.0, "{lever}");
        // Dragging on neither turns it nor picks up the box.
        rig.glide(at + Vec2::new(5.0, 60.0), 0.2);
        rig.input(Input::Released);
        assert_eq!(rig.take_log(), []);
        assert_eq!(rig.merge(0) + MERGE_TOGGLE, at);

        rig.press(at);
        rig.input(Input::Released);
        assert_eq!(rig.take_log(), [set(0.0), Intent::GestureEnded]);
        // A double-click flips it once.
        rig.press(at);
        rig.input(Input::Released);
        rig.input(Input::DoubleClicked(at));
        rig.input(Input::Released);
        assert_eq!(rig.take_log(), [set(1.0), Intent::GestureEnded]);
        assert_eq!(rig.blocks[0].knobs[2].to_bits(), 1.0_f32.to_bits());
    }
}

#[test]
fn the_wheel_switches_a_toggle_on_and_off() {
    let mut rig = rig("[|]", 1000.0, 60.0);
    let id = rig.id(0);
    rig.input(Input::Moved(Some(rig.merge(0) + MERGE_TOGGLE)));
    let hover = rig.board.hover().unwrap();
    assert_eq!((hover.part, hover.merge), (Some(6), true));
    for (notches, travel) in [(1.0, 1.0), (-0.3, 0.0)] {
        for _ in 0..3 {
            rig.input(Input::Scrolled(notches));
        }
        rig.settle();
        let set = Intent::SetKnob {
            id,
            param: 2,
            travel,
        };
        assert_eq!(rig.take_log(), [set, Intent::GestureEnded]);
    }
    rig.input(Input::Moved(None));
    rig.board.focus_knob(Some((id, 2)));
    let items = rig.scene().items;
    assert!(items.iter().any(|item| item.highlighted == Some(6)));
}

#[test]
fn a_new_split_is_carried_in_with_both_boxes() {
    let results = RATES.map(|rate| {
        let mut rig = rig(".[.|].", 1700.0, rate);
        let new = ids(9)[8];
        rig.next = Some(split(new));
        let from = Vec2::new(-20.0, 200.0);
        rig.board.carry_split(&FRONT, &MERGE, from);
        rig.pointer = from;
        let outer = Lane::Branch(rig.id(1), Side::B);
        let lane = rig.pedal(rig.id(1), false).lanes[1];
        rig.glide(rig.center(1) + Vec2::new(150.0, lane), 0.4);
        // Joined, and held in the middle.
        assert_eq!(rig.board.guest.as_ref().unwrap().pedals.len(), 2);
        let ghosts: Vec<_> = (rig.scene().items.iter())
            .filter(|item| item.pose.lift > 10.0)
            .map(|item| item.pose.center)
            .collect();
        assert_close(ghosts[0].midpoint(ghosts[1]), rig.pointer, 0.01);
        let is_seen = |cable: &&scene::Cable| !cable.points.is_empty();
        rig.settle();
        // The new split has two of its own, and one is unplugged to make way.
        let cables = rig.scene().cables;
        let seen = cables.iter().filter(is_seen).count();
        assert_eq!(seen, rig.board.line.len() + 2);
        rig.settle();
        let mut before = rig.scene();
        before.items.retain(|item| item.pose.opacity > 0.9);
        rig.input(Input::Released);
        assert!(rig.board.guest.is_none(), "not adopted");
        assert_eq!(picture(&rig.blocks), ".[.|[|]].");
        assert_eq!(rig.blocks[3].lane, outer);
        let poses = |scene: &Scene| {
            let items = scene.items.iter();
            let mut all: Vec<_> = items.map(|i| i.pose.center.to_array()).collect();
            all.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
            all
        };
        assert_eq!(poses(&rig.scene()), poses(&before));
        rig.settle();
        positions(&rig)
    });
    assert_eq!(results[0], results[1]);
    assert_eq!(results[0], results[2]);
}

#[test]
fn a_new_split_off_the_board_leaves_no_trace() {
    let mut rig = rig("..", 1200.0, 60.0);
    let before = positions(&rig);
    rig.board.carry_split(&FRONT, &MERGE, before[1].2);
    rig.run(0.2);
    rig.input(Input::Moved(None));
    rig.settle();
    assert_eq!((rig.scene().items.len(), rig.scene().cables.len()), (2, 3));
    rig.input(Input::Moved(Some(before[0].2)));
    rig.frame();
    assert_eq!((rig.scene().items.len(), rig.scene().cables.len()), (6, 5));
    rig.input(Input::Cancel);
    rig.settle();
    assert_eq!((rig.scene().items.len(), rig.scene().cables.len()), (2, 3));
    assert_eq!(positions(&rig), before);
}

#[test]
fn layout_ignores_lanes_that_do_not_exist() {
    let mut blocks = chain(".[.|.].");
    let stranger = ids(20)[19];
    blocks[0].lane = Lane::Branch(stranger, Side::A);
    blocks[2].lane = Lane::Branch(blocks[0].id, Side::B);
    // Lane A after lane B.
    blocks[4].lane = Lane::Branch(blocks[1].id, Side::A);
    let line: Vec<_> = line_up(&blocks)
        .into_iter()
        .map(|(token, _)| token)
        .collect();
    let mut slots = Vec::new();
    let size = arrange(&line, None, 500.0, &mut slots).size;
    assert!(size.is_finite() && slots.len() == line.len());
    let opened = line.iter().filter(|token| token.kind == Kind::Open).count();
    let closed = line
        .iter()
        .filter(|token| token.kind == Kind::Close)
        .count();
    assert_eq!((opened, closed), (1, 1));
}

#[test]
fn random_play_with_nested_splits_never_breaks_the_board() {
    let pool = ids(24);
    for seed in 1..=60 {
        let mut dice = Dice(seed * 6007);
        let mut rig = Rig::new(0, 4, RATES[seed as usize % 3]);
        for _ in 0..600 {
            let pedals = &rig.board.pedals;
            let aimed = if pedals.is_empty() {
                Vec2::new(200.0, 80.0)
            } else {
                let spots = [KNOB, SWITCH, BODY, MERGE_KNOB, MERGE_SWITCH, MERGE_TOGGLE];
                pedals[dice.roll(pedals.len())].center.value + spots[dice.roll(6)]
            };
            let point = Vec2::new(dice.unit(), dice.unit()) * (rig.board.size() + 60.0) - 30.0;
            let unused = pool.iter().find(|id| !rig.order().contains(id)).copied();
            let unused = unused.filter(|_| rig.blocks.len() < 16);
            let count = rig.blocks.len();
            match dice.roll(16) {
                0..=3 => rig.input(Input::Moved(Some(aimed))),
                4 => rig.input(Input::Moved(Some(point))),
                5 => rig.input(Input::Moved(None)),
                6..=8 => rig.input(Input::Pressed(aimed)),
                9..=10 => rig.input(Input::Released),
                11 => rig.input(match dice.roll(3) {
                    0 => Input::Cancel,
                    1 => Input::Scrolled(1.0),
                    _ => Input::DoubleClicked(aimed),
                }),
                12 => rig.board.set_width(dice.unit() * 1500.0),
                13 => {
                    match (dice.roll(4), unused) {
                        (0, _) if count > 0 => {
                            take(&mut rig.blocks, pool[dice.roll(pool.len())]);
                        }
                        // Dissolving a split keeps its gear, in series.
                        (1, _) if count > 0 => {
                            let index = dice.roll(count);
                            let gone = rig.blocks[index].clone();
                            if gone.merge.is_some() {
                                rig.blocks.remove(index);
                                for view in &mut rig.blocks {
                                    if matches!(view.lane, Lane::Branch(id, _) if id == gone.id) {
                                        view.lane = gone.lane;
                                    }
                                }
                            }
                        }
                        (_, Some(id)) => {
                            let lane = match count {
                                0 => Lane::Main,
                                _ => {
                                    let view = &rig.blocks[dice.roll(count)];
                                    let sides = [Side::A, Side::B];
                                    let inside = Lane::Branch(view.id, sides[dice.roll(2)]);
                                    view.merge.map_or(view.lane, |_| inside)
                                }
                            };
                            let index = dice.roll(4);
                            let new = [split(id), block(id, &NARROW), block(id, &WIDE)];
                            let new = new[dice.roll(3)].clone();
                            put(&mut rig.blocks, vec![new], Place { lane, index });
                        }
                        _ => {}
                    }
                    rig.board.sync(&rig.blocks);
                    // Changes for blocks that have gone are the engine's to refuse.
                    rig.board.intents.clear();
                }
                14 => {
                    // Sometimes the engine refuses.
                    let accepted = unused.filter(|_| dice.roll(3) > 0);
                    if dice.roll(2) == 0 {
                        rig.board.carry_split(&FRONT, &MERGE, point);
                        rig.next = accepted.map(split);
                    } else {
                        rig.board.carry(&WIDE, point);
                        rig.next = accepted.map(|id| block(id, &WIDE));
                    }
                    rig.apply();
                }
                _ => rig.board.set_reduced_motion(dice.roll(6) == 0),
            }
            if dice.roll(3) > 0 {
                rig.frame();
            }
            check(&rig);
        }
        rig.input(Input::Released);
        rig.input(Input::Moved(None));
        rig.settle();
        check(&rig);
        assert_nothing_overlaps(&rig);
        assert_eq!(rig.board.cables.len(), rig.board.line.len() + 1);
        // Playing around leaves no trace: a new board looks the same.
        let mut fresh = Board::new();
        fresh.set_reduced_motion(true);
        fresh.set_width(rig.board.width);
        fresh.sync(&rig.blocks);
        fresh.step(0.0);
        for pedal in &rig.board.pedals {
            let other = &fresh.pedals[fresh.index(pedal.key()).unwrap()];
            assert_eq!(pedal.center.value, other.center.value);
            assert_eq!(pedal.view.lane, other.view.lane);
            assert!(pedal.carried.is_none() && pedal.lift.value.abs() < 1e-6);
        }
    }

    fn check(rig: &Rig) {
        let boxes = rig.board.pedals.iter().filter(|pedal| !pedal.merge);
        let order: Vec<_> = boxes.map(|pedal| pedal.view.id).collect();
        assert_eq!(order, rig.order());
        let expected: Vec<_> = (line_up(&rig.blocks).iter())
            .map(|(token, _)| (token.key(), token.kind))
            .collect();
        let line: Vec<_> = (rig.board.line.iter()).map(|t| (t.key(), t.kind)).collect();
        assert_eq!(line, expected);
        let scene = rig.scene();
        for item in &scene.items {
            assert!(item.pose.center.is_finite() && item.pose.tilt.length() < 0.5);
            assert!((0.0..60.0).contains(&item.pose.lift), "{}", item.pose.lift);
        }
        let mut points = scene.cables.iter().flat_map(|cable| &cable.points);
        assert!(points.all(|p| p.is_finite() && p.abs().max_element() < 2e4));
        if let Some(hover) = rig.board.hover() {
            let view = rig.blocks.iter().find(|view| view.id == hover.id).unwrap();
            let face = if hover.merge {
                view.merge.unwrap()
            } else {
                view.face
            };
            assert!(hover.part.is_none_or(|part| part < face.parts.len()));
        }
    }
}

/// A box at an end of the chain.
fn end(output: bool) -> &'static Face {
    let mut face = make_face(Vec2::new(60.0, 70.0));
    face.parts = vec![jack(if output { 30.0 } else { -30.0 }, 0.0, output)];
    Box::leak(Box::new(face))
}

fn rig_with_ends(picture: &str, width: f32) -> Rig {
    let mut rig = rig(picture, width, 60.0);
    rig.board = Board::new().with_ends([end(true), end(false)]);
    rig.board.set_width(width);
    rig.board.sync(&rig.blocks);
    rig.settle();
    rig
}

#[test]
fn the_chain_runs_from_one_end_box_to_the_other() {
    for picture in PICTURES.into_iter().filter(|picture| !picture.is_empty()) {
        for width in [300.0, 700.0, 1100.0, 4000.0] {
            let rig = rig_with_ends(picture, width);
            let scene = rig.scene();
            let [first, last] = [0, 1].map(|i| &scene.items[i]);
            let is_plugged = |item: &Item, at: glam::Vec3| {
                let mut jacks = item.jacks().map(|(jack, _)| item.pose.center + jack);
                jacks.any(|jack| jack.distance(at.truncate()) < 0.01)
            };
            let mut cables = scene.cables.iter();
            assert!(cables.clone().any(|c| is_plugged(first, c.points[0])));
            assert!(cables.any(|c| is_plugged(last, *c.points.last().unwrap())));
            // Nothing overlaps, and everything is on the board.
            for (i, a) in scene.items.iter().enumerate() {
                let half = a.face.size / 2.0;
                let (low, high) = (a.pose.center - half, a.pose.center + half);
                assert!(low.min_element() > 0.0, "{picture} at {width}");
                assert!(high.cmple(rig.board.size()).all(), "{picture} at {width}");
                for b in &scene.items[..i] {
                    let apart = (a.pose.center - b.pose.center).abs() - half - b.face.size / 2.0;
                    assert!(apart.max_element() > 0.0, "{picture} at {width}");
                }
            }
        }
    }
}

#[test]
fn stereo_takes_two_cables_side_by_side() {
    for picture in PICTURES.into_iter().filter(|picture| !picture.is_empty()) {
        for width in [
            600.0, 700.0, 850.0, 1000.0, 1100.0, 1300.0, 1500.0, 1800.0, 4000.0,
        ] {
            let mut rig = rig_with_ends(picture, width);
            let single = rig.scene().cables.len();
            for block in &mut rig.blocks {
                block.stereo = [true; 2];
            }
            rig.board.sync(&rig.blocks);
            rig.settle();
            let scene = rig.scene();
            // The guitar is mono.
            assert_eq!(scene.cables.len(), 2 * single - 1);
            for cable in &scene.cables {
                for end in [cable.points[0], *cable.points.last().unwrap()] {
                    let is_plugged = scene.items.iter().any(|item| {
                        let mut jacks = item.jacks().map(|(jack, _)| item.pose.center + jack);
                        jacks.any(|jack| jack.distance(end.truncate()) < 0.01)
                    });
                    assert!(is_plugged, "{picture} at {width}: {end}");
                }
            }
            let lines: Vec<Vec<Vec2>> = (scene.cables.iter())
                .map(|cable| cable.points.iter().map(|p| p.truncate()).collect())
                .collect();
            for (index, line) in lines.iter().enumerate() {
                for other in &lines[..index] {
                    for a in line.windows(2) {
                        let mut others = other.windows(2);
                        let crossing = others.any(|b| cross([a[0], a[1]], [b[0], b[1]]));
                        // Too many cables for a narrow board: a split of long lanes
                        // inside another.
                        let is_packed = width < 1000.0 && picture == "[.....|[..|......].]";
                        assert!(!crossing || is_packed, "{picture} at {width}: {}", a[0]);
                    }
                }
            }
            for block in &mut rig.blocks {
                block.stereo = [false; 2];
            }
            rig.board.sync(&rig.blocks);
            rig.settle();
            assert_eq!(rig.scene().cables.len(), single);
        }
    }
}

#[test]
fn an_empty_board_has_no_ends() {
    let mut rig = rig_with_ends(".", 900.0);
    assert_eq!(rig.scene().items.len(), 3);
    rig.blocks.clear();
    rig.board.sync(&rig.blocks);
    rig.settle();
    let scene = rig.scene();
    assert!(scene.items.is_empty() && scene.cables.is_empty());
}

#[test]
fn gear_dropped_on_an_end_box_goes_first_or_last() {
    // Some of these are so narrow that the box makes way to the next row.
    for width in (340..1200).step_by(20) {
        for (end, beyond) in [(0, 0.0), (1, 0.0), (1, 60.0)] {
            let mut rig = rig_with_ends("...", width as f32);
            let order = rig.order();
            let to = rig.scene().items[end].pose.center + Vec2::new(beyond, 0.0);
            let start = rig.center(1) + BODY;
            rig.press(start);
            rig.glide(to + BODY, 0.3);
            rig.input(Input::Released);
            rig.settle();
            let expected = [[1, 0, 2], [0, 2, 1]][end].map(|i| order[i]);
            assert_eq!(rig.order(), expected, "end {end} at {width}");
        }
    }
}
