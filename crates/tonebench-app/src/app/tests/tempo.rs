//! Tapping and choosing note lengths where a player finds them: under a pedal, in
//! the dashboard and next to a knob.

use std::path::PathBuf;

use super::*;
use crate::app::notes::Note;

const USUAL: [u32; 2] = [1360, 820];
/// The smallest window.
const SMALL: [u32; 2] = [760, 480];

/// A window with a chain that sees nothing selected, and the drawer closed.
fn window(size: [u32; 2], effects: &[&str]) -> Harness {
    let mut harness = Harness::new(size, 1.0);
    harness.settle().unwrap();
    key(&mut harness, Key::G);
    let ctx = harness.ctx.clone();
    for id in effects {
        let effect = crate::app::effects::find(id).unwrap();
        harness.shell.add_after_selection(&ctx, effect);
    }
    harness.shell.selected = None;
    harness.settle().unwrap();
    harness
}

fn follow(harness: &mut Harness, index: usize, param: usize, note: &str) {
    let id = id(harness, index);
    let note: Note = note.parse().unwrap();
    harness.shell.session.set_note(id, param, Some(note));
}

/// Draws the controls into PNG files, to be looked at.
#[test]
#[ignore = "needs a graphics device, and a folder in TONEBENCH_PICTURES"]
fn pictures() {
    use crate::app::offscreen::{Gpu, save};
    let out = PathBuf::from(std::env::var_os("TONEBENCH_PICTURES").unwrap());
    let picture = |name: &str, size: [u32; 2], effects: &[&str], act: &dyn Fn(&mut Harness)| {
        let mut harness = window(size, effects);
        let gpu = Gpu::new(size, 1.0).unwrap();
        act(&mut harness);
        harness.settle().unwrap();
        // On the beat.
        let beat = |harness: &Harness| {
            let uses = harness.shell.session.uses_tempo();
            !uses || harness.shell.tempo.light > 0.9
        };
        for _ in 0..200 {
            if beat(&harness) {
                break;
            }
            harness.frame();
        }
        save(&gpu, &mut harness, &out.join(format!("{name}.png"))).unwrap();
    };
    let select = |index: usize| {
        move |harness: &mut Harness| harness.shell.selected = Some(id(harness, index))
    };
    let nothing = |_: &mut Harness| {};
    let delays = ["delay", "digital", "ping_pong", "dual_delay", "reverse"];
    picture("delays", USUAL, &delays, &|h| {
        follow(h, 0, 0, "1/8.");
        follow(h, 1, 0, "1/4");
        follow(h, 3, 0, "1/8.");
        follow(h, 3, 1, "1/4");
    });
    let classics = ["capstan", "parabola", "ridgeline", "stillwater"];
    picture("classics", USUAL, &classics, &|h| {
        follow(h, 0, 0, "1/8.");
        follow(h, 2, 0, "1/8T");
    });
    picture(
        "tremolos",
        USUAL,
        &["tremolo", "vibrato", "firefly", "chorus"],
        &nothing,
    );
    for (name, size) in [("usual", USUAL), ("small", SMALL)] {
        picture(
            &format!("dual-{name}"),
            size,
            &["gain", "dual_delay", "hall"],
            &|h| {
                follow(h, 1, 0, "1/8.");
                select(1)(h);
            },
        );
        picture(
            &format!("tape-{name}"),
            size,
            &["gain", "delay", "hall"],
            &select(1),
        );
        picture(
            &format!("parabola-{name}"),
            size,
            &["gain", "parabola", "hall"],
            &|h| {
                follow(h, 1, 0, "1/16T");
                select(1)(h);
            },
        );
        picture(
            &format!("chorus-{name}"),
            size,
            &["gain", "chorus", "hall"],
            &select(1),
        );
        picture(
            &format!("still-{name}"),
            size,
            &["gain", "stillwater", "hall"],
            &select(1),
        );
        picture(
            &format!("chooser-{name}"),
            size,
            &["gain", "dual_delay", "hall"],
            &|h| {
                follow(h, 1, 0, "1/8.");
                h.settle().unwrap();
                click(
                    h,
                    "Note length of Dual Delay, Left 1/8 dotted, Right 500 ms",
                );
            },
        );
        picture(
            &format!("more-{name}"),
            size,
            &["gain", "delay", "hall"],
            &|h| {
                select(1)(h);
                h.settle().unwrap();
                click(h, "More notes");
            },
        );
        picture(&format!("large-{name}"), size, &["delay"], &|h| {
            let middle = h.shell.board_area.center();
            h.shell
                .stage
                .view
                .zoom_to(if size == SMALL { 60.0 } else { 100.0 }, middle, false);
            select(0)(h);
            h.settle().unwrap();
            let knob = h.shell.stage.knob_rect(id(h, 0), 0).unwrap().center();
            press(h, knob);
            release(h, knob);
        });
    }
    let many = [
        "compressor",
        "emerald",
        "delay",
        "overdrive",
        "chorus",
        "phaser",
        "ridgeline",
        "dual_delay",
        "hall",
        "shimmer",
        "tremolo",
        "digital",
    ];
    picture("many", USUAL, &many, &|h| follow(h, 7, 0, "1/8."));
    picture("many-small", SMALL, &many, &|h| follow(h, 7, 0, "1/8."));
}
