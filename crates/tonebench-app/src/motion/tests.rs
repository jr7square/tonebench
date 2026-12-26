//! Plays a pointer against the board at different frame rates, with a stand-in
//! for the engine that applies intents and syncs like the application does.

use std::sync::LazyLock;

use glam::Vec3;
use tonebench_engine::engine;

use super::drag::{CARRIED_LIFT, LEAN};
use super::layout::{GAP, MARGIN};
use super::*;
use crate::scene::{Finish, KnobStyle, Part};

mod splits;

/// Distance between neighbouring narrow pedals.
const PITCH: f32 = 66.0 + GAP;
const RATES: [f32; 3] = [30.0, 60.0, 144.0];
const KNOB: Vec2 = Vec2::new(-11.0, -34.0);
const SWITCH: Vec2 = Vec2::new(0.0, 40.0);
/// Bare enclosure.
const BODY: Vec2 = Vec2::new(5.0, 10.0);
const KNOB_PART: usize = 2;
const SWITCH_PART: usize = 4;

fn make_face(size: Vec2) -> Face {
    let part = |x: f32, y: f32, kind| Part {
        center: Vec2::new(x, y),
        kind,
    };
    let knob = |param| PartKind::Knob {
        param,
        radius: 7.0,
        style: KnobStyle::Fluted,
    };
    Face {
        size,
        height: 32.0,
        corner: 5.0,
        finish: Finish::PowderCoat(Vec3::ONE),
        art: None,
        parts: vec![
            part(-size.x / 2.0, -30.0, PartKind::Jack { output: false }),
            part(size.x / 2.0, -30.0, PartKind::Jack { output: true }),
            part(KNOB.x, KNOB.y, knob(0)),
            part(-KNOB.x, KNOB.y, knob(1)),
            part(SWITCH.x, SWITCH.y, PartKind::Footswitch { radius: 6.0 }),
        ],
    }
}

static NARROW: LazyLock<Face> = LazyLock::new(|| make_face(Vec2::new(66.0, 118.0)));
static WIDE: LazyLock<Face> = LazyLock::new(|| make_face(Vec2::new(120.0, 118.0)));

fn ids(count: usize) -> Vec<BlockId> {
    let (mut controller, _processor) = engine(48_000.0, 64);
    let effect = "eq";
    (0..count)
        .map(|_| {
            let id = controller.insert(effect, 0).unwrap();
            controller.remove(id).unwrap();
            id
        })
        .collect()
}

fn block(id: BlockId, face: &'static Face) -> BlockView {
    BlockView {
        id,
        face,
        knobs: vec![0.5, 0.25],
        defaults: vec![0.5, 0.5],
        notches: Vec::new(),
        bypassed: false,
        lane: Lane::Main,
        merge: None,
        stereo: [false; 2],
    }
}

struct Rig {
    board: Board,
    /// What the engine adds when asked, or nothing to refuse.
    next: Option<BlockView>,
    blocks: Vec<BlockView>,
    log: Vec<Intent>,
    rate: f32,
    pointer: Vec2,
}

impl Rig {
    /// Narrow pedals at rest on a board that fits `per_row` of them.
    fn new(count: usize, per_row: usize, rate: f32) -> Self {
        let blocks = ids(count).into_iter().map(|id| block(id, &NARROW));
        let mut rig = Self {
            board: Board::new(),
            next: None,
            blocks: blocks.collect(),
            log: Vec::new(),
            rate,
            pointer: Vec2::ZERO,
        };
        rig.board
            .set_width(2.0 * MARGIN.x + per_row as f32 * PITCH - GAP);
        rig.board.sync(&rig.blocks);
        rig.settle();
        rig
    }

    fn id(&self, index: usize) -> BlockId {
        self.blocks[index].id
    }

    fn order(&self) -> Vec<BlockId> {
        self.blocks.iter().map(|block| block.id).collect()
    }

    fn input(&mut self, input: Input) {
        self.board.input(input);
        self.apply();
    }

    fn apply(&mut self) {
        let intents: Vec<_> = self.board.intents().collect();
        for intent in &intents {
            let find = |id| self.blocks.iter().position(|b| b.id == id).unwrap();
            match *intent {
                Intent::Move { id, to } => {
                    let moved = splits::take(&mut self.blocks, id);
                    splits::put(&mut self.blocks, moved, to);
                }
                Intent::SetKnob { id, param, travel } => {
                    let index = find(id);
                    self.blocks[index].knobs[param] = travel;
                }
                Intent::SetBypassed { id, bypassed } => {
                    let index = find(id);
                    self.blocks[index].bypassed = bypassed;
                }
                Intent::Insert { to } => {
                    let known = |block: &BlockView| self.blocks.iter().any(|b| b.id == block.id);
                    if let Some(block) = self.next.take().filter(|block| !known(block)) {
                        splits::put(&mut self.blocks, vec![block], to);
                    }
                }
                Intent::Select(_) | Intent::GestureEnded => {}
            }
        }
        if !intents.is_empty() {
            self.board.sync(&self.blocks);
        }
        self.log.extend(intents);
    }

    fn frame(&mut self) -> bool {
        let moving = self.board.step(1.0 / self.rate);
        self.apply();
        moving
    }

    fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds * self.rate).round() as usize {
            self.frame();
        }
    }

    /// Runs until the board rests, and returns the seconds that took.
    fn settle(&mut self) -> f32 {
        let mut frames = 0;
        while self.frame() {
            frames += 1;
            assert!((frames as f32) < 5.0 * self.rate, "never comes to rest");
        }
        assert!(!self.frame(), "woke up again");
        frames as f32 / self.rate
    }

    fn press(&mut self, at: Vec2) {
        self.pointer = at;
        self.input(Input::Moved(Some(at)));
        self.input(Input::Pressed(at));
    }

    /// Moves in a straight line, one position per frame.
    fn glide(&mut self, to: Vec2, seconds: f32) {
        let from = self.pointer;
        let frames = (seconds * self.rate).round().max(1.0) as usize;
        for frame in 1..=frames {
            self.pointer = from.lerp(to, frame as f32 / frames as f32);
            self.input(Input::Moved(Some(self.pointer)));
            self.frame();
        }
    }

    fn scene(&self) -> Scene {
        let mut scene = Scene::default();
        self.board.write_scene(&mut scene);
        scene
    }

    fn at(&self, index: usize) -> &Pedal {
        &self.board.pedals[self.board.index(self.id(index)).unwrap()]
    }

    fn center(&self, index: usize) -> Vec2 {
        self.at(index).center.value
    }

    fn take_log(&mut self) -> Vec<Intent> {
        std::mem::take(&mut self.log)
    }
}

fn assert_close(a: Vec2, b: Vec2, tolerance: f32) {
    assert!(a.distance(b) <= tolerance, "{a} is not {b}");
}

#[test]
fn dragging_ends_the_same_at_every_frame_rate() {
    let results = RATES.map(|rate| {
        let mut rig = Rig::new(7, 4, rate);
        let id = rig.id(1);
        let grab = rig.center(1) + BODY;
        rig.press(grab);
        // Along the row, then down to the second one.
        rig.glide(grab + Vec2::new(150.0, 5.0), 0.3);
        rig.glide(rig.center(5) + BODY + Vec2::new(0.0, 8.0), 0.4);
        assert_eq!(rig.take_log(), [], "nothing is sent while hovering");
        rig.input(Input::Released);
        let index = rig.blocks.iter().position(|b| b.id == id).unwrap();
        assert_eq!(
            rig.take_log(),
            [
                Intent::Move {
                    id,
                    to: index.into()
                },
                Intent::GestureEnded
            ]
        );
        assert!(index >= 4);
        rig.settle();
        let centers: Vec<_> = (0..7).map(|i| rig.center(i)).collect();
        (rig.order(), centers, rig.scene().cables)
    });
    for result in &results[1..] {
        assert_eq!(result.0, results[0].0);
        assert_eq!(result.1, results[0].1);
        for (a, b) in result.2.iter().zip(&results[0].2) {
            assert_eq!(a.points, b.points);
        }
    }
}

#[test]
fn a_carried_pedal_is_locked_to_the_pointer_and_drawn_on_top() {
    for rate in RATES {
        let mut rig = Rig::new(6, 3, rate);
        let start = rig.center(0) + BODY;
        rig.press(start);
        for i in 1..200 {
            let t = i as f32 / 200.0;
            let point = start + Vec2::new(400.0 * (t * 9.0).sin(), 250.0 * (t * 5.0).sin());
            rig.input(Input::Moved(Some(point)));
            for stepped in [false, true] {
                if stepped {
                    rig.frame();
                }
                let scene = rig.scene();
                let top = scene.items.last().unwrap();
                if point.distance(start) > 10.0 {
                    assert_close(top.pose.center, point - BODY, 1e-3);
                }
            }
        }
        assert!(rig.at(0).lift.value > 10.0);
    }
}

#[test]
fn a_carried_pedal_leans_with_its_direction_and_straightens_when_still() {
    for rate in RATES {
        let mut rig = Rig::new(3, 3, rate);
        let start = rig.center(0) + BODY;
        rig.press(start);
        rig.glide(start + Vec2::new(200.0, 0.0), 0.25);
        let lean = rig.at(0).tilt.value;
        assert!(lean.x > 0.015 && lean.x <= LEAN * 1.3, "{lean}");
        assert!(lean.y.abs() < 0.001);
        rig.settle();
        assert_eq!(rig.at(0).tilt.value, Vec2::ZERO);
        assert_eq!(rig.at(0).lift.value.to_bits(), CARRIED_LIFT.to_bits());
    }
}

#[test]
fn a_small_movement_is_a_click() {
    let mut rig = Rig::new(3, 3, 60.0);
    let home = rig.center(1);
    rig.press(home + BODY);
    rig.glide(home + BODY + Vec2::new(1.0, 0.5), 0.1);
    assert_eq!(rig.center(1), home);
    rig.input(Input::Released);
    rig.press(Vec2::new(5.0, 5.0));
    rig.input(Input::Released);
    rig.press(home + KNOB);
    rig.input(Input::Released);
    let id = Some(rig.id(1));
    assert_eq!(
        rig.take_log(),
        [Intent::Select(id), Intent::Select(None), Intent::Select(id)]
    );
    rig.settle();
    assert_eq!(rig.at(1).lift.value.to_bits(), 0.0_f32.to_bits());
}

#[test]
fn decoration_neither_blocks_controls_nor_stops_a_drag() {
    static DECORATED: LazyLock<Face> = LazyLock::new(|| {
        let mut face = make_face(Vec2::new(66.0, 118.0));
        let kinds = [
            PartKind::Plate {
                size: Vec2::new(60.0, 110.0),
                corner: 2.0,
                height: 1.0,
                finish: Finish::BrushedMetal(Vec3::ONE),
            },
            PartKind::Screw {
                radius: 30.0,
                angle: 0.0,
            },
            PartKind::Led {
                radius: 30.0,
                color: Vec3::ONE,
            },
        ];
        face.parts.extend(kinds.map(|kind| Part {
            center: Vec2::ZERO,
            kind,
        }));
        face
    });
    let mut rig = Rig::new(2, 2, 60.0);
    rig.blocks[0].face = &DECORATED;
    rig.board.sync(&rig.blocks);
    let center = rig.center(0);
    for (spot, part) in [
        (KNOB, Some(KNOB_PART)),
        (SWITCH, Some(SWITCH_PART)),
        (BODY, None),
    ] {
        rig.input(Input::Moved(Some(center + spot)));
        assert_eq!(rig.board.hover().unwrap().part, part);
    }
    rig.press(center + BODY);
    rig.input(Input::Moved(Some(center + BODY + Vec2::new(0.0, 30.0))));
    assert_close(rig.center(0), center + Vec2::new(0.0, 30.0), 1e-3);
}

/// Pedals next to an amp and a cabinet, with sockets level across the row.
#[test]
fn tall_gear_shares_rows_with_pedals() {
    static AMP: LazyLock<Face> = LazyLock::new(|| make_face(Vec2::new(236.0, 148.0)));
    static CAB: LazyLock<Face> = LazyLock::new(|| make_face(Vec2::new(196.0, 208.0)));
    let mut rig = Rig::new(6, 7, 60.0);
    rig.blocks[1].face = &AMP;
    rig.blocks[3].face = &CAB;
    rig.board.sync(&rig.blocks);
    rig.settle();
    let mut rows = std::collections::BTreeMap::<i32, f32>::new();
    for i in 0..6 {
        for j in 0..i {
            let apart = (rig.center(i) - rig.center(j)).abs();
            let reach = (rig.at(i).view.face.size + rig.at(j).view.face.size) / 2.0;
            assert!(apart.x >= reach.x || apart.y >= reach.y, "{i} overlaps {j}");
        }
        let y = rig.at(i).jack(true, None).y;
        rows.insert((rig.center(i).y * 10.0) as i32, y);
    }
    assert_eq!(rows.len(), 2);

    // The amp can go last, and a pedal can take its place.
    let amp = rig.id(1);
    let start = rig.center(1) + BODY;
    rig.press(start);
    rig.glide(rig.center(5) + Vec2::new(200.0, 0.0), 0.3);
    rig.input(Input::Released);
    rig.settle();
    assert_eq!(rig.id(5), amp);
}

#[test]
fn the_gap_does_not_flicker_at_a_boundary() {
    let mut rig = Rig::new(5, 5, 144.0);
    let start = rig.center(1) + BODY;
    let landing = |rig: &Rig| match rig.board.gesture {
        Some(Gesture::Carry { index, .. }) => index,
        _ => panic!("not carrying"),
    };
    rig.press(start);
    // Finds the boundary, then trembles around it.
    let mut x = 0.0;
    while x < 3.0 || landing(&rig) == 1 {
        x += 0.5;
        rig.input(Input::Moved(Some(start + Vec2::new(x, 0.0))));
    }
    assert!((40.0..60.0).contains(&x), "{x}");
    let mut changes = 0;
    let mut last = landing(&rig);
    for i in 0..500 {
        let tremble = 2.5 * (i as f32 * 1.7).sin();
        rig.input(Input::Moved(Some(start + Vec2::new(x + tremble, tremble))));
        rig.frame();
        changes += usize::from(landing(&rig) != last);
        last = landing(&rig);
    }
    assert_eq!((changes, last), (0, 2));
}

#[test]
fn the_gap_shows_where_the_pedal_lands() {
    let mut rig = Rig::new(6, 3, 60.0);
    let wide = ids(8)[7];
    rig.blocks.insert(2, block(wide, &WIDE));
    rig.board.sync(&rig.blocks);
    rig.settle();
    let start = rig.center(2) + BODY;
    rig.press(start);
    rig.glide(start + Vec2::new(-150.0, 160.0), 0.3);
    rig.settle();
    let gap = rig.at(2).center.target;
    let others: Vec<_> = [0, 1, 3, 4, 5, 6]
        .map(|i| (rig.id(i), rig.center(i)))
        .into();
    // Nobody stands in the gap.
    for (_, other) in &others {
        let apart = (*other - gap).abs();
        assert!(apart.x >= 33.0 + 60.0 || apart.y >= 118.0, "{gap} {other}");
    }
    rig.input(Input::Released);
    rig.settle();
    for (id, before) in others {
        let index = rig.blocks.iter().position(|b| b.id == id).unwrap();
        assert_eq!(rig.center(index), before);
    }
    let index = rig.blocks.iter().position(|b| b.id == wide).unwrap();
    assert_eq!(rig.center(index), gap);
}

#[test]
fn neighbours_slide_rather_than_jump() {
    let mut rig = Rig::new(4, 4, 60.0);
    let start = rig.center(0) + BODY;
    let neighbour = rig.center(1);
    rig.press(start);
    rig.input(Input::Moved(Some(start + Vec2::new(PITCH, 0.0))));
    assert_eq!(rig.center(1), neighbour);
    rig.frame();
    let after_one = neighbour.x - rig.center(1).x;
    assert!((1.0..40.0).contains(&after_one), "{after_one}");
    rig.run(0.3);
    assert_close(rig.center(1), neighbour - Vec2::new(PITCH, 0.0), 1.0);
}

#[test]
fn dropping_bounces_quickly() {
    for rate in RATES {
        let mut rig = Rig::new(3, 3, rate);
        let start = rig.center(0) + BODY;
        rig.press(start);
        rig.glide(start + Vec2::new(PITCH, 20.0), 0.3);
        rig.run(0.2);
        rig.input(Input::Released);
        let (mut landed, mut bounce) = (false, 0.0_f32);
        for _ in 0..(0.45 * rate) as usize {
            rig.frame();
            let lift = rig.at(1).lift.value;
            assert!(lift >= 0.0);
            landed |= lift < 1.5;
            if landed {
                bounce = bounce.max(lift);
            }
        }
        assert!((0.8..5.0).contains(&bounce), "{bounce} at {rate} Hz");
        assert!(rig.at(1).lift.value < 0.3);
        assert_close(rig.center(1), rig.at(1).center.target, 0.3);
    }
}

#[test]
fn cancelling_a_drag_returns_home_and_sends_nothing() {
    let mut rig = Rig::new(6, 3, 60.0);
    let before = rig.scene();
    let start = rig.center(1) + BODY;
    rig.press(start);
    rig.glide(start + Vec2::new(60.0, 180.0), 0.2);
    rig.input(Input::Cancel);
    rig.input(Input::Released);
    rig.input(Input::Moved(None));
    rig.settle();
    assert_eq!(rig.take_log(), []);
    let after = rig.scene();
    for (a, b) in before.items.iter().zip(&after.items) {
        assert_eq!(a.pose, b.pose);
    }
}

#[test]
fn a_falling_pedal_can_be_caught() {
    let mut rig = Rig::new(3, 3, 60.0);
    let start = rig.center(0) + BODY;
    rig.press(start);
    rig.glide(start + Vec2::new(30.0, 90.0), 0.2);
    rig.input(Input::Released);
    rig.run(0.05);
    let (center, lift) = (rig.center(0), rig.at(0).lift.value);
    rig.press(center + BODY);
    rig.input(Input::Moved(Some(center + BODY + Vec2::new(0.0, 2.0))));
    assert_close(rig.center(0), center + Vec2::new(0.0, 2.0), 1e-3);
    assert_eq!(rig.at(0).lift.value.to_bits(), lift.to_bits());
}

#[test]
fn turning_is_immediate_and_equal_at_every_frame_rate() {
    for rate in RATES {
        let mut rig = Rig::new(2, 2, rate);
        let knob = rig.center(0) + KNOB;
        rig.press(knob);
        rig.input(Input::Moved(Some(knob - Vec2::new(0.0, 12.0 + TURN_SLOP))));
        let sent = rig.log.last().copied();
        let Some(Intent::SetKnob {
            param: 0, travel, ..
        }) = sent
        else {
            panic!("{sent:?}");
        };
        assert!((travel - 0.7).abs() < 1e-4, "{travel}");
        // Before any step, the visible knob is already there.
        assert_eq!(
            rig.scene().items[0].controls.knobs[0].to_bits(),
            travel.to_bits()
        );
        rig.glide(knob - Vec2::new(0.0, 6.0 + TURN_SLOP), 0.2);
        rig.input(Input::Released);
        assert!((rig.blocks[0].knobs[0] - 0.6).abs() < 1e-4);
        let ended = rig.log.iter().filter(|i| **i == Intent::GestureEnded);
        assert_eq!(ended.count(), 1);
        assert_eq!(rig.log.last(), Some(&Intent::GestureEnded));
    }
}

#[test]
fn a_knob_has_no_dead_travel_after_overshoot() {
    let mut rig = Rig::new(1, 1, 60.0);
    let knob = rig.center(0) + KNOB;
    rig.press(knob);
    rig.glide(knob - Vec2::new(0.0, 300.0), 0.2);
    assert_eq!(rig.blocks[0].knobs[0].to_bits(), 1.0_f32.to_bits());
    rig.glide(knob - Vec2::new(0.0, 294.0), 0.1);
    assert!((rig.blocks[0].knobs[0] - 0.9).abs() < 1e-3);
}

#[test]
fn fine_mode_does_not_jump_and_turns_ten_times_slower() {
    let mut rig = Rig::new(1, 1, 60.0);
    let knob = rig.center(0) + KNOB;
    rig.press(knob);
    rig.glide(knob - Vec2::new(0.0, 6.0 + TURN_SLOP), 0.1);
    let coarse = rig.blocks[0].knobs[0];
    rig.input(Input::Fine(true));
    rig.input(Input::Moved(Some(rig.pointer)));
    assert_eq!(rig.blocks[0].knobs[0].to_bits(), coarse.to_bits());
    rig.glide(rig.pointer - Vec2::new(0.0, 6.0), 0.1);
    let fine = rig.blocks[0].knobs[0];
    assert!((fine - coarse - 0.01).abs() < 1e-4);
    rig.input(Input::Fine(false));
    rig.input(Input::Moved(Some(rig.pointer)));
    assert_eq!(rig.blocks[0].knobs[0].to_bits(), fine.to_bits());
}

#[test]
fn double_click_resets_whether_or_not_the_press_is_also_sent() {
    for also_pressed in [false, true] {
        let mut rig = Rig::new(1, 1, 60.0);
        let knob = rig.center(0) + KNOB * Vec2::new(-1.0, 1.0);
        if also_pressed {
            rig.press(knob);
        }
        rig.input(Input::DoubleClicked(knob));
        rig.input(Input::Moved(Some(knob + Vec2::new(0.0, 5.0))));
        rig.input(Input::Released);
        let id = rig.id(0);
        assert_eq!(
            rig.take_log(),
            [
                Intent::SetKnob {
                    id,
                    param: 1,
                    travel: 0.5
                },
                Intent::GestureEnded
            ]
        );
    }
}

#[test]
fn a_wheel_burst_is_one_gesture() {
    for rate in RATES {
        let mut rig = Rig::new(1, 1, rate);
        rig.input(Input::Moved(Some(rig.center(0) + KNOB)));
        for _ in 0..4 {
            rig.input(Input::Scrolled(1.0));
            rig.run(0.1);
        }
        assert!(!rig.log.contains(&Intent::GestureEnded));
        rig.settle();
        assert!((rig.blocks[0].knobs[0] - 0.6).abs() < 1e-4);
        let ended = rig.log.iter().filter(|i| **i == Intent::GestureEnded);
        assert_eq!(ended.count(), 1);
    }
}

#[test]
fn outside_changes_glide_but_never_fight_a_held_knob() {
    let mut rig = Rig::new(1, 1, 60.0);
    rig.blocks[0].knobs = vec![1.0, 1.0];
    rig.board.sync(&rig.blocks);
    rig.frame();
    let visible = rig.at(0).knobs[0].value;
    assert!(visible > 0.5 && visible < 0.9, "{visible}");
    rig.settle();

    let knob = rig.center(0) + KNOB;
    rig.press(knob);
    rig.glide(knob + Vec2::new(0.0, 6.0 + TURN_SLOP), 0.1);
    rig.blocks[0].knobs = vec![0.0, 0.0];
    rig.board.sync(&rig.blocks);
    rig.run(0.5);
    let knobs = &rig.scene().items[0].controls.knobs;
    assert!((knobs[0] - 0.9).abs() < 1e-3);
    assert!(knobs[1].abs() < 1e-3);
}

#[test]
fn the_footswitch_toggles_on_press_and_travels() {
    for rate in RATES {
        let mut rig = Rig::new(2, 2, rate);
        let id = rig.id(0);
        let toggled = Intent::SetBypassed { id, bypassed: true };
        rig.press(rig.center(0) + SWITCH);
        assert_eq!(rig.log, [toggled]);
        rig.run(0.15);
        let controls = rig.scene().items[0].controls.clone();
        assert!(controls.pressed > 0.95, "{}", controls.pressed);
        assert!(controls.led < 0.05, "{}", controls.led);
        rig.input(Input::Released);
        assert_eq!(rig.take_log(), [toggled, Intent::GestureEnded]);
        rig.settle();
        assert_eq!(rig.scene().items[0].controls.pressed.to_bits(), 0);

        // A tap shorter than a frame is still seen going down.
        rig.press(rig.center(0) + SWITCH);
        rig.input(Input::Released);
        let mut deepest = 0.0_f32;
        for _ in 0..rate as usize {
            rig.frame();
            deepest = deepest.max(rig.scene().items[0].controls.pressed);
        }
        assert!(deepest > 0.85, "{deepest}");
        rig.settle();
        assert_eq!(rig.scene().items[0].controls.pressed.to_bits(), 0);
    }
}

#[test]
fn a_released_switch_comes_up_after_a_hitch() {
    let mut rig = Rig::new(1, 1, 60.0);
    rig.press(rig.center(0) + SWITCH);
    rig.input(Input::Released);
    assert!(rig.board.step(1.0));
    rig.settle();
    assert_eq!(rig.scene().items[0].controls.pressed.to_bits(), 0);
}

#[test]
fn cancel_restores_controls_without_an_undo_step() {
    let mut rig = Rig::new(1, 1, 60.0);
    let knob = rig.center(0) + KNOB;
    rig.press(knob);
    rig.glide(knob + Vec2::new(0.0, 9.0), 0.1);
    rig.input(Input::Cancel);
    rig.press(rig.center(0) + SWITCH);
    rig.input(Input::Cancel);
    rig.input(Input::Released);
    assert_eq!(rig.blocks[0].knobs[0].to_bits(), 0.5_f32.to_bits());
    assert!(!rig.blocks[0].bypassed);
    assert!(!rig.log.contains(&Intent::GestureEnded));
}

#[test]
fn hover_prefers_the_top_pedal_and_the_nearest_control() {
    let mut rig = Rig::new(3, 3, 60.0);
    // Carry the first pedal onto the second one, off by a little.
    let offset = Vec2::new(4.0, 3.0);
    let target = rig.center(1) + offset;
    let start = rig.center(0) + BODY;
    rig.press(start);
    rig.input(Input::Moved(Some(target + BODY)));
    let hover = |id, part, active| {
        Some(Hover {
            id,
            part,
            active,
            merge: false,
        })
    };
    assert_eq!(rig.board.hover(), hover(rig.id(0), None, true));
    let on_knob = target + KNOB + Vec2::new(0.0, 9.0);
    let top = rig.board.hit(on_knob).unwrap();
    assert_eq!(
        (rig.board.pedals[top.0].view.id, top.1),
        (rig.id(0), Some(KNOB_PART))
    );
    rig.input(Input::Cancel);
    rig.settle();
    // Between two knobs, slightly nearer the left one.
    rig.input(Input::Moved(Some(rig.center(1) + Vec2::new(-2.0, KNOB.y))));
    assert_eq!(rig.board.hover(), hover(rig.id(1), Some(KNOB_PART), false));
    rig.input(Input::Moved(Some(rig.center(1) + SWITCH)));
    assert_eq!(
        rig.board.hover(),
        hover(rig.id(1), Some(SWITCH_PART), false)
    );
    assert_eq!(rig.scene().items[1].highlighted, Some(SWITCH_PART));
    rig.input(Input::Moved(None));
    assert_eq!(rig.board.hover(), None);
}

#[test]
fn losing_the_held_block_ends_the_gesture_cleanly() {
    for spot in [KNOB, SWITCH, BODY] {
        let mut rig = Rig::new(3, 3, 60.0);
        let point = rig.center(1) + spot;
        rig.press(point);
        rig.glide(point - Vec2::new(0.0, 20.0), 0.1);
        rig.blocks.remove(1);
        rig.board.sync(&rig.blocks);
        rig.apply();
        rig.glide(point + Vec2::new(40.0, 0.0), 0.1);
        rig.input(Input::Released);
        rig.settle();
        let ended = rig.log.iter().filter(|i| **i == Intent::GestureEnded);
        assert_eq!(ended.count(), usize::from(spot != BODY));
        assert_eq!(rig.scene().items.len(), 2);
        assert_eq!(rig.scene().cables.len(), 3);
    }
}

#[test]
fn pedals_fade_in_and_out_and_can_come_back() {
    let mut rig = Rig::new(3, 3, 60.0);
    let full = rig.blocks.clone();
    rig.blocks.remove(0);
    rig.board.sync(&rig.blocks);
    rig.run(0.05);
    let scene = rig.scene();
    assert_eq!(scene.items.len(), 3);
    let fading = scene.items[0].pose.opacity;
    assert!(fading > 0.1 && fading < 0.95, "{fading}");
    rig.blocks = full;
    rig.board.sync(&rig.blocks);
    assert_eq!(rig.scene().items.len(), 3);
    assert_eq!(rig.at(0).view.id, rig.id(0));
    rig.settle();
    assert!(rig.scene().items.iter().all(|i| i.pose.opacity >= 1.0));
}

#[test]
fn rows_wrap_and_every_cable_joins_the_right_sockets() {
    let mut rig = Rig::new(7, 3, 60.0);
    assert!((rig.center(3).x - rig.center(0).x).abs() < 0.01);
    assert!(rig.center(3).y > rig.center(0).y + 118.0);
    let check = |rig: &Rig| {
        for (cable, drawn) in rig.board.cables.iter().zip(rig.scene().cables) {
            let position = cable
                .source
                .map_or(0, |source| rig.board.index(source.id).unwrap() + 1);
            let (from, to) = (drawn.points[0], *drawn.points.last().unwrap());
            if position > 0 {
                assert_eq!(from, rig.at(position - 1).jack(true, None));
            }
            if position < rig.blocks.len() {
                assert_eq!(to, rig.at(position).jack(false, None));
            }
        }
    };
    check(&rig);
    rig.blocks.swap(0, 5);
    rig.blocks.remove(3);
    rig.board.sync(&rig.blocks);
    rig.settle();
    assert_eq!(rig.board.cables.len(), 7);
    check(&rig);
    let height = rig.board.size().y;
    rig.board.set_width(10_000.0);
    rig.settle();
    assert!(rig.board.size().y < height);
    check(&rig);
}

/// Points of the cables that can be seen.
fn cable_points(rig: &Rig) -> Vec<Vec2> {
    let cables = rig.scene().cables;
    (cables.iter().flat_map(|cable| &cable.points))
        .map(|point| point.truncate())
        .collect()
}

#[test]
fn a_picked_up_pedal_is_unplugged_and_no_cable_follows_it() {
    for rate in RATES {
        let mut rig = Rig::new(8, 4, rate);
        let resting = cable_points(&rig);
        let start = rig.center(1) + BODY;
        rig.press(start);
        // A click leaves everything alone.
        assert_eq!(cable_points(&rig), resting);
        // Between the rows, where no pedal is plugged in.
        let away = start + Vec2::new(30.0, 85.0);
        rig.glide(away, 0.1);
        rig.settle();
        let unplugged = |rig: &Rig| {
            let cables = rig.scene().cables;
            cables.iter().filter(|c| c.points.is_empty()).count()
        };
        // Its own cable, and the one that led to it or leads past the gap.
        assert_eq!(unplugged(&rig), 2);
        for i in 0..60 {
            let t = i as f32 / 60.0;
            rig.input(Input::Moved(Some(away + Vec2::new(t * 40.0, t * 6.0))));
            rig.frame();
            assert!(unplugged(&rig) >= 2);
        }
        rig.input(Input::Released);
        rig.settle();
        assert_eq!(unplugged(&rig), 0);
        assert_eq!(rig.scene().cables.len(), 9);
    }
}

#[test]
fn cables_are_never_stretched_across_the_board() {
    // Whatever is rearranged, a cable between neighbours stays that short.
    let mut rig = Rig::new(6, 12, 60.0);
    let longest = |rig: &Rig| {
        let cables = rig.scene().cables;
        let length = |c: &scene::Cable| c.points.windows(2).map(|w| w[0].distance(w[1])).sum();
        cables[1..].iter().map(length).fold(0.0, f32::max)
    };
    let usual = longest(&rig);
    let start = rig.center(0) + BODY;
    rig.press(start);
    for i in 0..240 {
        let t = i as f32 / 240.0;
        let to = start + Vec2::new(t * 5.0 * PITCH, 120.0 * (t * 12.0).sin());
        rig.input(Input::Moved(Some(to)));
        rig.frame();
        assert!(longest(&rig) < usual + 2.0 * NEAR, "{}", longest(&rig));
    }
    rig.input(Input::Released);
    while rig.frame() {
        assert!(longest(&rig) < usual + 2.0 * NEAR, "{}", longest(&rig));
    }
}

#[test]
fn a_ghost_shows_where_the_pedal_lands() {
    let mut rig = Rig::new(5, 5, 60.0);
    let start = rig.center(0) + BODY;
    let ghosts = |rig: &Rig| -> Vec<Vec2> {
        let items = rig.scene().items;
        let ghosts = items.iter().filter(|item| item.pose.opacity < 0.9);
        ghosts.map(|item| item.pose.center).collect()
    };
    rig.press(start);
    assert!(ghosts(&rig).is_empty());
    for place in [1.0, 3.0, 2.0] {
        rig.glide(start + Vec2::new(place * PITCH, 20.0), 0.2);
        rig.settle();
        assert_eq!(ghosts(&rig), [rig.board.landing().unwrap().center]);
    }
    let [ghost] = ghosts(&rig)[..] else { panic!() };
    let id = rig.id(0);
    rig.input(Input::Released);
    assert!(ghosts(&rig).is_empty());
    rig.settle();
    assert_eq!(rig.id(2), id);
    assert_eq!(rig.center(2), ghost);
}

#[test]
fn a_long_hitch_is_harmless_mid_drag() {
    let mut rig = Rig::new(8, 4, 60.0);
    let start = rig.center(2) + BODY;
    rig.press(start);
    rig.glide(start + Vec2::new(-150.0, 120.0), 0.2);
    rig.board.step(1.0);
    let scene = rig.scene();
    let area = rig.board.size() + Vec2::splat(200.0);
    for point in scene.cables.iter().flat_map(|cable| &cable.points) {
        assert!(point.is_finite());
        assert!(point.x > -200.0 && point.x < area.x && point.y > -200.0 && point.y < area.y);
    }
    rig.input(Input::Released);
    rig.settle();
}

#[test]
fn reduced_motion_changes_immediately() {
    let mut rig = Rig::new(4, 4, 60.0);
    rig.board.set_reduced_motion(true);
    let start = rig.center(0) + BODY;
    rig.press(start);
    rig.input(Input::Moved(Some(start + Vec2::new(PITCH, 0.0))));
    rig.frame();
    assert_eq!(rig.at(0).tilt.value, Vec2::ZERO);
    assert_eq!(rig.center(1), rig.at(1).center.target);
    rig.input(Input::Released);
    rig.frame();
    assert!(!rig.frame());
    assert_eq!(rig.center(1), rig.at(1).center.target);
    rig.blocks.pop();
    rig.board.sync(&rig.blocks);
    rig.frame();
    assert_eq!(rig.scene().items.len(), 3);
}

#[test]
fn bad_numbers_are_ignored() {
    let mut rig = Rig::new(2, 2, 60.0);
    rig.press(rig.center(0) + BODY);
    for bad in [f32::NAN, f32::INFINITY, -1e30, 1e30] {
        rig.input(Input::Moved(Some(Vec2::splat(bad))));
        rig.input(Input::Scrolled(bad));
        rig.board.step(bad.min(1.0));
        rig.board.set_width(bad);
    }
    rig.board.set_width(600.0);
    rig.input(Input::Released);
    rig.input(Input::Pressed(Vec2::NAN));
    rig.blocks[0].knobs[0] = f32::NAN;
    rig.board.sync(&rig.blocks);
    rig.settle();
    let scene = rig.scene();
    assert!(scene.items.iter().all(|i| i.pose.center.is_finite()));
    assert!(
        scene
            .items
            .iter()
            .all(|i| i.controls.knobs.iter().all(|k| k.is_finite()))
    );
}

#[test]
fn a_new_pedal_is_carried_in_and_settles_seamlessly() {
    let results = RATES.map(|rate| {
        let mut rig = Rig::new(4, 3, rate);
        let new = ids(5)[4];
        rig.next = Some(block(new, &NARROW));
        let from = Vec2::new(-20.0, 200.0);
        rig.board.carry(&NARROW, from);
        rig.pointer = from;
        rig.glide(rig.center(1) + Vec2::new(5.0, 9.0), 0.4);
        let scene = rig.scene();
        assert_eq!((scene.items.len(), scene.cables.len()), (6, 5));
        let held = scene.items[5].clone();
        assert_close(held.pose.center, rig.pointer, 1e-3);
        assert!(held.pose.lift > 10.0 && held.pose.tilt.length() > 0.004);
        assert_eq!(held.controls.knobs.len(), 2);
        rig.settle();
        let (gap, neighbour) = (rig.board.slots[1].center, rig.center(1));
        assert!(neighbour.x - gap.x > PITCH - 4.0, "no gap");
        assert_eq!(rig.take_log(), []);

        let before = rig.scene().items[5].pose;
        rig.input(Input::Released);
        assert_eq!(
            rig.take_log(),
            [Intent::Insert { to: 1.into() }, Intent::GestureEnded]
        );
        assert!(rig.board.guest.is_none(), "not adopted");
        assert_eq!(rig.id(1), new);
        assert_eq!(rig.scene().items[4].pose, before);
        rig.settle();
        assert_eq!(rig.center(1), gap);
        assert_eq!(rig.center(2), neighbour);
        assert_eq!(rig.board.cables.len(), 6);
        (0..5).map(|i| rig.center(i)).collect::<Vec<_>>()
    });
    assert_eq!(results[0], results[1]);
    assert_eq!(results[0], results[2]);
}

#[test]
fn a_new_pedal_off_the_board_leaves_no_trace() {
    for cancel in [false, true] {
        let mut rig = Rig::new(3, 3, 60.0);
        let before: Vec<_> = (0..3).map(|i| rig.center(i)).collect();
        rig.board.carry(&WIDE, before[0]);
        rig.run(0.3);
        assert_ne!(rig.center(0), before[0]);
        rig.input(Input::Moved(None));
        assert_eq!(rig.scene().items.len(), 3);
        rig.settle();
        assert_eq!(rig.center(0), before[0]);

        // It comes back without a lurch.
        rig.input(Input::Moved(Some(before[2])));
        rig.frame();
        assert_eq!(rig.scene().items.len(), 5);
        assert!(rig.scene().items[4].pose.tilt.length() < 0.001);
        if !cancel {
            rig.input(Input::Moved(None));
        }
        rig.input(if cancel {
            Input::Cancel
        } else {
            Input::Released
        });
        rig.settle();
        assert_eq!(rig.log, []);
        assert_eq!(rig.scene().items.len(), 3);
        assert_eq!((0..3).map(|i| rig.center(i)).collect::<Vec<_>>(), before);
    }
}

#[test]
fn a_new_pedal_waits_for_the_engine_and_then_gives_up() {
    let mut rig = Rig::new(2, 4, 60.0);
    let home = rig.center(1);
    rig.board.carry(&NARROW, home);
    rig.input(Input::Released);
    // A hitch and an unrelated sync do not make it vanish.
    rig.board.step(1.0);
    rig.board.sync(&rig.blocks);
    rig.run(0.2);
    assert_eq!(rig.scene().items.len(), 3);
    assert_close(rig.center(1), home + Vec2::new(PITCH, 0.0), 1.0);
    rig.settle();
    assert_eq!(rig.scene().items.len(), 2);
    assert_eq!(rig.center(1), home);
}

#[test]
fn an_empty_board_accepts_a_new_pedal() {
    let mut rig = Rig::new(0, 4, 60.0);
    let new = ids(1)[0];
    rig.next = Some(block(new, &NARROW));
    rig.board.carry(&NARROW, Vec2::new(300.0, 100.0));
    rig.input(Input::Released);
    rig.settle();
    assert_eq!(rig.log[0], Intent::Insert { to: 0.into() });
    assert_eq!(rig.at(0).view.id, new);
    assert_eq!(rig.scene().cables.len(), 2);
}

#[test]
fn focus_highlights_unless_the_pointer_is_on_a_control() {
    let mut rig = Rig::new(3, 3, 60.0);
    let marks = |rig: &Rig| -> Vec<_> { rig.scene().items.iter().map(|i| i.highlighted).collect() };
    let id = rig.id(1);
    rig.board.set_focus(Some((id, Some(KNOB_PART))));
    assert_eq!(marks(&rig), [None, Some(KNOB_PART), None]);
    rig.input(Input::Moved(Some(rig.center(0) + BODY)));
    assert_eq!(marks(&rig), [None, Some(KNOB_PART), None]);
    rig.input(Input::Moved(Some(rig.center(0) + SWITCH)));
    assert_eq!(marks(&rig), [Some(SWITCH_PART), None, None]);
    rig.input(Input::Moved(None));
    rig.board.set_focus(Some((id, None)));
    assert_eq!(marks(&rig), [None; 3]);

    // Neither another design nor another block inherits it.
    rig.board.set_focus(Some((id, Some(KNOB_PART))));
    rig.blocks[1].face = &WIDE;
    rig.board.sync(&rig.blocks);
    assert_eq!(marks(&rig), [None; 3]);
    rig.board.set_focus(Some((id, Some(KNOB_PART))));
    let gone = rig.blocks.remove(1);
    rig.board.sync(&rig.blocks);
    assert_eq!(marks(&rig), [None; 3]);
    rig.blocks.insert(1, gone);
    rig.board.sync(&rig.blocks);
    assert_eq!(marks(&rig), [None; 3]);
}

/// A small deterministic random source.
struct Dice(u32);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as usize % sides
    }

    fn unit(&mut self) -> f32 {
        self.roll(10_001) as f32 / 10_000.0
    }
}

#[test]
fn random_play_never_breaks_the_board() {
    let pool = ids(24);
    for seed in 1..=60 {
        let mut dice = Dice(seed * 7919);
        let mut rig = Rig::new(0, 4, RATES[seed as usize % 3]);
        let mut changed = false;
        for _ in 0..600 {
            let size = rig.board.size();
            let point = Vec2::new(dice.unit(), dice.unit()) * (size + 60.0) - 30.0;
            // Most of the time, aim at something.
            let aimed = match rig.board.pedals.len() {
                0 => point,
                count => {
                    let spots = [KNOB, SWITCH, BODY];
                    rig.board.pedals[dice.roll(count)].center.value + spots[dice.roll(3)]
                }
            };
            match dice.roll(18) {
                0..=3 => rig.board.input(Input::Moved(Some(aimed))),
                4 => rig.board.input(Input::Moved(Some(point))),
                5..=6 => rig.board.input(Input::Pressed(aimed)),
                7 => rig.board.input(Input::DoubleClicked(aimed)),
                8..=9 => rig.board.input(Input::Released),
                10 => rig.board.input(Input::Scrolled(dice.unit() * 4.0 - 2.0)),
                11 => rig.board.input(Input::Cancel),
                12 => rig.board.input(match dice.roll(3) {
                    0 => Input::Moved(None),
                    n => Input::Fine(n == 1),
                }),
                13 => rig.board.set_width(dice.unit() * 900.0),
                14 => {
                    let unused = pool.iter().find(|id| !rig.order().contains(id)).copied();
                    let count = rig.blocks.len();
                    match (dice.roll(4), unused) {
                        (0 | 1, Some(id)) if count < 16 => {
                            let face: &'static Face =
                                if dice.roll(2) == 0 { &NARROW } else { &WIDE };
                            rig.blocks.insert(dice.roll(count + 1), block(id, face));
                        }
                        (2, _) if count > 0 => {
                            rig.blocks.remove(dice.roll(count));
                        }
                        (_, _) if count > 0 => {
                            let index = dice.roll(count);
                            rig.blocks[index].face = &WIDE;
                            rig.blocks[index].knobs = vec![dice.unit(); 1 + dice.roll(2)];
                            let other = dice.roll(count);
                            rig.blocks.swap(index, other);
                        }
                        _ => {}
                    }
                    rig.board.sync(&rig.blocks);
                }
                15 => rig.board.set_reduced_motion(dice.roll(6) == 0),
                16 => {
                    let face: &'static Face = if dice.roll(2) == 0 { &NARROW } else { &WIDE };
                    rig.board.carry(face, point);
                    // Sometimes the engine refuses.
                    let unused = pool.iter().find(|id| !rig.order().contains(id));
                    rig.next = unused
                        .filter(|_| dice.roll(3) > 0 && rig.blocks.len() < 16)
                        .map(|id| block(*id, face));
                }
                _ => {
                    let id = pool[dice.roll(pool.len())];
                    let part = (dice.roll(3) > 0).then(|| dice.roll(8));
                    rig.board.set_focus(Some((id, part)));
                }
            }
            for intent in &rig.board.intents {
                match intent {
                    Intent::GestureEnded => {
                        assert!(changed, "ended without a change");
                        changed = false;
                    }
                    Intent::Select(_) => {}
                    _ => changed = true,
                }
            }
            // Changes for blocks that have since gone are the engine's to refuse.
            let alive = rig.order();
            rig.board.intents.retain(|intent| match intent {
                Intent::Move { id, .. }
                | Intent::SetKnob { id, .. }
                | Intent::SetBypassed { id, .. } => alive.contains(id),
                _ => true,
            });
            rig.apply();
            if dice.roll(3) > 0 {
                rig.frame();
            }
            check(&rig);
        }
        rig.input(Input::Released);
        rig.input(Input::Moved(None));
        rig.settle();
        check(&rig);
        for (pedal, view) in rig.board.pedals.iter().zip(&rig.blocks) {
            assert_eq!(pedal.view.knobs, view.knobs);
            assert_eq!(pedal.view.bypassed, view.bypassed);
            assert_eq!(pedal.center.value, pedal.center.target);
        }
    }

    fn check(rig: &Rig) {
        let board: Vec<_> = rig.board.pedals.iter().map(|p| p.view.id).collect();
        assert_eq!(board, rig.order());
        let scene = rig.scene();
        let guest = rig.board.guest.as_ref().is_some_and(|guest| !guest.hidden);
        assert_eq!(
            scene.items.len(),
            rig.board.pedals.len()
                + rig.board.leaving.len()
                + usize::from(guest)
                + usize::from(rig.board.landing().is_some())
        );
        for item in &scene.items {
            assert!(item.pose.center.is_finite() && item.pose.tilt.length() < 0.5);
            assert!((0.0..60.0).contains(&item.pose.lift), "{}", item.pose.lift);
            assert!((0.0..=1.0).contains(&item.pose.opacity));
        }
        let points = scene.cables.iter().flat_map(|cable| &cable.points);
        assert!(
            points
                .into_iter()
                .all(|p| p.is_finite() && p.abs().max_element() < 1e4)
        );
        if let Some(hover) = rig.board.hover() {
            assert!(board.contains(&hover.id));
        }
    }
}
