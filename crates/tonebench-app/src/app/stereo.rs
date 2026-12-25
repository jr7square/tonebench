//! Works out where in a chain left and right differ, to draw two cables there.

use tonebench_engine::{Lane, Side};

use super::{lanes::Routed as _, session::Block};

/// Whether the signal is stereo at the input and the output of every block. The
/// guitar is mono. `is_wide` tells whether a block's file has two channels.
pub fn signals(chain: &[Block], is_wide: impl Fn(&Block) -> bool) -> Vec<[bool; 2]> {
    let mut found = vec![[false; 2]; chain.len()];
    follow(chain, Lane::Main, false, &is_wide, &mut found);
    found
}

/// Follows the signal along one path and returns whether it ends in stereo.
fn follow(
    chain: &[Block],
    lane: Lane,
    mut stereo: bool,
    is_wide: &impl Fn(&Block) -> bool,
    found: &mut [[bool; 2]],
) -> bool {
    for (index, block) in chain.iter().enumerate() {
        if block.lane != lane {
            continue;
        }
        let input = stereo;
        if block.is_split() {
            let [a, b] = [Side::A, Side::B]
                .map(|side| follow(chain, Lane::Branch(block.id, side), input, is_wide, found));
            let is_panned = ["pan_a", "pan_b"]
                .iter()
                .any(|id| value(block, id).is_some_and(|(pan, _)| pan.abs() > 1e-3));
            // Switched off, it plays lane A alone.
            stereo = a || (!block.bypassed && (b || is_panned));
        } else if !block.bypassed {
            stereo = output(block, input) || is_wide(block);
        }
        found[index] = [input, stereo];
    }
    stereo
}

fn output(block: &Block, input: bool) -> bool {
    // An amp for both sides joins them.
    if value(block, "stereo").is_some_and(|(value, _)| value < 0.5) {
        return false;
    }
    let is_heard = value(block, "mix").is_none_or(|(mix, min)| mix > min);
    let widens = ["spread", "width"]
        .iter()
        .any(|id| value(block, id).is_some_and(|(width, min)| width > min));
    input || (widens && is_heard)
}

/// The value of a parameter and the least it can be.
fn value(block: &Block, id: &str) -> Option<(f32, f32)> {
    let index = block.effect.params.iter().position(|spec| spec.id == id)?;
    Some((*block.values.get(index)?, block.effect.params[index].min))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{effects, session::Session};
    use tonebench_engine::Preset;

    /// Signals of a preset, with parameters given by name.
    fn trace(preset: &str) -> Vec<[bool; 2]> {
        let (controller, _processor) = effects::engine(48_000.0, 64);
        let mut session = Session::new(controller);
        let preset = format!("version = 2\nname = \"x\"\n{preset}");
        session.load(&Preset::from_toml(&preset).unwrap()).unwrap();
        signals(session.chain(), |_| false)
    }

    fn block(effect: &str, rest: &str) -> String {
        assert!(effects::find(effect).is_some(), "{effect}");
        format!("[[blocks]]\neffect = \"{effect}\"\n{rest}\n")
    }

    #[test]
    fn effects_that_widen_make_everything_after_them_stereo() {
        let chain = ["overdrive", "chorus", "fuzz"].map(|id| block(id, ""));
        let expected = [[false, false], [false, true], [true, true]];
        assert_eq!(trace(&chain.concat()), expected);
    }

    #[test]
    fn width_mix_bypass_and_mono_amps_count() {
        let narrow = block("chorus", "params = { width = 0.0 }");
        let dry = block("reverb", "params = { mix = 0.0 }");
        let off = block("delay", "bypassed = true");
        let wide = block("tremolo", "");
        let amp = block("nam", "params = { stereo = 0.0 }");
        let chain = [narrow, dry, off, wide, amp].concat();
        let outputs = trace(&chain).into_iter().map(|[_, output]| output);
        assert!(outputs.eq([false, false, false, true, false]));
    }
}
