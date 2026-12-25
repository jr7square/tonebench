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
}

impl Part {
    /// Whether it needs the current through it as an unknown of its own.
    pub(crate) fn has_branch(&self) -> bool {
        matches!(self, Self::Supply(..) | Self::Input(_) | Self::OpAmp { .. })
    }

    pub(crate) fn highest_node(&self) -> Node {
        match *self {
            Self::Resistor(a, b, _) | Self::Capacitor(a, b, _) | Self::Inductor(a, b, _) => {
                a.max(b)
            }
            Self::Supply(a, _) | Self::Input(a) => a,
            Self::Diode { from, to, .. } => from.max(to),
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
            } => drain.max(gate).max(source),
        }
    }
}
