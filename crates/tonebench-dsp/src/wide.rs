//! Two numbers calculated together, so that long formulas stay readable and
//! compilers find it easy to use SIMD.

use std::ops::{Add, Div, Mul, Neg, Sub};

use crate::table::limit;

/// Usually left and right.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Wide([f64; 2]);

impl Wide {
    #[inline(always)]
    pub(crate) fn new(x: [f64; 2]) -> Self {
        Self(x)
    }

    #[inline(always)]
    pub(crate) fn splat(x: f64) -> Self {
        Self([x; 2])
    }

    #[inline(always)]
    pub(crate) fn get(self) -> [f64; 2] {
        self.0
    }

    #[inline(always)]
    pub(crate) fn limit(self, low: f64, high: f64) -> Self {
        Self(self.0.map(|x| limit(x, low, high)))
    }

    #[inline(always)]
    pub(crate) fn min(self, other: Self) -> Self {
        let pick = |a: f64, b: f64| if a < b { a } else { b };
        Self([pick(self.0[0], other.0[0]), pick(self.0[1], other.0[1])])
    }

    #[inline(always)]
    pub(crate) fn max(self, other: Self) -> Self {
        let pick = |a: f64, b: f64| if a > b { a } else { b };
        Self([pick(self.0[0], other.0[0]), pick(self.0[1], other.0[1])])
    }

    #[inline(always)]
    pub(crate) fn abs(self) -> Self {
        Self(self.0.map(f64::abs))
    }

    /// One with the signs of `self`.
    #[inline(always)]
    pub(crate) fn sign(self) -> Self {
        Self(self.0.map(|x| 1.0_f64.copysign(x)))
    }
}

macro_rules! operators {
    ($($name:ident $method:ident,)*) => {$(
        impl $name for Wide {
            type Output = Self;

            #[inline(always)]
            fn $method(self, other: Self) -> Self {
                Self([self.0[0].$method(other.0[0]), self.0[1].$method(other.0[1])])
            }
        }

        impl $name<f64> for Wide {
            type Output = Self;

            #[inline(always)]
            fn $method(self, other: f64) -> Self {
                self.$method(Self::splat(other))
            }
        }

        impl $name<Wide> for f64 {
            type Output = Wide;

            #[inline(always)]
            fn $method(self, other: Wide) -> Wide {
                Wide::splat(self).$method(other)
            }
        }
    )*};
}

operators! {
    Add add,
    Sub sub,
    Mul mul,
    Div div,
}

impl Neg for Wide {
    type Output = Self;

    #[inline(always)]
    fn neg(self) -> Self {
        Self(self.0.map(Neg::neg))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates_like_single_numbers() {
        let (a, b) = ([3.0, -8.0], [0.5, 4.0]);
        let (x, y) = (Wide::new(a), Wide::new(b));
        assert_eq!((x + y).get(), [3.5, -4.0]);
        assert_eq!((x - 1.0).get(), [2.0, -9.0]);
        assert_eq!((2.0 * y).get(), [1.0, 8.0]);
        assert_eq!((x / y).get(), [6.0, -2.0]);
        assert_eq!((-x).get(), [-3.0, 8.0]);
        assert_eq!(x.sign().get(), [1.0, -1.0]);
        assert_eq!(x.min(y).get(), [0.5, -8.0]);
        assert_eq!(x.max(y).get(), [3.0, 4.0]);
        assert_eq!(x.abs().get(), [3.0, 8.0]);
        assert_eq!(x.limit(-5.0, 1.0).get(), [1.0, -5.0]);
    }
}
