/// A linear ramp that lands exactly on its target.
#[derive(Clone, Copy, Debug)]
pub struct Ramp {
    value: f32,
    target: f32,
    step: f32,
    remaining: u32,
    length: u32,
}

impl Ramp {
    /// Creates a settled ramp that takes `length` ticks per change.
    #[must_use]
    pub fn new(value: f32, length: u32) -> Self {
        Self {
            value,
            target: value,
            step: 0.0,
            remaining: 0,
            length: length.max(1),
        }
    }

    /// Starts moving towards `target`; repeating a target changes nothing.
    pub fn set(&mut self, target: f32) {
        if target != self.target {
            self.target = target;
            self.remaining = self.length;
            self.step = (target - self.value) / self.length as f32;
        }
    }

    /// Jumps to the target.
    pub fn snap(&mut self) {
        self.value = self.target;
        self.remaining = 0;
    }

    /// Advances one tick and returns the new value.
    pub fn tick(&mut self) -> f32 {
        if self.remaining > 0 {
            self.remaining -= 1;
            self.value = if self.remaining == 0 {
                self.target
            } else {
                self.value + self.step
            };
        }
        self.value
    }

    /// Current value.
    #[must_use]
    pub fn value(&self) -> f32 {
        self.value
    }

    /// Value being approached.
    #[must_use]
    pub fn target(&self) -> f32 {
        self.target
    }

    /// Ticks each change takes.
    #[must_use]
    pub fn length(&self) -> u32 {
        self.length
    }

    /// Whether the target has been reached.
    #[must_use]
    pub fn is_settled(&self) -> bool {
        self.remaining == 0
    }
}
