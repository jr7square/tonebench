//! Line icons for the kinds of gear: what each does to a wave, mostly.

use std::f32::consts::TAU;

use eframe::egui::{Color32, Painter, Rect, Shape, Stroke, Vec2, vec2};
use tonebench_dsp::Kind;

use super::super::style::{Icon, paint_icon};

/// Width and height.
pub const SIZE: f32 = 18.0;

/// Paints the icon of a kind in the middle of `rect`, on a 24-unit grid.
pub fn paint(painter: &Painter, rect: Rect, kind: Kind, color: Color32) {
    let origin = rect.center() - Vec2::splat(SIZE / 2.0);
    let at = |x: f32, y: f32| origin + vec2(x, y) * (SIZE / 24.0);
    let stroke = Stroke::new(1.5, color);
    let line = |points: &[(f32, f32)]| {
        painter.line(points.iter().map(|(x, y)| at(*x, *y)).collect(), stroke);
    };
    let outline = |points: &[(f32, f32)]| {
        let points = points.iter().map(|(x, y)| at(*x, *y)).collect();
        painter.add(Shape::closed_line(points, stroke));
    };
    let ring = |x: f32, y: f32, radius: f32| {
        painter.circle_stroke(at(x, y), radius * SIZE / 24.0, stroke);
    };
    let dot = |x: f32, y: f32, radius: f32| {
        painter.circle_filled(at(x, y), radius * SIZE / 24.0, color);
    };
    // A curve from 0 to 1 across, up to 1 up and down around `y`.
    let curve = |y: f32, height: f32, shape: &dyn Fn(f32) -> f32| {
        let points = (0..=40).map(|step| {
            let across = step as f32 / 40.0;
            at(2.5 + 19.0 * across, y - height * shape(across))
        });
        painter.line(points.collect(), stroke);
    };
    let sine = |across: f32| (across * TAU).sin();
    match kind {
        Kind::Amp => {
            outline(&[(2.5, 7.0), (21.5, 7.0), (21.5, 20.0), (2.5, 20.0)]);
            line(&[(2.5, 12.0), (21.5, 12.0)]);
            line(&[(8.5, 7.0), (8.5, 4.0), (15.5, 4.0), (15.5, 7.0)]);
            for x in [6.5, 10.2, 13.8, 17.5] {
                dot(x, 9.5, 1.0);
            }
        }
        Kind::AmpCab => {
            outline(&[(3.5, 2.5), (20.5, 2.5), (20.5, 21.5), (3.5, 21.5)]);
            line(&[(3.5, 8.0), (20.5, 8.0)]);
            for x in [7.5, 12.0, 16.5] {
                dot(x, 5.3, 1.0);
            }
            ring(12.0, 14.8, 4.5);
            dot(12.0, 14.8, 1.5);
        }
        Kind::Cab => {
            outline(&[(3.5, 3.0), (20.5, 3.0), (20.5, 21.0), (3.5, 21.0)]);
            ring(12.0, 12.0, 6.0);
            dot(12.0, 12.0, 2.0);
        }
        Kind::Boost => {
            line(&[(5.5, 12.0), (12.0, 5.5), (18.5, 12.0)]);
            line(&[(5.5, 19.0), (12.0, 12.5), (18.5, 19.0)]);
        }
        Kind::Overdrive => curve(12.0, 7.5, &|x| (2.4 * sine(x)).tanh()),
        Kind::Distortion => line(&[
            (2.5, 12.0),
            (4.5, 5.0),
            (10.0, 5.0),
            (14.0, 19.0),
            (19.5, 19.0),
            (21.5, 12.0),
        ]),
        Kind::Fuzz => line(&[
            (2.5, 12.0),
            (2.5, 3.5),
            (12.0, 8.5),
            (12.0, 20.5),
            (21.5, 15.5),
            (21.5, 12.0),
        ]),
        Kind::Compressor => {
            line(&[(3.5, 12.0), (20.5, 12.0)]);
            for side in [-1.0, 1.0] {
                let y = |away: f32| 12.0 + side * away;
                line(&[(12.0, y(10.0)), (12.0, y(3.5))]);
                line(&[(8.5, y(7.0)), (12.0, y(3.5)), (15.5, y(7.0))]);
            }
        }
        Kind::Gate => line(&[
            (2.0, 12.0),
            (7.0, 12.0),
            (9.0, 4.0),
            (12.0, 20.0),
            (15.0, 4.0),
            (17.0, 12.0),
            (22.0, 12.0),
        ]),
        Kind::Equalizer => {
            for (x, y) in [(5.0, 15.0), (12.0, 8.0), (19.0, 13.0)] {
                line(&[(x, 3.0), (x, y - 2.5)]);
                line(&[(x, y + 2.5), (x, 21.0)]);
                ring(x, y, 2.5);
            }
        }
        // The peak that moves up and down the strings.
        Kind::Wah => curve(14.0, 9.0, &|x| {
            let peak = (-((x - 0.55) / 0.13).powi(2)).exp();
            peak - 0.6 * (1.0 / (1.0 + (-(x - 0.6) * 18.0).exp()))
        }),
        Kind::Chorus => {
            curve(9.0, 4.5, &sine);
            curve(15.0, 4.5, &sine);
        }
        // Notches in a row.
        Kind::Flanger => curve(18.0, 12.0, &|x| (x * TAU * 1.5).sin().abs()),
        Kind::Phaser => {
            ring(12.0, 12.0, 9.0);
            let points = (0..=20).map(|step| {
                let across = step as f32 / 20.0;
                at(3.0 + 18.0 * across, 12.0 - 4.5 * sine(across))
            });
            painter.line(points.collect(), stroke);
        }
        Kind::Tremolo => {
            for (x, half) in [
                (3.0, 2.0),
                (7.5, 5.5),
                (12.0, 9.0),
                (16.5, 5.5),
                (21.0, 2.0),
            ] {
                line(&[(x, 12.0 - half), (x, 12.0 + half)]);
            }
        }
        Kind::Delay => {
            for (x, height) in [(4.0, 16.0), (9.5, 11.0), (15.0, 6.5), (20.5, 3.0)] {
                line(&[(x, 20.0 - height), (x, 20.0)]);
            }
        }
        Kind::Reverb => {
            dot(4.5, 12.0, 2.0);
            for radius in [6.0, 11.0, 16.0] {
                let points = (0..=16).map(|step| {
                    let angle = (f32::from(step as u8) / 16.0 - 0.5) * TAU / 4.5;
                    at(4.5 + radius * angle.cos(), 12.0 + radius * angle.sin())
                });
                painter.line(points.collect(), stroke);
            }
        }
        Kind::Utility => paint_icon(painter, rect, Icon::Split, color),
    }
}
