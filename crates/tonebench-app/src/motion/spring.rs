//! Damped springs solved exactly, so any frame time gives the same motion.

use std::ops::{Add, Mul, Sub};

use glam::{Vec2, Vec3};

/// Something a spring can move.
pub(super) trait Quantity:
    Copy + Default + Add<Output = Self> + Sub<Output = Self> + Mul<f32, Output = Self>
{
    fn magnitude(self) -> f32;
}

impl Quantity for f32 {
    fn magnitude(self) -> f32 {
        self.abs()
    }
}

impl Quantity for Vec2 {
    fn magnitude(self) -> f32 {
        self.length()
    }
}

impl Quantity for Vec3 {
    fn magnitude(self) -> f32 {
        self.length()
    }
}

/// How a spring feels.
pub(super) struct Tuning {
    /// Undamped frequency in radians per second. Higher is quicker.
    pub speed: f32,
    /// One stops without overshoot; less bounces. At most one.
    pub damping: f32,
    /// Distance from the target too small to see.
    pub rest: f32,
}

/// A value on its way to a target. Changing any field at any time is fine.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Spring<T> {
    pub value: T,
    pub velocity: T,
    pub target: T,
}

impl<T: Quantity> Spring<T> {
    pub fn at(value: T) -> Self {
        Self {
            value,
            velocity: T::default(),
            target: value,
        }
    }

    pub fn snap(&mut self) {
        *self = Self::at(self.target);
    }

    /// Returns whether it is still moving.
    fn advance(&mut self, tuning: &Tuning, seconds: f32) -> bool {
        let Tuning {
            speed,
            damping,
            rest,
        } = *tuning;
        let offset = self.value - self.target;
        if offset.magnitude() < rest && self.velocity.magnitude() < rest * speed {
            self.snap();
            return false;
        }
        let decay = (-damping * speed * seconds).exp();
        let push = self.velocity + offset * (damping * speed);
        let (offset, velocity) = if damping < 1.0 {
            let ringing = speed * (1.0 - damping * damping).sqrt();
            let (sin, cos) = (ringing * seconds).sin_cos();
            let side = push * ringing.recip();
            let offset = offset * cos + side * sin;
            let turn = side * cos - (self.value - self.target) * sin;
            (offset, turn * ringing - offset * (damping * speed))
        } else {
            let offset = offset + push * seconds;
            (offset, push - offset * speed)
        };
        self.value = self.target + offset * decay;
        self.velocity = velocity * decay;
        true
    }
}

/// The time to advance by, and whether to animate at all.
#[derive(Clone, Copy)]
pub(super) struct Clock {
    pub seconds: f32,
    pub reduced: bool,
}

impl Clock {
    /// Returns whether the spring is still moving.
    pub fn advance<T: Quantity>(self, spring: &mut Spring<T>, tuning: &Tuning) -> bool {
        if self.reduced {
            spring.snap();
            return false;
        }
        spring.advance(tuning, self.seconds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOUNCY: Tuning = Tuning {
        speed: 30.0,
        damping: 0.4,
        rest: 1e-4,
    };
    const FIRM: Tuning = Tuning {
        damping: 1.0,
        ..BOUNCY
    };

    fn moving() -> Spring<f32> {
        Spring {
            value: 3.0,
            velocity: -200.0,
            target: 10.0,
        }
    }

    #[test]
    fn many_small_steps_equal_one_large_step() {
        for tuning in [BOUNCY, FIRM] {
            let (mut whole, mut parts) = (moving(), moving());
            whole.advance(&tuning, 0.1);
            for _ in 0..100 {
                parts.advance(&tuning, 0.001);
            }
            assert!((whole.value - parts.value).abs() < 1e-3);
            assert!((whole.velocity - parts.velocity).abs() < 0.05);
        }
    }

    /// Compares with brute-force integration of the equation of motion.
    #[test]
    fn follows_the_damped_oscillator_equation() {
        for tuning in [BOUNCY, FIRM] {
            let mut exact = moving();
            exact.advance(&tuning, 0.07);
            let (mut x, mut v) = (3.0_f64, -200.0_f64);
            let (w, z) = (f64::from(tuning.speed), f64::from(tuning.damping));
            let h = 1e-6;
            for _ in 0..70_000 {
                v += h * (-w * w * (x - 10.0) - 2.0 * z * w * v);
                x += h * v;
            }
            assert!((f64::from(exact.value) - x).abs() < 0.01);
            assert!((f64::from(exact.velocity) - v).abs() < 0.2);
        }
    }

    #[test]
    fn a_long_hitch_lands_on_the_target_and_rests() {
        for tuning in [BOUNCY, FIRM] {
            let mut spring = moving();
            spring.advance(&tuning, 1.0);
            assert!((spring.value - 10.0).abs() < 0.01);
            spring.advance(&tuning, 1.0);
            assert!(!spring.advance(&tuning, 0.01));
            assert_eq!(spring.value.to_bits(), 10.0_f32.to_bits());
        }
    }
}
