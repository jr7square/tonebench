//! Works out where a chain is stereo, to draw two cables there.

use tonebench_engine::{Lane, Side};

use super::{lanes::Routed as _, session::Block};

/// Whether the signal is stereo at the input and the output of every block. The
/// guitar is mono, and every block says for itself what it puts out.
pub fn signals(chain: &[Block]) -> Vec<[bool; 2]> {
    let mut found = vec![[false; 2]; chain.len()];
    follow(chain, Lane::Main, false, &mut found);
    found
}

/// Follows the signal along one path and returns whether it ends in stereo.
fn follow(chain: &[Block], lane: Lane, mut stereo: bool, found: &mut [[bool; 2]]) -> bool {
    for (index, block) in chain.iter().enumerate() {
        if block.lane != lane {
            continue;
        }
        let input = stereo;
        stereo = if block.is_split() {
            let [a, b] = [Side::A, Side::B]
                .map(|side| follow(chain, Lane::Branch(block.id, side), input, found));
            // Switched off, it plays lane A alone.
            a || (!block.bypassed && (b || is_panned(block)))
        } else {
            block.stereo
        };
        found[index] = [input, stereo];
    }
    stereo
}

fn is_panned(split: &Block) -> bool {
    let pans = split.effect.params.iter().zip(&split.values);
    pans.into_iter()
        .any(|(spec, pan)| spec.id.starts_with("pan_") && pan.abs() > 1e-3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{effects, session::Session};
    use tonebench_engine::Preset;

    fn trace(version: u32, blocks: &str) -> Vec<[bool; 2]> {
        let (controller, _processor) = effects::engine(48_000.0, 64);
        let mut session = Session::new(controller);
        let preset = format!("version = {version}\nname = \"x\"\n{blocks}");
        session.load(&Preset::from_toml(&preset).unwrap()).unwrap();
        signals(session.chain())
    }

    #[test]
    fn every_block_decides_for_itself() {
        let chain = "blocks = [
            { effect = 'chorus' },
            { effect = 'reverb', stereo = true, bypassed = true },
            { effect = 'fuzz' },
        ]";
        assert_eq!(
            trace(3, chain),
            [[false, false], [false, true], [true, false]]
        );
    }

    #[test]
    fn a_split_is_stereo_if_a_lane_is_or_if_it_pans() {
        let split = |rest: &str| format!("blocks = [{{ effect = 'split', {rest} }}]");
        let ends = |rest: &str| trace(3, &split(rest))[0][1];
        assert!(!ends("a = [{ effect = 'fuzz' }]"));
        assert!(ends("b = [{ effect = 'fuzz', stereo = true }]"));
        assert!(ends("params = { pan_a = -100.0 }"));
        assert!(!ends("params = { pan_a = -100.0 }, bypassed = true"));
    }

    #[test]
    fn old_presets_stay_stereo() {
        let chain = "blocks = [
            { effect = 'gain' },
            { effect = 'nam', params = { stereo = 0.0 } },
            { effect = 'nam', params = { stereo = 1.0 } },
        ]";
        assert_eq!(
            trace(2, chain),
            [[false, true], [true, false], [false, true]]
        );
    }
}
