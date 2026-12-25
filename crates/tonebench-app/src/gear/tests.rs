use glam::{Vec2, Vec3};
use tonebench_dsp::{Descriptor, Effect, ParamSpec, Taper, effects, find_effect};

use super::builder::text_width;
use super::{build, face};
use crate::scene::{Face, Finish, Part, PartKind};

const IDS: [&str; 18] = [
    "gain",
    "eq",
    "gate",
    "compressor",
    "overdrive",
    "distortion",
    "fuzz",
    "chorus",
    "phaser",
    "flanger",
    "tremolo",
    "wah",
    "delay",
    "reverb",
    "nam",
    "cab",
    "octaver",
    "something_else",
];
/// Empty border every control and label must respect.
const MARGIN: f32 = 3.0;

struct Silent;

impl Effect for Silent {
    fn set_param(&mut self, _index: usize, _value: f32) {}
    fn reset(&mut self) {}
    fn process(&mut self, _left: &mut [f32], _right: &mut [f32]) {}
}

fn synthetic(id: &'static str, name: &'static str, names: &[&'static str]) -> Descriptor {
    let params: Vec<_> = names
        .iter()
        .map(|name| ParamSpec {
            id: name,
            name,
            unit: "",
            min: 0.0,
            max: 1.0,
            default: 0.5,
            taper: Taper::Linear,
        })
        .collect();
    Descriptor {
        id,
        name,
        params: params.leak(),
        create: |_| Box::new(Silent),
    }
}

/// Every effect with every number of parameters, with short and long names.
fn check_all(check: impl Fn(&Face, &Descriptor, &str)) {
    let long = [
        "Threshold",
        "Sensitivity",
        "Q",
        "Low Frequency",
        "Mix",
        "Feedback",
        "MMMMMMMM",
        "Pre Delay",
        "Level",
        "Modulation Depth",
        "Attack",
        "High Cut",
    ];
    let short = ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L"];
    for effect in effects() {
        check(face(effect), effect, effect.id);
    }
    for id in IDS {
        for count in 1..=12 {
            for (title, names) in [("Wah", short), ("Stereo Modulated Something", long)] {
                let effect = synthetic(id, title, &names[..count]);
                let context = format!("{id}, {title}, {count} parameters");
                check(&build(&effect), &effect, &context);
            }
        }
    }
}

/// Half the size of the area a control or label occupies, and whether it is
/// round. Panels have none.
fn footprint(part: &Part) -> Option<(Vec2, bool)> {
    match &part.kind {
        PartKind::Knob { radius, .. } => Some((Vec2::splat(*radius), true)),
        // Including the nut and the bezel.
        PartKind::Footswitch { radius } => Some((Vec2::splat(radius * 1.45), true)),
        PartKind::Led { radius, .. } => Some((Vec2::splat(radius + 0.8), true)),
        PartKind::Screw { radius, .. } => Some((Vec2::splat(*radius), true)),
        PartKind::Label {
            text, cap_height, ..
        } => Some((
            Vec2::new(text_width(text, *cap_height), *cap_height) / 2.0,
            false,
        )),
        // Printing and inlays are flush; panels are not.
        PartKind::Plate { size, height, .. } if *height == 0.0 => Some((*size / 2.0, false)),
        PartKind::Plate { .. } | PartKind::Jack { .. } => None,
    }
}

/// Distance between the footprints of two parts; negative if they overlap.
fn gap(a: &Part, b: &Part) -> Option<f32> {
    let ((half_a, round_a), (half_b, round_b)) = (footprint(a)?, footprint(b)?);
    // Shrink round shapes to a point and add their radius back afterwards.
    let core = |half: Vec2, round| {
        if round {
            (Vec2::ZERO, half.x)
        } else {
            (half, 0.0)
        }
    };
    let ((core_a, radius_a), (core_b, radius_b)) = (core(half_a, round_a), core(half_b, round_b));
    let apart = (a.center - b.center).abs() - core_a - core_b;
    let distance = apart.max(Vec2::ZERO).length() + apart.max_element().min(0.0);
    Some(distance - radius_a - radius_b)
}

fn color(finish: Finish) -> Vec3 {
    match finish {
        Finish::PowderCoat(c)
        | Finish::MetalFlake(c)
        | Finish::BrushedMetal(c)
        | Finish::Tolex(c)
        | Finish::GrilleCloth(c) => c,
    }
}

/// WCAG 2 contrast ratio.
fn contrast(a: Vec3, b: Vec3) -> f32 {
    let luminance = |c: Vec3| c.dot(Vec3::new(0.2126, 0.7152, 0.0722)) + 0.05;
    let (a, b) = (luminance(a), luminance(b));
    a.max(b) / a.min(b)
}

#[test]
fn has_every_control_exactly_once() {
    check_all(|face, effect, context| {
        let count =
            |test: fn(&PartKind) -> bool| face.parts.iter().filter(|part| test(&part.kind)).count();
        assert_eq!(count(|k| matches!(k, PartKind::Footswitch { .. })), 1);
        assert_eq!(count(|k| matches!(k, PartKind::Led { .. })), 1);
        assert_eq!(count(|k| matches!(k, PartKind::Jack { output: true })), 1);
        assert_eq!(count(|k| matches!(k, PartKind::Jack { output: false })), 1);

        let mut params: Vec<_> = face
            .parts
            .iter()
            .filter_map(|part| match part.kind {
                PartKind::Knob { param, .. } => Some(param),
                _ => None,
            })
            .collect();
        params.sort_unstable();
        assert!(params.into_iter().eq(0..effect.params.len()), "{context}");
    });
}

#[test]
fn jacks_line_up_across_the_board() {
    let height = |face: &Face| {
        let mut jacks = face.parts.iter().filter_map(|part| match part.kind {
            PartKind::Jack { output } => Some((output, part.center)),
            _ => None,
        });
        let (input, output) = (jacks.next().expect("input"), jacks.next().expect("output"));
        assert_eq!(input, (false, Vec2::new(-face.size.x / 2.0, output.1.y)));
        assert_eq!(output.1.x, face.size.x / 2.0);
        output.1.y
    };
    let expected = height(face(find_effect("gain").expect("built in")));
    check_all(|face, _, context| assert_eq!(height(face), expected, "{context}"));
}

#[test]
fn nothing_overlaps_or_leaves_the_enclosure() {
    check_all(|face, _, context| {
        for (i, part) in face.parts.iter().enumerate() {
            if let PartKind::Plate { size, .. } = part.kind {
                let reach = part.center.abs() + size / 2.0;
                assert!(
                    reach.cmple(face.size / 2.0 - 2.0).all(),
                    "{context}: {part:?}"
                );
            }
            let Some((half, _)) = footprint(part) else {
                continue;
            };
            let reach = part.center.abs() + half;
            let limit = face.size / 2.0 - MARGIN;
            assert!(reach.cmple(limit).all(), "{context}: {part:?} outside");
            for other in &face.parts[i + 1..] {
                let gap = gap(part, other).unwrap_or(f32::MAX);
                assert!(gap > 0.1, "{context}: {gap} between {part:?} and {other:?}");
            }
        }
    });
}

#[test]
fn fingers_fit_between_knobs() {
    check_all(|face, _, context| {
        let knobs: Vec<_> = face
            .parts
            .iter()
            .filter(|part| matches!(part.kind, PartKind::Knob { .. }))
            .collect();
        for (i, a) in knobs.iter().enumerate() {
            for b in &knobs[i + 1..] {
                let centers = a.center.distance(b.center);
                assert!(centers >= 18.0, "{context}: knobs {centers} mm apart");
                assert!(gap(a, b).expect("knobs") >= 5.5, "{context}");
            }
        }
    });
}

#[test]
fn labels_are_readable() {
    check_all(|face, _, context| {
        for (i, part) in face.parts.iter().enumerate() {
            let PartKind::Label { ink, text, .. } = &part.kind else {
                continue;
            };
            let (half, _) = footprint(part).expect("labels have a size");
            // The label must lie completely on whatever is directly below it.
            let mut background = face.finish;
            for below in face.parts[..i].iter().rev() {
                let PartKind::Plate { size, finish, .. } = below.kind else {
                    continue;
                };
                let offset = (part.center - below.center).abs();
                if (offset + half).cmple(size / 2.0).all() {
                    background = finish;
                    break;
                }
                let apart = (offset - half).cmpge(size / 2.0).any();
                assert!(apart, "{context}: {text} crosses an edge");
            }
            let contrast = contrast(*ink, color(background));
            assert!(contrast >= 4.5, "{context}: {text} has contrast {contrast}");
        }
    });
}

#[test]
fn equaliser_reads_from_low_to_high() {
    let effect = find_effect("eq").expect("built in");
    let knob = |id: &str| {
        let index = effect.params.iter().position(|p| p.id == id);
        let part = face(effect)
            .parts
            .iter()
            .find(|part| matches!(part.kind, PartKind::Knob { param, .. } if Some(param) == index));
        part.expect("every parameter has a knob").center
    };
    let ordered = |ids: &[&str]| {
        let row: Vec<_> = ids.iter().map(|id| knob(id)).collect();
        assert!(row.windows(2).all(|w| w[0].x < w[1].x && w[0].y == w[1].y));
        row[0].y
    };
    let gains = ordered(&["low_gain", "mid_gain", "high_gain"]);
    let frequencies = ordered(&["low_cut", "low_freq", "mid_freq", "high_freq", "high_cut"]);
    assert!(gains < frequencies);
}

#[test]
fn designs_are_stable_and_distinct() {
    for effect in effects() {
        assert!(std::ptr::eq(face(effect), face(effect)));
    }
    let finish = |id| build(&synthetic(id, "Name", &["A"])).finish;
    assert_eq!(finish("something_else"), finish("something_else"));
    // All but the amp and its matching cabinet, and unknown effects.
    for (i, a) in IDS[..14].iter().enumerate() {
        for b in &IDS[i + 1..15] {
            assert_ne!(finish(a), finish(b), "{a} and {b}");
        }
    }
}
