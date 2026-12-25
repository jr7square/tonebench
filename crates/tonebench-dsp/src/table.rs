//! Fast position lookup for the 256-interval curve tables.

pub(crate) const INTERVALS: usize = 256;

/// Largest position inside the last interval.
pub(crate) const END: f64 = INTERVALS as f64 - 1e-9;

/// Splits a position in `0.0..=END` into interval and fraction.
///
/// Adding 1.5 * 2^52 leaves the integer in the low mantissa bits. This stays in SIMD
/// registers, unlike a cast, and the mask makes any index safe.
#[inline(always)]
pub(crate) fn split(position: f64) -> (usize, f64) {
    const SHIFT: f64 = 6_755_399_441_055_744.0;
    let shifted = position - 0.5 + SHIFT;
    let index = shifted.to_bits() as usize & (INTERVALS - 1);
    (index, position - (shifted - SHIFT))
}

/// Limits `x`, written so that it compiles to two instructions.
#[inline(always)]
pub(crate) fn limit(x: f64, low: f64, high: f64) -> f64 {
    let x = if x > low { x } else { low };
    if x < high { x } else { high }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_every_position() {
        for i in 0..INTERVALS {
            for part in [0.0, 0.25, 0.75, 1.0 - 1e-9] {
                let position = i as f64 + part;
                let (index, t) = split(position);
                assert!((0.0..=1.0).contains(&t));
                assert!((index as f64 + t - position).abs() < 1e-12);
            }
        }
        assert_eq!(split(END).0, INTERVALS - 1);
    }
}
