//! An offline circuit simulator, to measure models against their schematics.
//!
//! Far too slow for playing and only built for tests. It solves the whole
//! circuit at once by modified nodal analysis with trapezoidal capacitors and
//! Newton's method, limiting junction voltages between iterations as SPICE
//! does (L. W. Nagel, "SPICE2: A computer program to simulate semiconductor
//! circuits", UC Berkeley, 1975).
//!
//! Node 0 is ground. All values are in volts, amps, ohms, farads and seconds.

pub(crate) type Node = usize;

/// Thermal voltage at room temperature.
pub(crate) const VT: f64 = 0.02585;
/// Leaks from every node to ground so that no node floats.
const GMIN: f64 = 1e-12;
const DC_GAIN: f64 = 1e5;
/// Conductance of an inductor at rest.
const SHORT: f64 = 1e3;

#[derive(Clone, Copy, Debug)]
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

#[derive(Clone, Copy, Debug, Default)]
struct State {
    /// Voltage and current of a capacitor or inductor, junction voltages of a
    /// semiconductor, or the internal voltage of an op-amp.
    a: f64,
    b: f64,
}

pub(crate) struct Circuit {
    parts: Vec<Part>,
    states: Vec<State>,
    nodes: usize,
    solution: Vec<f64>,
    /// Zero while the resting point is sought.
    step: f64,
}

impl Circuit {
    /// Settles at rest with no input. `rate` is the simulation's own rate; use
    /// 8 to 16 times the audio rate.
    pub(crate) fn new(parts: &[Part], rate: f64) -> Self {
        let nodes = parts.iter().map(highest_node).max().unwrap_or(0);
        let branches = parts.iter().filter(|p| has_branch(p)).count();
        let mut circuit = Self {
            parts: parts.to_vec(),
            states: vec![State::default(); parts.len()],
            nodes,
            solution: vec![0.0; nodes + branches],
            step: 0.0,
        };
        // Bringing the supply up slowly finds the resting point reliably.
        for i in 1..=50 {
            circuit.solve(0.0, f64::from(i) / 50.0);
        }
        circuit.settle();
        circuit.step = 1.0 / rate;
        circuit
    }

    /// Changes a part, for example a pot. Its state is kept.
    #[allow(dead_code)]
    pub(crate) fn replace(&mut self, index: usize, part: Part) {
        self.parts[index] = part;
    }

    pub(crate) fn voltage(&self, node: Node) -> f64 {
        at(&self.solution, node)
    }

    /// Advances one step and returns the voltage at `output`.
    pub(crate) fn tick(&mut self, input: f64, output: Node) -> f64 {
        self.solve(input, 1.0);
        self.advance();
        self.voltage(output)
    }

    /// The voltage at `output` for an `input` sampled at the circuit's own rate.
    /// Measure both at that rate; the generators in `measure.rs` take any.
    pub(crate) fn run(&mut self, input: &[f32], output: Node) -> Vec<f32> {
        input
            .iter()
            .map(|&x| self.tick(f64::from(x), output) as f32)
            .collect()
    }

    fn settle(&mut self) {
        for (part, state) in self.parts.iter().zip(&mut self.states) {
            match *part {
                Part::Capacitor(a, b, _) => {
                    state.a = at(&self.solution, a) - at(&self.solution, b);
                    state.b = 0.0;
                }
                Part::Inductor(a, b, _) => {
                    state.a = 0.0;
                    state.b = (at(&self.solution, a) - at(&self.solution, b)) * SHORT;
                }
                Part::OpAmp { out, .. } => state.a = at(&self.solution, out),
                _ => {}
            }
        }
    }

    fn advance(&mut self) {
        for (part, state) in self.parts.iter().zip(&mut self.states) {
            match *part {
                Part::Capacitor(a, b, farads) => {
                    let v = at(&self.solution, a) - at(&self.solution, b);
                    let g = 2.0 * farads / self.step;
                    state.b = g * (v - state.a) - state.b;
                    state.a = v;
                }
                Part::Inductor(a, b, henries) => {
                    let v = at(&self.solution, a) - at(&self.solution, b);
                    state.b += self.step / (2.0 * henries) * (v + state.a);
                    state.a = v;
                }
                Part::OpAmp { out, .. } => state.a = at(&self.solution, out),
                _ => {}
            }
        }
    }

    fn solve(&mut self, input: f64, power: f64) {
        let size = self.solution.len();
        for round in 0..200 {
            let mut m = Matrix::new(size);
            for n in 1..=self.nodes {
                m.add(n, n, GMIN);
            }
            let mut limited = false;
            let mut branch = self.nodes;
            for (part, state) in self.parts.iter().zip(&mut self.states) {
                if has_branch(part) {
                    branch += 1;
                }
                limited |= stamp(
                    part,
                    state,
                    &self.solution,
                    &mut m,
                    branch,
                    (input, power, self.step),
                );
            }
            let next = m.solve();
            let change = next
                .iter()
                .zip(&self.solution)
                .take(self.nodes)
                .fold(0.0_f64, |c, (a, b)| c.max((a - b).abs()));
            assert!(change.is_finite(), "the circuit has no solution");
            if round < 40 {
                self.solution = next;
            } else {
                // Going back and forth between two sides of a corner.
                for (last, next) in self.solution.iter_mut().zip(next) {
                    *last = 0.5 * (*last + next);
                }
            }
            if change < 1e-7 && !limited && round > 0 {
                return;
            }
        }
        panic!("the circuit did not converge");
    }
}

fn at(solution: &[f64], node: Node) -> f64 {
    if node == 0 { 0.0 } else { solution[node - 1] }
}

fn has_branch(part: &Part) -> bool {
    matches!(part, Part::Supply(..) | Part::Input(_) | Part::OpAmp { .. })
}

fn highest_node(part: &Part) -> Node {
    match *part {
        Part::Resistor(a, b, _) | Part::Capacitor(a, b, _) | Part::Inductor(a, b, _) => a.max(b),
        Part::Supply(a, _) | Part::Input(a) => a,
        Part::Diode { from, to, .. } => from.max(to),
        Part::Transistor {
            collector,
            base,
            emitter,
            ..
        } => collector.max(base).max(emitter),
        Part::OpAmp {
            plus, minus, out, ..
        }
        | Part::Ota {
            plus, minus, out, ..
        } => plus.max(minus).max(out),
        Part::Jfet {
            drain,
            gate,
            source,
            ..
        } => drain.max(gate).max(source),
    }
}

/// Current and conductance of a junction, and whether its voltage had to be
/// held back.
fn junction(v: f64, last: &mut f64, saturation: f64, thermal: f64) -> (f64, f64, bool) {
    let critical = thermal * (thermal / (std::f64::consts::SQRT_2 * saturation)).ln();
    let mut held = v;
    if v > critical && (v - *last).abs() > 2.0 * thermal {
        held = if *last > 0.0 {
            let growth = 1.0 + (v - *last) / thermal;
            if growth > 0.0 {
                *last + thermal * growth.ln()
            } else {
                critical
            }
        } else {
            thermal * (v / thermal).ln()
        };
    }
    *last = held;
    let e = (held / thermal).min(200.0).exp();
    let g = saturation / thermal * e + GMIN;
    // The tangent at `held`, read at zero volts, is what gets stamped.
    let i = saturation * (e - 1.0) + GMIN * held - g * held;
    (i, g, (held - v).abs() > 1e-9)
}

fn stamp(
    part: &Part,
    state: &mut State,
    solution: &[f64],
    m: &mut Matrix,
    branch: usize,
    (input, power, step): (f64, f64, f64),
) -> bool {
    let v = |node| at(solution, node);
    match *part {
        Part::Resistor(a, b, ohms) => m.conductance(a, b, 1.0 / ohms),
        Part::Capacitor(a, b, farads) if step > 0.0 => {
            let g = 2.0 * farads / step;
            m.conductance(a, b, g);
            m.inject(b, a, g * state.a + state.b);
        }
        Part::Capacitor(..) => {}
        Part::Inductor(a, b, henries) if step > 0.0 => {
            let g = step / (2.0 * henries);
            m.conductance(a, b, g);
            m.inject(a, b, g * state.a + state.b);
        }
        Part::Inductor(a, b, _) => m.conductance(a, b, SHORT),
        Part::Supply(a, volts) => m.source(a, branch, volts * power),
        Part::Input(a) => m.source(a, branch, input),
        Part::Diode {
            from,
            to,
            saturation,
            ideality,
        } => {
            let (i, g, held) = junction(v(from) - v(to), &mut state.a, saturation, ideality * VT);
            m.conductance(from, to, g);
            m.inject(from, to, i);
            return held;
        }
        Part::Transistor {
            collector: c,
            base: b,
            emitter: e,
            saturation,
            forward,
            reverse,
            pnp,
        } => {
            let sign = if pnp { -1.0 } else { 1.0 };
            let (i_f, g_f, held_f) = junction(sign * (v(b) - v(e)), &mut state.a, saturation, VT);
            let (i_r, g_r, held_r) = junction(sign * (v(b) - v(c)), &mut state.b, saturation, VT);
            // Base currents, then the transport current from collector to emitter.
            m.conductance(b, e, g_f / forward);
            m.inject(b, e, sign * i_f / forward);
            m.conductance(b, c, g_r / reverse);
            m.inject(b, c, sign * i_r / reverse);
            for (node, s) in [(c, 1.0), (e, -1.0)] {
                m.add(node, b, s * (g_f - g_r));
                m.add(node, e, -s * g_f);
                m.add(node, c, s * g_r);
            }
            m.inject(c, e, sign * (i_f - i_r));
            return held_f || held_r;
        }
        Part::OpAmp {
            plus,
            minus,
            out,
            bandwidth,
            slew,
            low,
            high,
        } => {
            let across = v(plus) - v(minus);
            let (low, high) = (low * power, high * power);
            let (open, slope) = if step > 0.0 {
                let gain = std::f64::consts::TAU * bandwidth;
                let rise = gain * across;
                let leak = gain / DC_GAIN * step;
                let slope = if rise.abs() > slew { 0.0 } else { gain * step };
                // Backward Euler, with the finite gain at DC as a leak towards
                // the middle of the supply.
                let rest = leak * 0.5 * (low + high);
                (
                    (state.a + rise.clamp(-slew, slew) * step + rest) / (1.0 + leak),
                    slope / (1.0 + leak),
                )
            } else {
                // Softer at first, so that Newton's method finds its way.
                let gain = DC_GAIN;
                (0.5 * (low + high) + gain * across, gain)
            };
            let clipped = open.clamp(low, high);
            // Never quite flat, which would leave the feedback undetermined.
            let slope = if clipped == open {
                slope
            } else {
                slope.min(1.0) * 1e-6
            };
            m.add(out, branch, 1.0);
            m.add(branch, out, 1.0);
            m.add(branch, plus, -slope);
            m.add(branch, minus, slope);
            m.right(branch, clipped - slope * across);
        }
        Part::Ota {
            plus,
            minus,
            out,
            bias,
        } => {
            let across = v(plus) - v(minus);
            let t = (across / (2.0 * VT)).tanh();
            let g = bias * (1.0 - t * t) / (2.0 * VT) + GMIN;
            m.add(out, plus, -g);
            m.add(out, minus, g);
            m.right(out, bias * t - g * across);
        }
        Part::Jfet {
            drain: d,
            gate: g,
            source: s,
            beta,
            pinch,
            lambda,
        } => {
            // How far the channel is open at each end. It works both ways.
            let near = (v(g) - v(s) - pinch).max(0.0);
            let far = (v(g) - v(d) - pinch).max(0.0);
            let across = v(d) - v(s);
            let length = beta * (1.0 + lambda * across.abs());
            let current = length * (near * near - far * far);
            let (to_source, to_drain) = (2.0 * length * near, 2.0 * length * far);
            for (node, sign) in [(d, 1.0), (s, -1.0)] {
                m.add(node, g, sign * (to_source - to_drain));
                m.add(node, s, -sign * to_source);
                m.add(node, d, sign * to_drain);
            }
            let linear = to_source * (v(g) - v(s)) - to_drain * (v(g) - v(d));
            m.inject(d, s, current - linear);
        }
    }
    false
}

/// Equations as rows, unknowns as columns, counted from 1; 0 is ground.
struct Matrix {
    size: usize,
    rows: Vec<Vec<f64>>,
}

impl Matrix {
    fn new(size: usize) -> Self {
        Self {
            size,
            rows: vec![vec![0.0; size + 1]; size],
        }
    }

    fn add(&mut self, row: usize, column: usize, value: f64) {
        if row > 0 && column > 0 {
            self.rows[row - 1][column - 1] += value;
        }
    }

    fn right(&mut self, row: usize, value: f64) {
        if row > 0 {
            let last = self.size;
            self.rows[row - 1][last] += value;
        }
    }

    fn conductance(&mut self, a: Node, b: Node, g: f64) {
        self.add(a, a, g);
        self.add(b, b, g);
        self.add(a, b, -g);
        self.add(b, a, -g);
    }

    /// A current that flows through a part from `a` to `b`.
    fn inject(&mut self, a: Node, b: Node, current: f64) {
        self.right(a, -current);
        self.right(b, current);
    }

    fn source(&mut self, node: Node, branch: usize, volts: f64) {
        self.add(node, branch, 1.0);
        self.add(branch, node, 1.0);
        self.right(branch, volts);
    }

    /// Gaussian elimination with partial pivoting.
    fn solve(mut self) -> Vec<f64> {
        let n = self.size;
        for i in 0..n {
            let pivot = (i..n)
                .max_by(|&a, &b| self.rows[a][i].abs().total_cmp(&self.rows[b][i].abs()))
                .unwrap_or(i);
            self.rows.swap(i, pivot);
            let (done, rest) = self.rows.split_at_mut(i + 1);
            let top = &done[i];
            for row in rest {
                let factor = row[i] / top[i];
                if factor != 0.0 {
                    for (x, t) in row[i..].iter_mut().zip(&top[i..]) {
                        *x -= factor * t;
                    }
                }
            }
        }
        let mut x = vec![0.0; n];
        for i in (0..n).rev() {
            let known: f64 = (i + 1..n).map(|j| self.rows[i][j] * x[j]).sum();
            x[i] = (self.rows[i][n] - known) / self.rows[i][i];
        }
        x
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_1_SQRT_2;

    use super::*;
    use crate::diode::diode_clip;
    use crate::measure::{sine, tone_level};

    const RATE: f64 = 384_000.0;

    /// Gain at `hz` once settled.
    fn gain(parts: &[Part], output: Node, hz: f32, amplitude: f32) -> f32 {
        let input = sine(hz, amplitude, RATE as f32, 76_800);
        let output = Circuit::new(parts, RATE).run(&input, output);
        let level = |x: &[f32]| tone_level(&x[38_400..], hz, RATE as f32);
        level(&output) / level(&input)
    }

    #[test]
    fn a_resistor_and_capacitor_make_a_low_pass() {
        // 1591.5 Hz corner.
        let parts = [
            Part::Input(1),
            Part::Resistor(1, 2, 10e3),
            Part::Capacitor(2, 0, 10e-9),
        ];
        let level = gain(&parts, 2, 1591.5, 1.0);
        assert!((level - FRAC_1_SQRT_2).abs() < 1e-3, "{level}");
    }

    #[test]
    fn an_inductor_and_resistor_make_a_low_pass() {
        // 1591.5 Hz corner.
        let parts = [
            Part::Input(1),
            Part::Inductor(1, 2, 1.0),
            Part::Resistor(2, 0, 10e3),
        ];
        let level = gain(&parts, 2, 1591.5, 1.0);
        assert!((level - FRAC_1_SQRT_2).abs() < 1e-3, "{level}");
    }

    #[test]
    fn diodes_agree_with_the_closed_form() {
        let diode = |from, to| Part::Diode {
            from,
            to,
            saturation: 2.52e-9,
            ideality: 0.0453 / VT,
        };
        let parts = [
            Part::Input(1),
            Part::Resistor(1, 2, 2.2e3),
            diode(2, 0),
            diode(0, 2),
        ];
        let mut circuit = Circuit::new(&parts, RATE);
        for volts in [-4.0, -0.3, 0.01, 0.5, 9.0] {
            let v = circuit.tick(volts, 2);
            assert!((v - diode_clip(volts, 2.2e3)).abs() < 1e-3, "{volts}: {v}");
        }
    }

    fn transistor(pnp: bool) -> Part {
        Part::Transistor {
            collector: 3,
            base: 2,
            emitter: 4,
            saturation: 1e-14,
            forward: 200.0,
            reverse: 4.0,
            pnp,
        }
    }

    /// A common-emitter stage by hand: 1.6 V at the base, a volt less over 1k,
    /// and nearly the same current through 4.7k.
    #[test]
    fn a_transistor_finds_its_resting_point_and_gain() {
        for (pnp, supply) in [(false, 9.0), (true, -9.0)] {
            let parts = [
                Part::Supply(1, supply),
                Part::Input(5),
                Part::Capacitor(5, 2, 1e-6),
                Part::Resistor(1, 2, 47e3),
                Part::Resistor(2, 0, 10e3),
                Part::Resistor(1, 3, 4.7e3),
                Part::Resistor(4, 0, 1e3),
                transistor(pnp),
            ];
            let circuit = Circuit::new(&parts, RATE);
            let emitter = circuit.voltage(4) / supply.signum();
            let collector = circuit.voltage(3) / supply.signum();
            assert!((0.85..1.0).contains(&emitter), "{emitter}");
            let current = (9.0 - collector) / 4.7e3;
            assert!((current / (emitter / 1e3) - 200.0 / 201.0).abs() < 1e-3);
            let gain = gain(&parts, 3, 1_000.0, 0.05);
            // Collector over emitter resistor, less the emitter's own resistance.
            assert!((4.45..4.65).contains(&gain), "{gain}");
        }
    }

    /// By hand: 3 V over 10k is 0.3 mA, which needs a gate 1 V above the
    /// threshold of -4 V.
    #[test]
    fn a_jfet_follows_its_square_law() {
        let parts = [
            Part::Supply(1, 9.0),
            Part::Input(2),
            Part::Jfet {
                drain: 1,
                gate: 2,
                source: 3,
                beta: 3e-4,
                pinch: -4.0,
                lambda: 0.0,
            },
            Part::Resistor(3, 0, 10e3),
        ];
        let mut circuit = Circuit::new(&parts, RATE);
        assert!((circuit.voltage(3) - 3.0).abs() < 1e-6);
        // Transconductance 0.6 mS: a gain of 6 / 7.
        let rise = circuit.tick(1e-3, 3) - 3.0;
        assert!((rise / 1e-3 - 6.0 / 7.0).abs() < 1e-3, "{rise}");
        // With little left across it, it is a resistor of 1 / (2 beta open).
        let ohmic = [
            Part::Supply(1, 0.01),
            Part::Input(3),
            Part::Resistor(1, 2, 1e3),
            Part::Jfet {
                drain: 2,
                gate: 3,
                source: 0,
                beta: 3e-4,
                pinch: -4.0,
                lambda: 0.0,
            },
        ];
        let drain = Circuit::new(&ohmic, RATE).voltage(2);
        assert!((drain - 0.01 / 3.4).abs() < 1e-5, "{drain}");
    }

    #[test]
    fn an_op_amp_amplifies_rolls_off_slews_and_clips() {
        let parts = |slew| {
            [
                Part::Input(1),
                Part::OpAmp {
                    plus: 1,
                    minus: 2,
                    out: 3,
                    bandwidth: 1e6,
                    slew,
                    low: -4.0,
                    high: 4.0,
                },
                Part::Resistor(3, 2, 99e3),
                Part::Resistor(2, 0, 1e3),
            ]
        };
        let gain = |hz, amplitude, slew| gain(&parts(slew), 3, hz, amplitude);
        assert!((gain(200.0, 0.01, 1e9) - 100.0).abs() < 1.0);
        // The bandwidth is 1 MHz over a gain of 100.
        let corner = gain(10_000.0, 0.01, 1e9);
        assert!((66.0..72.0).contains(&corner), "{corner}");
        // Clipped to a square wave of 4 V, whose fundamental is 4/π higher.
        let clipped = gain(200.0, 1.0, 1e9);
        assert!((4.9..5.12).contains(&clipped), "{clipped}");
        // A triangle that rises 1 V in every 100 µs.
        let slewing = gain(5_000.0, 0.5, 1e4);
        assert!(slewing < 1.1, "{slewing}");
    }

    #[test]
    fn a_transconductance_amplifier_saturates() {
        let parts = [
            Part::Input(1),
            Part::Ota {
                plus: 1,
                minus: 0,
                out: 2,
                bias: 1e-4,
            },
            Part::Resistor(2, 0, 10e3),
        ];
        let mut circuit = Circuit::new(&parts, RATE);
        assert!((circuit.tick(1.0, 2) - 1.0).abs() < 1e-3);
        let small = circuit.tick(1e-3, 2);
        assert!((small - 1e-3 / (2.0 * VT)).abs() < 1e-4, "{small}");
    }

    #[test]
    fn a_jfet_is_a_resistor_then_a_current_source() {
        // 4 mA at zero gate voltage, pinched off at -2 V, gate held at -1 V.
        let parts = [
            Part::Input(1),
            Part::Resistor(1, 2, 1.0),
            Part::Supply(3, -1.0),
            Part::Jfet {
                drain: 2,
                gate: 3,
                source: 0,
                beta: 1e-3,
                pinch: -2.0,
                lambda: 0.0,
            },
        ];
        let mut circuit = Circuit::new(&parts, RATE);
        let mut current = |volts: f64| volts - circuit.tick(volts, 2);
        assert!((current(0.01) - 1.99e-5).abs() < 1e-7);
        assert!((current(5.0) - 1e-3).abs() < 1e-7);
        // Backwards, the drain takes the part of the source.
        assert!((current(-1.0) + 3e-3).abs() < 2e-5);
    }
}
