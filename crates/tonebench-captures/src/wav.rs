//! Impulse responses from WAV files.

use std::io::Cursor;

use hound::{SampleFormat, WavReader};

use crate::{Error, check_rate, resample::convert};

/// Longest response used. Cabinets ring for well under half a second; the rest
/// allows for a room. Longer files are faded out here.
const MAX_SECONDS: f32 = 1.0;
const FADE_SECONDS: f32 = 0.01;
/// Trailing samples below this fraction of the peak (-120 dB) are dropped.
const SILENCE: f32 = 1e-6;

/// Whether a WAV file has two channels. Reads only its header.
#[must_use]
pub fn is_stereo(path: &std::path::Path) -> bool {
    WavReader::open(path).is_ok_and(|reader| reader.spec().channels == 2)
}

/// Decodes one or two channels of equal length, at `rate`.
pub fn read(bytes: &[u8], rate: u32) -> Result<Vec<Vec<f32>>, Error> {
    let mut reader = WavReader::new(Cursor::new(bytes))?;
    let spec = reader.spec();
    let channels = usize::from(spec.channels);
    if !(1..=2).contains(&channels) {
        return Err(Error::Invalid(
            "impulse responses must be mono or stereo WAV files",
        ));
    }
    let file_rate = check_rate(f64::from(spec.sample_rate))?;

    let longest = (file_rate as f32 * MAX_SECONDS) as usize;
    // One frame more than is kept, to tell whether the file was cut short.
    let wanted = (longest + 1) * channels;
    let samples: Vec<f32> = match spec.sample_format {
        SampleFormat::Float => reader
            .samples::<f32>()
            .take(wanted)
            .collect::<Result<_, _>>()?,
        SampleFormat::Int => {
            let scale = 0.5_f32.powi(i32::from(spec.bits_per_sample) - 1);
            reader
                .samples::<i32>()
                .take(wanted)
                .map(|sample| sample.map(|x| x as f32 * scale))
                .collect::<Result<_, _>>()?
        }
    };
    // Anything larger would overflow once squared and summed.
    if samples.iter().any(|x| !x.is_finite() || x.abs() > 1e6) {
        return Err(Error::Invalid("the WAV file contains invalid samples"));
    }
    let peak = samples.iter().fold(0.0_f32, |peak, x| peak.max(x.abs()));
    if peak < 1e-6 {
        return Err(Error::Invalid("the impulse response is silent"));
    }

    let mut frames = samples.len() / channels;
    let fade = if frames > longest {
        frames = longest;
        (file_rate as f32 * FADE_SECONDS) as usize
    } else {
        0
    };
    let mut responses: Vec<Vec<f32>> = (0..channels)
        .map(|channel| {
            let mut ir: Vec<f32> = samples[channel..]
                .iter()
                .step_by(channels)
                .take(frames)
                .copied()
                .collect();
            for (i, x) in ir.iter_mut().rev().take(fade).enumerate() {
                *x *= i as f32 / fade as f32;
            }
            resample(&ir, file_rate, rate)
        })
        .collect();

    // Drop silence at the end, and lead-in that resampling did not need.
    let first = |level: f32| {
        let find = |ir: &Vec<f32>| ir.iter().position(|x| x.abs() > level);
        responses.iter().filter_map(find).min()
    };
    let last = |level: f32| {
        let find = |ir: &Vec<f32>| ir.iter().rposition(|x| x.abs() > level);
        responses.iter().filter_map(find).max()
    };
    let lead = if file_rate == rate {
        0
    } else {
        LEAD_IN * rate as usize / file_rate as usize
    };
    let start = first(peak * 0.01).unwrap_or(0).min(lead);
    let end = last(peak * SILENCE).map_or(start + 1, |i| i + 1);
    responses.iter_mut().for_each(|ir| {
        ir.truncate(end);
        ir.drain(..start);
    });
    Ok(responses)
}

/// Resampling smears a sharp onset to both sides. Cutting off the part before
/// the first sample would dull the sound, so it gets some room; [`read`] then
/// removes what is not used. A response that starts sharply gains up to a
/// fraction of a millisecond of delay, any other none.
const LEAD_IN: usize = 24;

fn resample(ir: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to {
        return ir.to_vec();
    }
    let padded: Vec<f32> = std::iter::repeat_n(0.0, LEAD_IN)
        .chain(ir.iter().copied())
        .collect();
    convert(&padded, from, to)
}
