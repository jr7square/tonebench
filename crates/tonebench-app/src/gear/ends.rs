//! The boxes at both ends of the chain: where the guitar comes in, and where the
//! sound goes out. Black aluminium with an engraved signal path, like the boxes of
//! a split, because they route the signal and do nothing to it.

use glam::{Vec2, Vec3};

use super::builder::{Builder, text_width};
use super::design::rgb;
use super::pedal;
use crate::scene::{Face, Finish, Font, Print};

const SIZE: Vec2 = Vec2::new(66.0, 78.0);
const MIDDLE: f32 = SIZE.y / 2.0;
const EDGE: f32 = SIZE.x / 2.0;
const CORNER: f32 = 4.0;
const LINE: f32 = 1.5;
/// Middle of the picture.
const PICTURE: f32 = 7.0;

fn ink() -> Vec3 {
    rgb(0xF4F1EA)
}

pub fn input() -> Face {
    let color = rgb(0x2FB36B);
    let mut builder = start("INPUT", "FROM GUITAR", color);
    builder.jack(MIDDLE, true);
    // An electric guitar, body to the left and neck towards the socket.
    let at = Vec2::new(-PICTURE - 7.0, MIDDLE);
    let body = [
        (8.0, -2.4),
        (9.6, -5.6),
        (7.4, -7.6),
        (3.6, -5.8),
        (0.2, -5.0),
        (-3.6, -6.6),
        (-8.0, -7.4),
        (-11.0, -4.2),
        (-11.2, 0.6),
        (-9.4, 5.6),
        (-5.4, 7.8),
        (-1.2, 6.2),
        (2.4, 5.0),
        (5.6, 6.2),
        (8.0, 5.2),
        (7.6, 2.4),
    ];
    builder.trace(smooth(at, &body), LINE, ink());
    for x in [-5.0, 1.0] {
        let pickup = [Vec2::new(x, -2.6), Vec2::new(x, 2.6)].map(|p| p + at);
        builder.trace(pickup.to_vec(), 1.7, ink());
    }
    path(&mut builder, at.x + 5.4, EDGE, color);
    builder.finish(pedal::THICKNESS, CORNER, aluminium())
}

pub fn output() -> Face {
    let color = rgb(0xD9912B);
    let mut builder = start("OUTPUT", "TO SPEAKERS", color);
    builder.jack(MIDDLE, false);
    // A loudspeaker with sound coming out.
    let at = Vec2::new(PICTURE - 3.0, MIDDLE);
    let speaker = [
        (-5.0, -3.4),
        (-0.8, -3.4),
        (4.6, -8.0),
        (4.6, 8.0),
        (-0.8, 3.4),
        (-5.0, 3.4),
        (-5.0, -3.4),
        (-0.8, -3.4),
    ];
    let speaker = speaker.map(|(x, y)| at + Vec2::new(x, y));
    builder.trace(speaker.to_vec(), LINE, ink());
    for radius in [5.0, 9.0, 13.0] {
        let wave = (-12..=12).map(|i| {
            let angle = i as f32 / 12.0 * 0.72;
            at + Vec2::new(4.6 + radius * angle.cos(), radius * angle.sin())
        });
        builder.trace(wave.collect(), LINE, ink());
    }
    path(&mut builder, -EDGE, at.x - 5.0, color);
    builder.finish(pedal::THICKNESS, CORNER, aluminium())
}

fn aluminium() -> Finish {
    Finish::BrushedMetal(rgb(0x34383F))
}

fn start(name: &str, about: &str, color: Vec3) -> Builder {
    let mut builder = Builder::without_jacks(SIZE);
    let print = (Font::Orbitron, Print::Foil, ink());
    builder.title((0.0, 14.0), name, 5.0, print);
    let y = SIZE.y - 14.0;
    builder.label(2.6, y, about, 2.3, ink());
    builder.led(-text_width(about, 2.3) / 2.0 - 2.4, y, 1.5, color * 1.4);
    builder.screws(0.0, MIDDLE, SIZE - Vec2::splat(2.0));
    builder
}

/// The engraved signal between the picture and the socket.
fn path(builder: &mut Builder, from: f32, to: f32, color: Vec3) {
    let points = [from, to].map(|x| Vec2::new(x, MIDDLE));
    builder.trace(points.to_vec(), 2.6, color);
}

/// A closed curve through corners.
fn smooth(at: Vec2, corners: &[(f32, f32)]) -> Vec<Vec2> {
    const PIECES: usize = 6;
    let count = corners.len();
    let corner = |i: usize| at + Vec2::from(corners[i % count]);
    (0..=count * PIECES)
        .map(|i| {
            let (n, t) = (i / PIECES, (i % PIECES) as f32 / PIECES as f32);
            let [a, b, c, d] = [count - 1, 0, 1, 2].map(|k| corner(n + k));
            0.5 * (2.0 * b
                + (c - a) * t
                + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t
                + (3.0 * b - a - 3.0 * c + d) * t * t * t)
        })
        .collect()
}
