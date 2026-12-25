//! The two boxes of a split: one where its lanes begin and one where they join.
//!
//! Both are black aluminium, unlike any effect. Their engraving is the signal
//! path itself: it runs from jack to jack, through every control on the way.

use glam::{Vec2, Vec3};
use tonebench_dsp::Descriptor;
use tonebench_engine::Side;

use super::builder::{Builder, LABEL_CAP, Name};
use super::design::rgb;
use super::{is_switch, lane_color, pedal};
use crate::scene::{Face, Finish, Font, KnobStyle, Print};

/// Length of both boxes. The single jack is halfway.
const LENGTH: f32 = 98.0;
/// Distance of each lane's jack from the single one, up and down.
const LANE: f32 = 28.0;
const SPLITTER_WIDTH: f32 = 54.0;
const MERGER_WIDTH: f32 = 116.0;
const CORNER: f32 = 4.0;
const MIDDLE: f32 = LENGTH / 2.0;
const GROOVE: f32 = 2.6;
const BADGE: f32 = 6.0;
const LANES: [(Side, f32, &str); 2] =
    [(Side::A, MIDDLE - LANE, "A"), (Side::B, MIDDLE + LANE, "B")];

fn aluminium() -> Finish {
    Finish::BrushedMetal(rgb(0x34383F))
}

fn ink() -> Vec3 {
    rgb(0xF4F1EA)
}

pub fn splitter() -> Face {
    let edge = SPLITTER_WIDTH / 2.0;
    let mut builder = Builder::without_jacks(Vec2::new(SPLITTER_WIDTH, LENGTH));
    builder.jack(MIDDLE, false);
    let fork = -edge + 8.0;
    for (side, y, letter) in LANES {
        builder.jack(y, true);
        let points = path(Vec2::new(edge, y), 9.0, Vec2::new(fork, MIDDLE));
        builder.trace(points, GROOVE, lane_color(side));
        badge(&mut builder, edge - 8.0, y, side, letter);
    }
    trunk(&mut builder, -edge, fork);
    builder.title(
        (8.0, MIDDLE),
        "SPLIT",
        4.4,
        (Font::Orbitron, Print::Foil, ink()),
    );
    builder.screws(0.0, MIDDLE, Vec2::new(SPLITTER_WIDTH - 2.0, LENGTH - 2.0));
    builder.finish(pedal::THICKNESS, CORNER, aluminium())
}

pub fn merger(split: &Descriptor) -> Face {
    let edge = MERGER_WIDTH / 2.0;
    let mut builder = Builder::without_jacks(Vec2::new(MERGER_WIDTH, LENGTH));
    builder.jack(MIDDLE, true);
    let join = edge - 18.0;
    for (side, y, letter) in LANES {
        builder.jack(y, false);
        let straight = join - 23.0 + edge;
        let points = path(Vec2::new(-edge, y), straight, Vec2::new(join, MIDDLE));
        builder.trace(points, GROOVE, lane_color(side));
        badge(&mut builder, 6.2 - edge, y, side, letter);
    }
    trunk(&mut builder, join, edge);

    // Each lane is a row: how loud, then where.
    let mut columns = [-36.0; 2];
    for (param, spec) in split.params.iter().enumerate() {
        let row = usize::from(spec.id.ends_with("_b"));
        let y = LANES[row].1;
        let x = columns[row];
        columns[row] += 23.5;
        let (text, _) = spec.name.rsplit_once(' ').unwrap_or((spec.name, ""));
        let text = &text.to_uppercase();
        let name = Name { param, text };
        if is_switch(spec) {
            builder.toggle(x, y, name, ink());
        } else {
            let radius = if spec.id.starts_with("level") {
                8.5
            } else {
                7.0
            };
            builder.knob(x, y, radius, KnobStyle::Metal, name, ink());
        }
    }

    let switch_x = edge - 17.5;
    let name = (Font::Orbitron, Print::Foil, ink());
    builder.title((switch_x, MIDDLE - LANE), "MERGE", 4.4, name);
    builder.led(switch_x, MIDDLE + 12.5, 2.0, rgb(0x66FF8C));
    builder.footswitch(switch_x, MIDDLE + LANE, 6.3);
    builder.screws(0.0, MIDDLE, Vec2::new(MERGER_WIDTH - 2.0, LENGTH - 2.0));
    builder.finish(pedal::THICKNESS, CORNER, aluminium())
}

/// Straight on from a lane's jack for a while, then in a curve to where the
/// lanes meet.
fn path(jack: Vec2, straight: f32, meeting: Vec2) -> Vec<Vec2> {
    const PIECES: usize = 28;
    let along = Vec2::X * (meeting.x - jack.x).signum();
    let bend = jack + along * straight;
    let pull = along * (meeting.x - bend.x).abs() * 0.62;
    let curve = (0..=PIECES).map(|i| {
        let t = i as f32 / PIECES as f32;
        let (a, b) = (
            bend.lerp(bend + pull, t),
            (bend + pull).lerp(meeting - pull, t),
        );
        let c = (meeting - pull).lerp(meeting, t);
        a.lerp(b, t).lerp(b.lerp(c, t), t)
    });
    std::iter::once(jack).chain(curve).collect()
}

/// The part of the path both lanes share.
fn trunk(builder: &mut Builder, from: f32, to: f32) {
    let points = [from, to].map(|x| Vec2::new(x, MIDDLE)).to_vec();
    builder.trace(points, GROOVE, ink());
    let meeting = if from.abs() < to.abs() { from } else { to };
    let nickel = Finish::BrushedMetal(rgb(0xF0EEE8));
    builder.plate(meeting, MIDDLE, Vec2::splat(4.6), 2.3, 0.5, nickel);
}

fn badge(builder: &mut Builder, x: f32, y: f32, side: Side, letter: &str) {
    let enamel = Finish::PowderCoat(lane_color(side));
    builder.plate(x, y, Vec2::splat(BADGE), BADGE / 2.0, 0.6, enamel);
    builder.label(x, y, letter, LABEL_CAP * 1.2, Vec3::ONE);
}
