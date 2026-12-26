use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use glam::{Vec2, Vec3};
use tonebench_dsp::{Descriptor, Effect, ParamSpec, Taper, effects, find_effect};
use tonebench_engine::{SPLIT, Side};

use super::builder::text_width;
use super::{build, face, lane_color, merge_face};
use crate::scene::{Face, Finish, Font, Part, PartKind};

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
        kind: tonebench_dsp::Kind::Utility,
        about: "",
        inspired_by: None,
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
    for effect in effects().chain(&tonebench_captures::EFFECTS) {
        check(face(effect), effect, effect.id);
    }
    for look in super::Look::all() {
        let mut captures = tonebench_captures::EFFECTS.iter();
        let effect = captures.find(|e| e.id == look.effect_id()).unwrap();
        check(super::captured_face(effect, look), effect, look.id());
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

/// All of [`check_all`] and the two boxes of a split.
fn check_everything(check: impl Fn(&Face, &str)) {
    check(face(&SPLIT), "splitter");
    check(merge_face(), "merger");
    check_all(|face, _, context| check(face, context));
}

/// Half the size of the area a control or label occupies, and whether it is
/// round. Panels have none.
fn footprint(part: &Part) -> Option<(Vec2, bool)> {
    match &part.kind {
        PartKind::Knob { radius, .. } => Some((Vec2::splat(*radius), true)),
        PartKind::Toggle { radius, .. } => Some((Vec2::splat(*radius), true)),
        // Including the nut and the bezel.
        PartKind::Footswitch { radius } | PartKind::TapSwitch { radius } => {
            Some((Vec2::splat(radius * 1.45), true))
        }
        PartKind::Led { radius, .. } => Some((Vec2::splat(radius + 0.8), true)),
        PartKind::Screw { radius, .. } => Some((Vec2::splat(*radius), true)),
        PartKind::Label {
            text,
            cap_height,
            font,
            ..
        } => {
            let width = match font {
                Font::Plain | Font::Bold => text_width(text, *cap_height),
                _ => title_width(text, *cap_height, *font),
            };
            Some((Vec2::new(width, *cap_height) / 2.0, false))
        }
        // Printing and inlays are flush; panels are not.
        PartKind::Plate { size, height, .. } if *height == 0.0 => Some((*size / 2.0, false)),
        // Traces run below the controls they lead to.
        PartKind::Plate { .. } | PartKind::Trace { .. } | PartKind::Jack { .. } => None,
    }
}

/// Measures each title once, because drawing its letters takes a while.
fn title_width(text: &str, cap_height: f32, font: Font) -> f32 {
    static WIDTHS: Mutex<BTreeMap<(String, u32, u8), f32>> = Mutex::new(BTreeMap::new());
    *(WIDTHS.lock().unwrap_or_else(PoisonError::into_inner))
        .entry((text.to_owned(), cap_height.to_bits(), font as u8))
        .or_insert_with(|| crate::render::text_width(text, cap_height, font))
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
                PartKind::Knob { param, .. } | PartKind::Toggle { param, .. } => Some(param),
                _ => None,
            })
            .collect();
        params.sort_unstable();
        assert!(params.into_iter().eq(0..effect.params.len()), "{context}");
    });
}

/// A misspelled parameter would otherwise only show as a plain pedal.
#[test]
fn every_effect_has_a_design_of_its_own() {
    let plain: Vec<_> = effects()
        .filter(|effect| super::pedals::face(effect).is_none())
        .map(|effect| effect.id)
        .collect();
    assert_eq!(plain, Vec::<&str>::new());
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
    check_everything(|face, context| {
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
    check_everything(|face, context| {
        let knobs: Vec<_> = face
            .parts
            .iter()
            .filter(|part| matches!(part.kind, PartKind::Knob { .. } | PartKind::Toggle { .. }))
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
    check_everything(|face, context| {
        for (i, part) in face.parts.iter().enumerate() {
            let PartKind::Label { ink, text, .. } = &part.kind else {
                continue;
            };
            let (half, _) = footprint(part).expect("labels have a size");
            // What is on art is measured as drawn, in `tests/render.rs`.
            let mut on_art = face.art.is_some();
            // The label must lie completely on whatever is directly below it.
            let mut background = face.finish;
            for below in face.parts[..i].iter().rev() {
                let PartKind::Plate { size, finish, .. } = below.kind else {
                    continue;
                };
                let offset = (part.center - below.center).abs();
                if (offset + half).cmple(size / 2.0).all() {
                    background = finish;
                    on_art = false;
                    break;
                }
                let apart = (offset - half).cmpge(size / 2.0).any();
                assert!(apart, "{context}: {text} crosses an edge");
            }
            let contrast = contrast(*ink, color(background));
            assert!(
                on_art || contrast >= 4.5,
                "{context}: {text} has contrast {contrast}"
            );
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

/// Jacks on one side, top to bottom.
fn jacks(face: &Face, wanted: bool) -> Vec<Vec2> {
    let mut found: Vec<_> = face
        .parts
        .iter()
        .filter(|part| matches!(part.kind, PartKind::Jack { output } if output == wanted))
        .map(|part| part.center)
        .collect();
    found.sort_by(|a, b| a.y.total_cmp(&b.y));
    found
}

#[test]
fn split_boxes_mirror_each_other() {
    let (splitter, merger) = (face(&SPLIT), merge_face());
    let edge = |face: &Face| face.size.x / 2.0;
    assert_eq!(jacks(splitter, false), [Vec2::new(-edge(splitter), 0.0)]);
    assert_eq!(jacks(merger, true), [Vec2::new(edge(merger), 0.0)]);
    let [outputs, inputs] = [jacks(splitter, true), jacks(merger, false)];
    assert_eq!((outputs.len(), inputs.len()), (2, 2));
    for (output, input) in outputs.iter().zip(&inputs) {
        assert_eq!((output.x, input.x), (edge(splitter), -edge(merger)));
        assert_eq!(output.y, input.y);
    }
    // Plugs and fingers need room between the lanes.
    assert!(inputs[1].y - inputs[0].y >= 40.0);
}

#[test]
fn only_the_merger_has_the_controls_of_a_split() {
    let controls = |face: &Face| {
        let mut knobs = Vec::new();
        let mut toggles = Vec::new();
        let (mut switches, mut lamps) = (0, 0);
        for part in &face.parts {
            match part.kind {
                PartKind::Knob { param, .. } => knobs.push(SPLIT.params[param].id),
                PartKind::Toggle { param, .. } => toggles.push(SPLIT.params[param].id),
                PartKind::Footswitch { .. } => switches += 1,
                PartKind::Led { .. } => lamps += 1,
                _ => {}
            }
        }
        knobs.sort_unstable();
        (knobs, toggles, switches, lamps)
    };
    assert_eq!(controls(face(&SPLIT)), (vec![], vec![], 0, 0));
    let knobs = vec!["level_a", "level_b", "pan_a", "pan_b"];
    assert_eq!(controls(merge_face()), (knobs, vec!["invert_b"], 1, 1));
}

#[test]
fn each_lane_is_drawn_from_its_jack_through_its_controls() {
    let merger = merge_face();
    let lanes = |face: &'static Face, output| {
        let jacks = jacks(face, output);
        [Side::A, Side::B].map(|side| {
            let trace = face.parts.iter().find_map(|part| match &part.kind {
                PartKind::Trace { points, color, .. } if *color == lane_color(side) => {
                    Some(points.iter().map(|p| part.center + *p).collect::<Vec<_>>())
                }
                _ => None,
            });
            let trace = trace.expect("a line in the lane's colour");
            assert_eq!(trace[0], jacks[side as usize]);
            trace
        })
    };
    for [a, b] in [lanes(face(&SPLIT), true), lanes(merger, false)] {
        assert_eq!(a.last(), b.last());
    }
    let through = lanes(merger, false);
    for part in &merger.parts {
        let (PartKind::Knob { param, .. } | PartKind::Toggle { param, .. }) = part.kind else {
            continue;
        };
        let lane = usize::from(SPLIT.params[param].id.ends_with("_b"));
        // The first piece of the line is the straight one.
        let [from, to, ..] = through[lane][..] else {
            panic!("too short");
        };
        assert!(from.x < part.center.x && part.center.x < to.x, "{part:?}");
        assert_eq!(part.center.y, from.y);
    }
}

#[test]
fn only_real_switches_are_toggles() {
    let toggles = |face: &Face| -> Vec<usize> {
        let param = |part: &Part| match part.kind {
            PartKind::Toggle { param, .. } => Some(param),
            _ => None,
        };
        face.parts.iter().filter_map(param).collect()
    };
    let nam = &tonebench_captures::EFFECTS[0];
    let names: Vec<_> = toggles(face(nam))
        .iter()
        .map(|i| nam.params[*i].id)
        .collect();
    assert_eq!(names, ["normalize"]);
    for effect in effects() {
        let switches = effect.params.iter().enumerate();
        let switches: Vec<_> = switches
            .filter(|(_, spec)| super::is_switch(spec))
            .map(|(i, _)| i)
            .collect();
        assert_eq!(toggles(face(effect)), switches, "{}", effect.id);
    }
}
