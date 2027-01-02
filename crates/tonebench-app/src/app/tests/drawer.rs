//! Finding gear in the drawer: the list of sections and the panel beside it.

use eframe::egui::{MouseWheelSource, MouseWheelUnit, Rect, TouchPhase, accesskit::NodeId};

use super::{
    models::{add, capture_called, start_at},
    *,
};
use crate::app::offscreen::Harness;

/// The window size it was first meant for, one with room for all, and the
/// smallest there is, in points.
const USUAL: [u32; 2] = [1077, 644];
const ROOMY: [u32; 2] = [1360, 820];
const SMALLEST: [u32; 2] = [760, 480];

fn drawer(size: [u32; 2], effects: &[&str]) -> Harness {
    let mut harness = Harness::new(size, 1.0);
    harness.settle().unwrap();
    for id in effects {
        let effect = crate::app::effects::find(id).unwrap();
        let ctx = harness.ctx.clone();
        harness.shell.add_after_selection(&ctx, effect);
    }
    harness.settle().unwrap();
    harness
}

fn kinds() -> Vec<Kind> {
    let mut kinds: Vec<_> = crate::app::effects::all()
        .map(|effect| effect.kind)
        .chain([Kind::AmpCab])
        .collect();
    kinds.sort_unstable();
    kinds.dedup();
    kinds
}

fn rect(node: &Node) -> Rect {
    let bounds = node.bounds().unwrap();
    let min = pos2(bounds.x0 as f32, bounds.y0 as f32);
    Rect::from_min_max(min, pos2(bounds.x1 as f32, bounds.y1 as f32))
}

fn section_rect(harness: &Harness, kind: Kind) -> Rect {
    rect(section(harness, kind))
}

fn node<'a>(harness: &'a Harness, label: &str) -> Option<&'a Node> {
    let mut nodes = harness.nodes.iter().map(|(_, node)| node);
    nodes.find(|node| node.label() == Some(label) || node.value() == Some(label))
}

fn node_id(harness: &Harness, label: &str) -> NodeId {
    let mut nodes = harness.nodes.iter();
    let node = nodes.find(|(_, node)| node.label() == Some(label));
    node.unwrap().0
}

/// Everything listed in the second panel, from top to bottom.
fn listed(harness: &Harness) -> Vec<String> {
    let names: Vec<_> = crate::app::effects::all().map(|e| e.name).collect();
    let nodes = harness.nodes.iter().map(|(_, node)| node);
    let mut rows: Vec<_> = nodes
        .filter(|node| node.role() == Role::Button)
        .filter_map(|node| Some((rect(node).top(), node.label()?.to_owned())))
        .filter(|(_, label)| names.contains(&label.as_str()))
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|(_, label)| label).collect()
}

fn names_of(kind: Kind) -> usize {
    let effects = crate::app::effects::all();
    effects.filter(|effect| effect.kind == kind).count()
}

fn is_marked(harness: &Harness, kind: Kind) -> bool {
    section(harness, kind).toggled() == Some(Toggled::True)
}

fn wheel(harness: &mut Harness, at: Pos2, lines: f32) {
    harness.move_to(at);
    harness.frame();
    harness.event(Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, lines),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    harness.settle().unwrap();
}

/// Pointer over the rows of the second panel.
fn over_rows(size: [u32; 2]) -> Pos2 {
    let x = if size == SMALLEST { 200.0 } else { 400.0 };
    pos2(x, 300.0)
}

fn type_text(harness: &mut Harness, text: &str) {
    for letter in text.chars() {
        harness.event(Event::Text(letter.to_string()));
        harness.frame();
    }
    harness.settle().unwrap();
}

#[test]
fn all_sections_stay_in_sight_and_in_place_whatever_is_open() {
    for size in [USUAL, ROOMY] {
        let mut harness = drawer(size, &["gain"]);
        // No dashboard, which takes some of the height.
        harness.shell.selected = None;
        harness.settle().unwrap();
        let window = Rect::from_min_size(Pos2::ZERO, vec2(size[0] as f32, size[1] as f32));
        let places = |h: &Harness| -> Vec<_> {
            let kinds = kinds().into_iter();
            kinds.map(|kind| section_rect(h, kind)).collect()
        };
        let before = places(&harness);
        assert!(before.iter().all(|rect| window.contains_rect(*rect)));
        assert!(before.is_sorted_by(|a, b| a.bottom() <= b.top() + 0.1));
        assert!(listed(&harness).is_empty());
        for kind in kinds() {
            click_section(&mut harness, kind);
            assert_eq!(places(&harness), before, "{kind:?}");
            let marked: Vec<_> = kinds()
                .into_iter()
                .filter(|kind| is_marked(&harness, *kind))
                .collect();
            assert_eq!(marked, [kind]);
            // Only its own gear. Amps and cabs need a library.
            let expected = match kind {
                Kind::Amp | Kind::AmpCab | Kind::Cab => 0,
                _ => names_of(kind),
            };
            assert_eq!(listed(&harness).len(), expected, "{kind:?}");
        }
        // Beside the list, not over it, and the board is clear of both.
        click_section(&mut harness, Kind::Overdrive);
        let row = rect(node(&harness, "Overdrive").unwrap());
        assert!(row.left() >= before[0].right());
        let pedal = harness.shell.stage.block_rect(id(&harness, 0)).unwrap();
        assert!(pedal.left() > row.right(), "{pedal} {row}");
        // Once more closes it, and the board has its room back.
        click_section(&mut harness, Kind::Overdrive);
        assert!(listed(&harness).is_empty());
        assert!(!is_marked(&harness, Kind::Overdrive));
        let wider = harness.shell.stage.block_rect(id(&harness, 0)).unwrap();
        assert!(wider.left() < pedal.left() - 50.0, "{wider} {pedal}");
    }
}

#[test]
fn each_section_scrolls_on_its_own_and_remembers_how_far() {
    let mut harness = drawer(USUAL, &[]);
    click_section(&mut harness, Kind::Delay);
    let first = listed(&harness)[0].clone();
    let list = section_rect(&harness, Kind::Reverb);
    let top = |h: &Harness, name: &str| rect(node(h, name).unwrap()).top();
    let start = top(&harness, &first);
    wheel(&mut harness, over_rows(USUAL), -5.0);
    let scrolled = top(&harness, &first);
    assert!(scrolled < start - 100.0, "{scrolled} {start}");
    assert_eq!(section_rect(&harness, Kind::Reverb), list);

    click_section(&mut harness, Kind::Fuzz);
    assert_eq!(
        top(&harness, "Add fuzz model"),
        start,
        "another one starts at its top"
    );
    click_section(&mut harness, Kind::Delay);
    assert_eq!(top(&harness, &first), scrolled);
    // Also when nothing was open in between.
    click_section(&mut harness, Kind::Delay);
    click_section(&mut harness, Kind::Delay);
    assert_eq!(top(&harness, &first), scrolled);
}

#[test]
fn a_search_looks_everywhere_and_leads_back_to_what_was_open() {
    let mut harness = drawer(USUAL, &[]);
    click_section(&mut harness, Kind::Delay);
    wheel(&mut harness, over_rows(USUAL), -2.0);
    let place = |h: &Harness, name: &str| rect(node(h, name).unwrap());
    let before = (listed(&harness), place(&harness, "Tape Echo"));
    click(&mut harness, "Search gear");
    type_text(&mut harness, "tape");
    let found = listed(&harness);
    // From several sections, of which none is the open one now.
    assert!(found.contains(&"Tape Echo".to_owned()) && found.contains(&"Retro Tape".to_owned()));
    assert!(node(&harness, "In Delays & echoes").is_some());
    assert!(node(&harness, "In Reverbs").is_none());
    assert!(kinds().iter().all(|kind| !is_marked(&harness, *kind)));

    // Another search starts at its best match.
    let first = place(&harness, &found[0]).top();
    wheel(&mut harness, over_rows(USUAL), -9.0);
    assert!(place(&harness, &found[0]).top() < first);
    click(&mut harness, "Search gear");
    type_text(&mut harness, " echo");
    let found = listed(&harness);
    assert_eq!(place(&harness, &found[0]).top(), first);

    click(&mut harness, "Clear search");
    assert_eq!((listed(&harness), place(&harness, "Tape Echo")), before);
    assert!(is_marked(&harness, Kind::Delay));

    // A section is a way out of the results as well, also the one from before.
    for kind in [Kind::Delay, Kind::Reverb] {
        harness.shell.drawer.as_mut().unwrap().set_search("fuzz");
        harness.settle().unwrap();
        click_section(&mut harness, kind);
        assert!(is_marked(&harness, kind));
        assert_eq!(listed(&harness).len(), names_of(kind));
    }
}

#[test]
fn enter_takes_only_what_is_in_sight() {
    let mut harness = drawer(USUAL, &[]);
    click(&mut harness, "Search gear");
    key(&mut harness, Key::Enter);
    assert!(chain(&harness).is_empty() && harness.shell.take_dialog().is_none());
    click_section(&mut harness, Kind::Fuzz);
    let first = listed(&harness)[0].clone();
    click(&mut harness, "Search gear");
    key(&mut harness, Key::Enter);
    assert_eq!(harness.shell.session.chain()[0].effect.name, first);
    // Typed and entered within one frame.
    click(&mut harness, "Search gear");
    harness.event(Event::Text("shimmer".to_owned()));
    key(&mut harness, Key::Enter);
    assert_eq!(chain(&harness)[1..], ["shimmer"]);
}

#[test]
fn one_click_adds_one_pedal_and_leaves_the_section_open() {
    for size in [USUAL, SMALLEST] {
        let mut harness = drawer(size, &[]);
        for count in 1..=3 {
            click_gear(&mut harness, "Overdrive");
            assert_eq!(chain(&harness), vec!["overdrive"; count]);
            assert!(is_marked(&harness, Kind::Overdrive));
        }
        // What slides away cannot be hit any more.
        let row = find(&harness, "Overdrive");
        let at = section_rect(&harness, Kind::Overdrive).center();
        press(&mut harness, at);
        harness.button(at, false);
        harness.frame();
        harness.frame();
        assert!(node(&harness, "Overdrive").is_some(), "it is closing");
        press(&mut harness, row);
        release(&mut harness, row);
        assert_eq!(chain(&harness).len(), 3);
        assert!(listed(&harness).is_empty());
    }
}

#[test]
fn gear_is_dragged_out_of_the_second_panel() {
    for size in [USUAL, SMALLEST] {
        let mut harness = drawer(size, &[]);
        let row = gear(&mut harness, "Overdrive");
        // Over the list and the panel itself is not on the board.
        for (to, expected) in [
            (section_rect(&harness, Kind::Cab).center(), 0),
            (row + vec2(30.0, 60.0), 0),
            (pos2(size[0] as f32 - 150.0, 300.0), 1),
        ] {
            press(&mut harness, row);
            drag(&mut harness, row, to);
            let (_, on_board) = harness.shell.stage.carried().unwrap();
            assert_eq!(on_board, expected == 1);
            release(&mut harness, to);
            assert_eq!(chain(&harness).len(), expected, "{to}");
        }
        assert!(is_marked(&harness, Kind::Overdrive));
    }
}

#[test]
fn a_swap_goes_straight_to_the_section_of_the_block() {
    for size in [USUAL, SMALLEST] {
        let mut harness = drawer(size, &["reverb"]);
        click_section(&mut harness, Kind::Wah);
        key(&mut harness, Key::S);
        find(&harness, "Replaces Reverb");
        // In sight, however far down the list it is.
        let window = Rect::from_min_size(Pos2::ZERO, vec2(size[0] as f32, size[1] as f32));
        assert!(window.contains(section_rect(&harness, Kind::Reverb).center()));
        assert!(is_marked(&harness, Kind::Reverb));
        let others = listed(&harness);
        assert!(
            !others.contains(&"Reverb".to_owned()) && others.len() == names_of(Kind::Reverb) - 1
        );
        // Another kind is one click away.
        click_section(&mut harness, Kind::Delay);
        find(&harness, "Replaces Reverb");
        let first = listed(&harness)[0].clone();
        click(&mut harness, &first);
        assert_eq!(chain(&harness).len(), 1);
        assert_eq!(harness.shell.session.chain()[0].effect.name, first);
        assert!(harness.shell.drawer.is_none());
    }
}

#[test]
fn a_narrow_window_keeps_the_sections_as_icons() {
    let mut harness = drawer(SMALLEST, &["gain"]);
    let full = section_rect(&harness, Kind::Amp);
    click_section(&mut harness, Kind::Fuzz);
    let slim = section_rect(&harness, Kind::Amp);
    assert!(slim.width() < full.width() / 3.0, "{slim} {full}");
    assert_eq!(
        slim.y_range(),
        full.y_range(),
        "nothing moves under the pointer"
    );
    assert_eq!(listed(&harness).len(), names_of(Kind::Fuzz));
    let row = rect(node(&harness, "Fuzz").unwrap());
    let pedal = harness.shell.stage.block_rect(id(&harness, 0)).unwrap();
    assert!(row.left() >= slim.right() && row.right() < pedal.left());
    assert!(pedal.right() < SMALLEST[0] as f32);

    // Swaps, and both ways back.
    click_section(&mut harness, Kind::Wah);
    assert_eq!(listed(&harness).len(), names_of(Kind::Wah));
    click(&mut harness, "Close section");
    assert_eq!(section_rect(&harness, Kind::Amp), full);
    click_section(&mut harness, Kind::Wah);
    click_section(&mut harness, Kind::Wah);
    assert_eq!(section_rect(&harness, Kind::Amp), full);

    // The search moves over to the results while it is being typed.
    click(&mut harness, "Search gear");
    type_text(&mut harness, "shimmer");
    assert_eq!(harness.shell.drawer.as_ref().unwrap().search(), "shimmer");
    assert!(listed(&harness).contains(&"Shimmer".to_owned()));
    for _ in 0.."shimmer".len() {
        key(&mut harness, Key::Backspace);
    }
    assert_eq!(section_rect(&harness, Kind::Amp), full);
    type_text(&mut harness, "hall");
    assert_eq!(harness.shell.drawer.as_ref().unwrap().search(), "hall");
}

#[test]
fn sections_and_gear_are_reached_from_the_keyboard() {
    for size in [USUAL, SMALLEST] {
        let mut harness = drawer(size, &[]);
        click(&mut harness, "Search gear");
        // On from the search: the first section, then the one below it.
        let wahs = 1 + kinds().iter().position(|kind| *kind == Kind::Wah).unwrap();
        for _ in 0..wahs {
            key(&mut harness, Key::Tab);
        }
        key(&mut harness, Key::Enter);
        assert!(is_marked(&harness, Kind::Wah));
        // It still has the keyboard, so the same key closes it.
        key(&mut harness, Key::Enter);
        assert!(!is_marked(&harness, Kind::Wah));
        key(&mut harness, Key::Enter);
        let mut presses = 0;
        while chain(&harness).is_empty() {
            presses += 1;
            assert!(presses < 40, "never got to the gear");
            key(&mut harness, Key::Tab);
            let focused = harness.ctx.memory(|memory| memory.focused());
            let on_row = harness.nodes.iter().any(|(node_id, node)| {
                Some(*node_id) == focused.map(|id| id.accesskit_id())
                    && listed(&harness)
                        .iter()
                        .any(|name| node.label() == Some(name))
            });
            if on_row {
                key(&mut harness, Key::Enter);
            }
        }
        assert_eq!(chain(&harness).len(), 1);
        // From the search, Escape closes all of it.
        click(&mut harness, "Search gear");
        key(&mut harness, Key::Escape);
        assert!(harness.shell.drawer.is_none());
    }
}

#[test]
fn closing_a_section_from_the_keyboard_goes_back_to_its_name() {
    let mut harness = drawer(USUAL, &[]);
    click_section(&mut harness, Kind::Fuzz);
    let id = node_id(&harness, "Close section");
    let is_there = |h: &Harness| {
        let focused = h.ctx.memory(|memory| memory.focused());
        focused.map(|focused| focused.accesskit_id()) == Some(id)
    };
    for _ in 0..80 {
        if !is_there(&harness) {
            key(&mut harness, Key::Tab);
        }
    }
    assert!(is_there(&harness));
    key(&mut harness, Key::Enter);
    assert!(!is_marked(&harness, Kind::Fuzz));
    key(&mut harness, Key::Enter);
    assert!(is_marked(&harness, Kind::Fuzz));
}

#[test]
fn a_new_model_and_the_one_in_use_are_scrolled_to() {
    let (root, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut harness = start_at(root.path(), &[], USUAL.map(|side| side * 2));
    let bottom = harness.ctx.content_rect().bottom();
    let in_sight = |h: &Harness, name: &str| {
        let row = rect(node(h, name).unwrap());
        row.top() > 100.0 && row.bottom() <= bottom
    };
    let name = |index| format!("Zebra {}", "z".repeat(index));
    let many: Vec<_> = (1..=12)
        .map(|index| capture_called(elsewhere.path(), &format!("{}.nam", name(index))))
        .collect();
    add(&mut harness, "Add amp model", &many);
    click_section(&mut harness, Kind::Reverb);
    let last = capture_called(elsewhere.path(), "Zz last.nam");
    let ctx = harness.ctx.clone();
    harness
        .shell
        .add_models(&ctx, vec![(last, None, Purpose::List)]);
    harness.settle().unwrap();
    assert!(is_marked(&harness, Kind::Amp));
    assert!(in_sight(&harness, "Zz last") && !in_sight(&harness, "British Crunch"));

    // Goes back up to the amp that is to be swapped.
    let amp = find(&harness, &name(12));
    press(&mut harness, amp);
    release(&mut harness, amp);
    let block = id(&harness, 0);
    key(&mut harness, Key::G);
    harness.shell.selected = Some(block);
    key(&mut harness, Key::F);
    assert!(in_sight(&harness, &format!("Remove {}", name(12))));
}

#[test]
fn it_opens_in_a_moment_and_then_rests() {
    let mut harness = drawer(ROOMY, &[]);
    let at = section_rect(&harness, Kind::Wah).center();
    let open = |harness: &mut Harness| {
        press(harness, at);
        harness.button(at, false);
        let left = |h: &Harness| node(h, "Close section").map(|node| rect(node).left());
        harness.frame();
        harness.frame();
        let first = left(harness).unwrap();
        harness.settle().unwrap();
        (first, left(harness).unwrap())
    };
    let (first, last) = open(&mut harness);
    assert!(first < last - 20.0, "{first} {last}");
    for _ in 0..200 {
        harness.frame();
    }
    assert_eq!(harness.repaint, Duration::MAX);
    release(&mut harness, at);
    click_section(&mut harness, Kind::Wah);
    harness.shell.stage.set_reduced_motion(true);
    let (first, last) = open(&mut harness);
    assert_eq!(first, last);
}

/// Draws the drawer into PNG files, to be looked at.
#[test]
#[ignore = "needs a graphics device, and a folder in TONEBENCH_PICTURES"]
fn pictures() {
    use crate::app::offscreen::{Gpu, save};
    let out = PathBuf::from(std::env::var_os("TONEBENCH_PICTURES").unwrap());
    for (name, points) in [("usual", USUAL), ("roomy", ROOMY), ("smallest", SMALLEST)] {
        let root = tempfile::tempdir().unwrap();
        let size = points.map(|side| (side as f32 * SCALE).round() as u32);
        let gpu = Gpu::new(size, SCALE).unwrap();
        let rig = ["compressor", "emerald", "delay", "reverb"];
        let mut harness = start_at(root.path(), &rig, size);
        let draw = |harness: &mut Harness, what: &str| {
            save(&gpu, harness, &out.join(format!("{name}-{what}.png"))).unwrap();
        };
        draw(&mut harness, "1-sections");
        let row = section_rect(&harness, Kind::Overdrive).center();
        press(&mut harness, row);
        harness.button(row, false);
        for _ in 0..7 {
            harness.frame();
        }
        draw(&mut harness, "2-opening");
        harness.settle().unwrap();
        let row = section_rect(&harness, Kind::Delay).center();
        harness.move_to(row);
        harness.settle().unwrap();
        draw(&mut harness, "3-overdrives");
        click_section(&mut harness, Kind::Amp);
        let row = find(&harness, "British Crunch");
        harness.move_to(row);
        harness.settle().unwrap();
        draw(&mut harness, "4-amps");
        click_section(&mut harness, Kind::AmpCab);
        draw(&mut harness, "4-amps-with-cabs");
        click_section(&mut harness, Kind::Amp);
        harness.shell.drawer.as_mut().unwrap().set_search("tape");
        harness.settle().unwrap();
        draw(&mut harness, "5-search");
        harness.shell.drawer.as_mut().unwrap().set_search("xyz");
        harness.settle().unwrap();
        draw(&mut harness, "6-nothing");
        harness.shell.drawer.as_mut().unwrap().set_search("");
        harness.settle().unwrap();
        click(&mut harness, "British Crunch");
        let own = harness.shell.selected.unwrap();
        wait_until(&mut harness, "amp", |h| {
            h.shell.session.file_status(own) == Some(FileStatus::Ready)
        });
        key(&mut harness, Key::F);
        draw(&mut harness, "7-swap");
        key(&mut harness, Key::Escape);
        harness.shell.selected = Some(own);
        key(&mut harness, Key::L);
        draw(&mut harness, "8-parallel");
        key(&mut harness, Key::Escape);
        key(&mut harness, Key::G);
        let row = gear(&mut harness, "Emerald");
        press(&mut harness, row);
        let clear = pos2(points[0] as f32 - 180.0, points[1] as f32 * 0.6);
        drag(&mut harness, row, clear);
        draw(&mut harness, "9-dragging");
        key(&mut harness, Key::Escape);
        release(&mut harness, clear);
    }
}
