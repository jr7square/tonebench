//! Tells whether a capture has a speaker cabinet in it, by listening to it.
//!
//! Many files call everything an amp. But a guitar speaker plays next to nothing
//! above some 5 kHz, however bright the amp is, and an amp alone does.

use std::path::Path;

use realfft::{RealFftPlanner, num_complex::Complex32};

use crate::{About, Error, network::Network, read_file, resample::MAX_SLICE};

/// Samples that are looked at together.
const WINDOW: usize = 2048;
/// How many of those are averaged.
const COUNT: usize = 10;
/// Heard first, until the capture has settled.
const SETTLE: usize = 4096;
/// As loud as gentle playing.
const LEVEL: f32 = 0.03;
/// What every amp plays, and what no speaker does, in Hz.
const BODY: [f32; 2] = [1500.0, 4000.0];
const AIR: [f32; 2] = [7000.0, 10_000.0];
/// How much less of the second there is with a speaker, in dB. Of 60 heads the darkest
/// lost 14.7, and of 180 rigs, the same heads with three cabs, the brightest lost 15.5.
/// They are those of VoLum 2026. A very bright cab still goes unnoticed.
const LOSS: f32 = 15.0;

/// Whether a capture is of an amp with its cabinet, so that it needs no other. What
/// the file says counts if it is clear. Reads and plays the file, so call it on a
/// worker thread.
#[must_use]
pub fn is_full_rig(path: &Path, about: &About) -> bool {
    let letters = about.kind.chars().filter(char::is_ascii_alphanumeric);
    let kind = letters.collect::<String>().to_ascii_lowercase();
    match kind.as_str() {
        "ampcab" | "ampandcab" | "amppedalcab" | "pedalampcab" | "fullrig" => true,
        "pedal" => false,
        // Also what is said to be an amp, as that is said of nearly everything.
        _ => has_speaker(path).unwrap_or(false),
    }
}

fn has_speaker(path: &Path) -> Result<bool, Error> {
    let mut network = Network::parse(&read_file(path)?)?;
    // The smallest one is close enough.
    network.select(0);
    let rate = network.sample_rate as f32;
    if rate < 2.0 * AIR[1] {
        return Ok(false);
    }
    let mut sound = noise(SETTLE + COUNT * WINDOW);
    for slice in sound.chunks_mut(MAX_SLICE) {
        network.process(slice);
    }
    let [body, air] = powers(&sound[SETTLE..], rate);
    // Nothing can be said about silence.
    Ok(body > 1e-14 && 10.0 * (body / air.max(1e-20)).log10() > LOSS)
}

/// The same noise every time.
fn noise(count: usize) -> Vec<f32> {
    let mut state = 1_u32;
    let next = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        LEVEL * (state as f32 / u32::MAX as f32 - 0.5)
    };
    std::iter::repeat_with(next).take(count).collect()
}

/// Mean power in both ranges.
fn powers(sound: &[f32], rate: f32) -> [f32; 2] {
    let transform = RealFftPlanner::<f32>::new().plan_fft_forward(WINDOW);
    let mut spectrum = transform.make_output_vec();
    let mut sums = [0.0; 2];
    for part in sound.as_chunks::<WINDOW>().0 {
        let mut windowed: Vec<f32> = part
            .iter()
            .enumerate()
            .map(|(i, x)| {
                let turn = std::f32::consts::TAU * i as f32 / WINDOW as f32;
                x * (0.5 - 0.5 * turn.cos())
            })
            .collect();
        if transform.process(&mut windowed, &mut spectrum).is_err() {
            return [0.0; 2];
        }
        for (sum, range) in sums.iter_mut().zip([BODY, AIR]) {
            let [from, to] = range.map(|hz| (hz * WINDOW as f32 / rate) as usize);
            let power: f32 = spectrum[from..to].iter().map(Complex32::norm_sqr).sum();
            *sum += power / (to - from) as f32;
        }
    }
    sums
}

#[cfg(test)]
mod tests {
    use super::*;

    fn starter(name: &str) -> std::path::PathBuf {
        let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tonebench-app");
        app.join("assets/starter/files").join(name)
    }

    #[test]
    fn a_speaker_can_be_heard() {
        // The first ones all say that they are amps.
        for (name, expected) in [
            ("American Clean.nam", false),
            ("Boutique Edge.nam", false),
            ("British Crunch.nam", false),
            ("Chime Crunch.nam", false),
            ("Modern High Gain.nam", false),
            ("Solid-State Clean.nam", true),
            ("Tube Bass.nam", false),
            // These say nothing at all.
            ("Boutique Clean Stack.nam", true),
            ("British Stack.nam", true),
            ("Chime Combo.nam", true),
            ("German Stack.nam", true),
            ("Lead Stack.nam", true),
            ("Seventies Stack.nam", true),
        ] {
            assert_eq!(has_speaker(&starter(name)).unwrap(), expected, "{name}");
        }
    }

    #[test]
    fn a_clear_label_counts_more_than_the_sound() {
        let says = |kind: &str| {
            let kind = kind.to_owned();
            About {
                kind,
                ..About::default()
            }
        };
        let (head, rig) = (starter("Tube Bass.nam"), starter("Solid-State Clean.nam"));
        for kind in ["amp_cab", "Amp + Cab", "amp_pedal_cab", "full-rig"] {
            assert!(is_full_rig(&head, &says(kind)), "{kind}");
        }
        assert!(!is_full_rig(&rig, &says("pedal")));
        for kind in ["amp", "", "studio"] {
            assert!(!is_full_rig(&head, &says(kind)), "{kind}");
            assert!(is_full_rig(&rig, &says(kind)), "{kind}");
        }
        assert!(!is_full_rig(Path::new("missing.nam"), &says("amp")));
    }
}
