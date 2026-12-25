//! The parts that schematics are made of.
//!
//! Node 0 is ground. All values are in volts, amps, ohms, farads and seconds.

pub(crate) type Node = usize;

/// Thermal voltage at room temperature.
pub(crate) const VT: f64 = 0.02585;

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(not(test), expect(dead_code, reason = "no pedal has all of them yet"))]
pub(crate) enum Part {
    Resistor(Node, Node, f64),
    Capacitor(Node, Node, f64),
    /// In henries. A short circuit while the resting point is sought.
    Inductor(Node, Node, f64),
    /// A fixed voltage against ground, such as the battery.
    Supply(Node, f64),
    /// The signal, against ground.
    Input(Node),
    /// From anode to cathode.
    Diode {
        from: Node,
        to: Node,
        saturation: f64,
        ideality: f64,
    },
    /// Two diodes, one in each direction, that may differ in ideality. Neighbours that
    /// make a pair become one by themselves, because it is faster.
    Pair {
        a: Node,
        b: Node,
        saturation: f64,
        ideality: [f64; 2],
    },
    /// Ebers-Moll in the transport form. `pnp` reverses all polarities.
    Transistor {
        collector: Node,
        base: Node,
        emitter: Node,
        saturation: f64,
        forward: f64,
        reverse: f64,
        pnp: bool,
    },
    /// One pole, slew limited, clipping at `low` and `high`.
    OpAmp {
        plus: Node,
        minus: Node,
        out: Node,
        /// Gain-bandwidth product in Hz.
        bandwidth: f64,
        /// Volts per second.
        slew: f64,
        low: f64,
        high: f64,
    },
    /// Transconductance amplifier: pushes `bias` tanh(v / 2 Vt) into `out`.
    Ota {
        plus: Node,
        minus: Node,
        out: Node,
        bias: f64,
    },
    /// Without any losses or inductance of its own: the voltage from `far[0]` to
    /// `far[1]` is `ratio` times the one from `near[0]` to `near[1]`. Give it a
    /// coil across the near side. Two of them make a tapped winding.
    Transformer {
        near: [Node; 2],
        far: [Node; 2],
        ratio: f64,
    },
    /// N-channel junction FET after Shichman and Hodges, without gate current.
    Jfet {
        drain: Node,
        gate: Node,
        source: Node,
        /// Saturation current at zero gate voltage over the pinch-off voltage
        /// squared.
        beta: f64,
        /// Pinch-off voltage, negative.
        pinch: f64,
        lambda: f64,
    },
    /// The same, for one that always has so many volts across it that they do not
    /// matter, which is faster.
    SaturatedJfet {
        drain: Node,
        gate: Node,
        source: Node,
        beta: f64,
        pinch: f64,
    },
}

/// Makes pairs of neighbouring diodes. Does not allocate.
pub(crate) fn pair_up(parts: &mut Vec<Part>) {
    let mut at = 1;
    while at < parts.len() {
        if let (
            Part::Diode {
                from: a,
                to: b,
                saturation,
                ideality,
            },
            Part::Diode {
                from,
                to,
                saturation: other_saturation,
                ideality: other_ideality,
            },
        ) = (parts[at - 1], parts[at])
            && (from, to) == (b, a)
            && saturation.to_bits() == other_saturation.to_bits()
        {
            parts[at - 1] = Part::Pair {
                a,
                b,
                saturation,
                ideality: [ideality, other_ideality],
            };
            parts.remove(at);
        }
        at += 1;
    }
}

impl Part {
    /// Whether it needs the current through it as an unknown of its own.
    pub(crate) fn has_branch(&self) -> bool {
        matches!(
            self,
            Self::Supply(..) | Self::Input(_) | Self::OpAmp { .. } | Self::Transformer { .. }
        )
    }

    pub(crate) fn highest_node(&self) -> Node {
        match *self {
            Self::Resistor(a, b, _) | Self::Capacitor(a, b, _) | Self::Inductor(a, b, _) => {
                a.max(b)
            }
            Self::Supply(a, _) | Self::Input(a) => a,
            Self::Diode { from, to, .. } => from.max(to),
            Self::Transformer { near, far, .. } => near[0].max(near[1]).max(far[0]).max(far[1]),
            Self::Pair { a, b, .. } => a.max(b),
            Self::Transistor {
                collector,
                base,
                emitter,
                ..
            } => collector.max(base).max(emitter),
            Self::OpAmp {
                plus, minus, out, ..
            }
            | Self::Ota {
                plus, minus, out, ..
            } => plus.max(minus).max(out),
            Self::Jfet {
                drain,
                gate,
                source,
                ..
            }
            | Self::SaturatedJfet {
                drain,
                gate,
                source,
                ..
            } => drain.max(gate).max(source),
        }
    }
}

/// The ends of a transformer's windings with their turns, signed so that the
/// voltages times these add up to zero, and so do the currents for one of them.
pub(crate) fn part_turns(near: [Node; 2], far: [Node; 2], ratio: f64) -> [(Node, f64); 4] {
    [
        (far[0], 1.0),
        (far[1], -1.0),
        (near[0], -ratio),
        (near[1], ratio),
    ]
}
