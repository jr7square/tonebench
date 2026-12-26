//! Samples as devices want them.

use crate::device::levels;

/// How a device wants its samples. Formats of fewer bits in 32 leave the lowest
/// ones empty, so they are no different.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sample {
    F32,
    I16,
    I24,
    I32,
}

impl Sample {
    /// The format that takes this many bits, if it is one that is known.
    pub(crate) fn choose(float: bool, bits: u16) -> Option<Self> {
        match (float, bits) {
            (true, 32) => Some(Self::F32),
            (false, 16) => Some(Self::I16),
            (false, 24) => Some(Self::I24),
            (false, 32) => Some(Self::I32),
            _ => None,
        }
    }

    pub(crate) fn bytes(self) -> usize {
        match self {
            Self::I16 => 2,
            Self::I24 => 3,
            Self::F32 | Self::I32 => 4,
        }
    }

    fn decode(self, bytes: &[u8]) -> f32 {
        const FULL: f32 = 2_147_483_648.0;
        match (self, bytes) {
            (Self::F32, &[a, b, c, d]) => f32::from_le_bytes([a, b, c, d]),
            (Self::I32, &[a, b, c, d]) => i32::from_le_bytes([a, b, c, d]) as f32 / FULL,
            (Self::I24, &[a, b, c]) => i32::from_le_bytes([0, a, b, c]) as f32 / FULL,
            (Self::I16, &[a, b]) => f32::from(i16::from_le_bytes([a, b])) / 32_768.0,
            _ => 0.0,
        }
    }

    fn encode(self, sample: f32, bytes: &mut [u8]) {
        // Conversion to an integer stops at its limits.
        let scaled = |full: f32| (sample * full).round() as i32;
        match self {
            Self::F32 => bytes.copy_from_slice(&sample.to_le_bytes()),
            Self::I32 => bytes.copy_from_slice(&scaled(2_147_483_648.0).to_le_bytes()),
            Self::I24 => {
                let value = scaled(8_388_608.0).clamp(-8_388_608, 8_388_607);
                bytes.copy_from_slice(&value.to_le_bytes()[..3]);
            }
            Self::I16 => {
                let value = scaled(32_768.0).clamp(-32_768, 32_767) as i16;
                bytes.copy_from_slice(&value.to_le_bytes());
            }
        }
    }
}

/// Interleaved samples in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Layout {
    pub(crate) sample: Sample,
    pub(crate) channels: usize,
}

impl Layout {
    pub(crate) fn frame(self) -> usize {
        self.sample.bytes() * self.channels
    }

    /// Reads one channel.
    pub(crate) fn pick(self, bytes: &[u8], channel: usize) -> impl ExactSizeIterator<Item = f32> {
        let size = self.sample.bytes();
        let frames = bytes.chunks_exact(self.frame());
        frames.map(move |frame| self.sample.decode(&frame[channel * size..][..size]))
    }

    /// Writes two channels, and silence into the others.
    pub(crate) fn place(self, bytes: &mut [u8], channels: [usize; 2], sides: (&[f32], &[f32])) {
        let size = self.sample.bytes();
        // Zero in all of these formats.
        bytes.fill(0);
        let frames = bytes.chunks_exact_mut(self.frame());
        for (frame, (left, right)) in frames.zip(sides.0.iter().zip(sides.1)) {
            for (channel, level) in levels(channels, *left, *right) {
                let sample = &mut frame[channel * size..][..size];
                self.sample.encode(level, sample);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_format_carries_every_channel() {
        for (float, bits, precision) in [
            (true, 32, 0.0),
            (false, 16, 1.0 / 32_768.0),
            (false, 24, 1.0 / 8_388_608.0),
            (false, 32, 1e-7),
        ] {
            let layout = Layout {
                sample: Sample::choose(float, bits).unwrap(),
                channels: 3,
            };
            let left = [0.0, 0.5, -0.25, 1.0, -1.0];
            let right = left.map(|x: f32| -x);
            let mut bytes = vec![9; layout.frame() * left.len()];
            layout.place(&mut bytes, [2, 0], (&left, &right));
            let near = |channel, expected: [f32; 5]| {
                let heard = layout.pick(&bytes, channel);
                assert_eq!(heard.len(), 5);
                for (x, y) in heard.zip(expected) {
                    assert!((x - y).abs() <= precision, "{bits} bits: {x} for {y}");
                }
            };
            near(2, left);
            near(0, right);
            near(1, [0.0; 5]);
            // Too loud does not wrap around, and a single speaker gets both.
            layout.place(&mut bytes, [1, 1], (&[3.0; 5], &[1.0; 5]));
            assert!(layout.pick(&bytes, 1).all(|x| x > 0.99));
        }
        assert_eq!(Sample::choose(true, 64), None);
    }
}
