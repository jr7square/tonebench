//! Plays a schematic in real time.
//!
//! Everything linear is worked out beforehand and only again when a knob moves:
//! how the voltages that matter follow from the input, the capacitors and the
//! currents of the nonlinear parts. What is left for every step is to find those
//! currents, a handful of equations for Newton's method. This is the nodal DK
//! method: D. T. Yeh, J. S. Abel and J. O. Smith, "Automated physical modeling of
//! nonlinear audio circuits for real-time audio effects", IEEE TASLP, 2010.
//!
//! `circuit.rs` solves the same parts in a different, slow way, and the tests
//! compare the two.

use crate::part::{Node, Part, VT};
use crate::{
    Effect, ParamSpec, Ramp, Taper,
    drive::VOLTS,
    oversample::{Frame, Oversampler},
};

/// Leaks from every node to ground so that no node floats.
const GMIN: f64 = 1e-12;
/// Gain of an op-amp at rest.
const DC_GAIN: f64 = 1e5;
/// Conductance of an inductor at rest.
const SHORT: f64 = 1e3;
/// Rounds of Newton's method after which the last guess has to do. Two or three
/// are usual.
const MAX_ROUNDS: usize = 24;
/// Frames between looking at the knobs while they move.
const INTERVAL: u32 = 16;
const GLIDE_SECONDS: f32 = 0.03;

/// A pedal as a list of parts.
pub(crate) struct Schematic {
    pub(crate) params: &'static [ParamSpec],
    /// Lists the parts for the values of the parameters. It must always list the
    /// same ones in the same order; only their values may differ.
    pub(crate) parts: fn(&[f64], &mut Vec<Part>),
    /// Where the output is, against ground. It should rest at zero volts.
    pub(crate) output: Node,
    /// Makes a strummed chord as loud as the bypassed signal by default.
    pub(crate) gain: f64,
}

/// A pot between `a` and `b`, with its wiper `travel` of the way from `b` to `a`.
pub(crate) fn pot(a: Node, wiper: Node, b: Node, ohms: f64, travel: f64) -> [Part; 2] {
    [
        Part::Resistor(a, wiper, (ohms * (1.0 - travel)).max(1.0)),
        Part::Resistor(wiper, b, (ohms * travel).max(1.0)),
    ]
}

/// Travel of an audio-taper pot at a 0 to 10 knob: a tenth of it half way up.
pub(crate) fn audio(knob: f64) -> f64 {
    (81.0_f64.powf(knob / 10.0) - 1.0) / 80.0
}

/// A nonlinear part: what flows, or an op-amp's output, for the voltages at its
/// ports.
#[derive(Clone, Copy, Debug)]
enum Bend {
    Junction {
        saturation: f64,
        thermal: f64,
    },
    /// Two ports, gate to source and gate to drain, and one current.
    Channel {
        beta: f64,
        pinch: f64,
        lambda: f64,
    },
    Tanh {
        bias: f64,
    },
    OpAmp {
        gain: f64,
        slew: f64,
        low: f64,
        high: f64,
        /// Index of its last output.
        memory: usize,
    },
}

/// Voltages that the nonlinear parts depend on.
fn count_ports(parts: &[Part]) -> usize {
    let ports = parts.iter().map(|part| match part {
        Part::Diode { .. } | Part::Ota { .. } | Part::OpAmp { .. } => 1,
        Part::Transistor { .. } | Part::Jfet { .. } => 2,
        _ => 0,
    });
    ports.sum()
}

/// The linear part of the circuit, solved. Matrices are stored by columns.
struct Network<const P: usize> {
    schematic: &'static Schematic,
    parts: Vec<Part>,
    rate: f64,
    bends: Vec<Bend>,
    /// Capacitors and inductors.
    stores: usize,
    memories: usize,
    unknowns: usize,
    /// Rows: ports, stores, output. Columns: stores, input, supplies.
    from_known: Vec<f64>,
    /// The same rows. Columns: ports. An op-amp's column is for its output, and
    /// the second one of a channel stays zero.
    from_bends: Vec<f64>,
    /// The part of it that joins ports to ports, by columns.
    kernel: [[f64; P]; P],
    /// How a store follows from its voltage: twice its conductance, and the
    /// factor of its last state.
    renew: Vec<[f64; 2]>,
    /// Room for solving: every row has the unknowns, then the right-hand sides.
    work: Vec<f64>,
}

/// What one channel remembers.
#[derive(Clone, Debug)]
struct State<const P: usize> {
    stores: Vec<f64>,
    ports: [f64; P],
    /// The ports a step earlier, to guess where they go next.
    earlier: [f64; P],
    op_amps: Vec<f64>,
    rows: Vec<f64>,
}

impl<const P: usize> State<P> {
    fn copy(&mut self, other: &Self) {
        self.stores.copy_from_slice(&other.stores);
        self.ports = other.ports;
        self.earlier = other.earlier;
        self.op_amps.copy_from_slice(&other.op_amps);
    }

    fn is_close(&self, other: &Self) -> bool {
        let close = |a: &[f64], b: &[f64]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-7);
        close(&self.stores, &other.stores)
            && close(&self.ports, &other.ports)
            && close(&self.op_amps, &other.op_amps)
    }
}

impl<const P: usize> Network<P> {
    fn new(schematic: &'static Schematic, values: &[f64], rate: f64) -> Self {
        let mut parts = Vec::with_capacity(128);
        (schematic.parts)(values, &mut parts);
        let (mut stores, mut memories) = (0, 0);
        for part in &parts {
            stores += usize::from(matches!(part, Part::Capacitor(..) | Part::Inductor(..)));
            memories += usize::from(matches!(part, Part::OpAmp { .. }));
        }
        let branches = parts.iter().filter(|part| part.has_branch()).count();
        let ports = P;
        let nodes = parts.iter().map(Part::highest_node).max().unwrap_or(0);
        let unknowns = nodes + branches;
        let rows = ports + stores + 1;
        Self {
            schematic,
            parts,
            rate,
            bends: Vec::with_capacity(P),
            stores,
            memories,
            unknowns,
            from_known: vec![0.0; rows * (stores + 2)],
            from_bends: vec![0.0; rows * ports],
            kernel: [[0.0; P]; P],
            renew: vec![[0.0; 2]; stores],
            work: vec![0.0; unknowns * (unknowns + stores + 2 + ports)],
        }
    }

    fn state(&self) -> State<P> {
        State {
            stores: vec![0.0; self.stores],
            ports: [0.0; P],
            earlier: [0.0; P],
            op_amps: vec![0.0; self.memories],
            rows: vec![0.0; P + self.stores + 1],
        }
    }

    /// Solves everything linear for these values of the parameters, in motion or
    /// at rest. Does not allocate.
    fn turn(&mut self, values: &[f64], at_rest: bool) {
        self.parts.clear();
        (self.schematic.parts)(values, &mut self.parts);
        let (n, stores) = (self.unknowns, self.stores);
        let width = n + stores + 2 + P;
        let work = &mut self.work;
        work.fill(0.0);
        let mut add = |row: Node, column: usize, x: f64| {
            if row > 0 {
                work[(row - 1) * width + column] += x;
            }
        };
        // Columns of the right-hand sides.
        let (input, supply, bend) = (n + stores, n + stores + 1, n + stores + 2);
        let nodes = n - self.parts.iter().filter(|part| part.has_branch()).count();
        for node in 1..=nodes {
            add(node, node - 1, GMIN);
        }
        self.bends.clear();
        let (mut branch, mut store, mut port, mut memory) = (nodes, 0, 0, 0);
        for part in &self.parts {
            let mut conduct = |a: Node, b: Node, g: f64| {
                for (from, to) in [(a, b), (b, a)] {
                    if from > 0 {
                        add(from, from - 1, g);
                        if to > 0 {
                            add(from, to - 1, -g);
                        }
                    }
                }
            };
            match *part {
                Part::Resistor(a, b, ohms) => conduct(a, b, 1.0 / ohms),
                Part::Capacitor(a, b, farads) => {
                    let g = if at_rest {
                        0.0
                    } else {
                        2.0 * farads * self.rate
                    };
                    conduct(a, b, g);
                    add(a, n + store, 1.0);
                    add(b, n + store, -1.0);
                    self.renew[store] = [2.0 * g, -1.0];
                    store += 1;
                }
                Part::Inductor(a, b, henries) => {
                    let g = if at_rest {
                        SHORT
                    } else {
                        0.5 / (henries * self.rate)
                    };
                    conduct(a, b, g);
                    add(a, n + store, -1.0);
                    add(b, n + store, 1.0);
                    self.renew[store] = [2.0 * g, 1.0];
                    store += 1;
                }
                Part::Supply(node, _) | Part::Input(node) => {
                    branch += 1;
                    add(node, branch - 1, 1.0);
                    add(branch, node - 1, 1.0);
                    match *part {
                        Part::Supply(_, volts) => add(branch, supply, volts),
                        _ => add(branch, input, 1.0),
                    }
                }
                Part::Diode {
                    from,
                    to,
                    saturation,
                    ideality,
                } => {
                    add(from, bend + port, -1.0);
                    add(to, bend + port, 1.0);
                    self.bends.push(Bend::Junction {
                        saturation,
                        thermal: ideality * VT,
                    });
                    port += 1;
                }
                Part::Transistor {
                    collector,
                    base,
                    emitter,
                    saturation,
                    forward,
                    reverse,
                    pnp,
                } => {
                    let sign = if pnp { -1.0 } else { 1.0 };
                    // The transport current each junction causes, and its own.
                    for (near, far, beta) in
                        [(emitter, collector, forward), (collector, emitter, reverse)]
                    {
                        add(far, bend + port, -sign);
                        add(near, bend + port, sign * (1.0 + 1.0 / beta));
                        add(base, bend + port, -sign / beta);
                        self.bends.push(Bend::Junction {
                            saturation,
                            thermal: VT,
                        });
                        port += 1;
                    }
                }
                Part::Jfet {
                    drain,
                    source,
                    beta,
                    pinch,
                    lambda,
                    ..
                } => {
                    add(drain, bend + port, -1.0);
                    add(source, bend + port, 1.0);
                    self.bends.push(Bend::Channel {
                        beta,
                        pinch,
                        lambda,
                    });
                    port += 2;
                }
                Part::Ota { out, bias, .. } => {
                    add(out, bend + port, 1.0);
                    self.bends.push(Bend::Tanh { bias });
                    port += 1;
                }
                Part::OpAmp {
                    out,
                    bandwidth,
                    slew,
                    low,
                    high,
                    ..
                } => {
                    branch += 1;
                    add(out, branch - 1, 1.0);
                    add(branch, out - 1, 1.0);
                    add(branch, bend + port, 1.0);
                    self.bends.push(Bend::OpAmp {
                        gain: std::f64::consts::TAU * bandwidth / self.rate,
                        slew: slew / self.rate,
                        low,
                        high,
                        memory,
                    });
                    memory += 1;
                    port += 1;
                }
            }
        }
        eliminate(&mut self.work, n, width);
        self.read(width);
    }

    /// Picks the voltages that matter out of the solution.
    fn read(&mut self, width: usize) {
        let (n, stores, ports) = (self.unknowns, self.stores, P);
        let rows = ports + stores + 1;
        let work = &self.work;
        let (known, bends) = (&mut self.from_known, &mut self.from_bends);
        let mut read = |row: usize, a: Node, b: Node, sign: f64| {
            let at = |node: Node, column: usize| match node {
                0 => 0.0,
                node => work[(node - 1) * width + n + column],
            };
            for column in 0..stores + 2 {
                known[column * rows + row] = sign * (at(a, column) - at(b, column));
            }
            for column in 0..ports {
                let from = stores + 2 + column;
                bends[column * rows + row] = sign * (at(a, from) - at(b, from));
            }
        };
        let (mut store, mut port) = (ports, 0);
        for part in &self.parts {
            match *part {
                Part::Capacitor(a, b, _) | Part::Inductor(a, b, _) => {
                    read(store, a, b, 1.0);
                    store += 1;
                }
                Part::Diode { from, to, .. } => {
                    read(port, from, to, 1.0);
                    port += 1;
                }
                Part::Transistor {
                    collector,
                    base,
                    emitter,
                    pnp,
                    ..
                } => {
                    let sign = if pnp { -1.0 } else { 1.0 };
                    read(port, base, emitter, sign);
                    read(port + 1, base, collector, sign);
                    port += 2;
                }
                Part::Jfet {
                    drain,
                    gate,
                    source,
                    ..
                } => {
                    read(port, gate, source, 1.0);
                    read(port + 1, gate, drain, 1.0);
                    port += 2;
                }
                Part::Ota { plus, minus, .. } | Part::OpAmp { plus, minus, .. } => {
                    read(port, plus, minus, 1.0);
                    port += 1;
                }
                Part::Resistor(..) | Part::Supply(..) | Part::Input(_) => {}
            }
        }
        read(ports + stores, self.schematic.output, 0, 1.0);
        for (column, from) in self
            .kernel
            .iter_mut()
            .zip(self.from_bends.chunks_exact(rows))
        {
            column.copy_from_slice(&from[..P]);
        }
    }

    /// Finds the voltages for this input. `power` is how far the supply is up;
    /// `at_rest` treats op-amps as they are after a long time.
    #[inline]
    fn solve(&self, state: &mut State<P>, input: f64, power: f64, at_rest: bool) {
        let rows = P + self.stores + 1;
        let values = &mut state.rows[..rows];
        values.fill(0.0);
        let columns = self.from_known.chunks_exact(rows);
        let others = [input, power];
        for (x, column) in state.stores.iter().chain(&others).zip(columns) {
            accumulate(values, column, *x);
        }
        if P == 0 {
            return;
        }
        let mut flows = [0.0; P];
        self.bend(state, &mut flows, power, at_rest);
        for (column, flow) in self.from_bends.chunks_exact(rows).zip(&flows) {
            accumulate(&mut state.rows, column, *flow);
        }
    }

    /// Finds what flows in the nonlinear parts by Newton's method.
    fn bend(&self, state: &mut State<P>, flows: &mut [f64; P], power: f64, at_rest: bool) {
        let mut given = [0.0; P];
        given.copy_from_slice(&state.rows[..P]);
        let kernel = &self.kernel;
        let rounds = if at_rest { 200 } else { MAX_ROUNDS };
        for round in 0..rounds {
            // Slopes of every flow with its own port, and with the next one.
            let mut slopes = [[0.0; 2]; P];
            let mut port = 0;
            for bend in &self.bends {
                let v = &state.ports[port..];
                match *bend {
                    Bend::Junction {
                        saturation,
                        thermal,
                    } => {
                        let e = saturation * (v[0] / thermal).min(200.0).exp();
                        flows[port] = e - saturation + GMIN * v[0];
                        slopes[port][0] = e / thermal + GMIN;
                        port += 1;
                    }
                    Bend::Channel {
                        beta,
                        pinch,
                        lambda,
                    } => {
                        let (near, far) = ((v[0] - pinch).max(0.0), (v[1] - pinch).max(0.0));
                        let length = beta * (1.0 + lambda * (v[0] - v[1]).abs());
                        flows[port] = length * (near * near - far * far);
                        slopes[port] = [2.0 * length * near, -2.0 * length * far];
                        port += 2;
                    }
                    Bend::Tanh { bias } => {
                        let t = (v[0] / (2.0 * VT)).tanh();
                        flows[port] = bias * t;
                        slopes[port][0] = bias * (1.0 - t * t) / (2.0 * VT) + GMIN;
                        port += 1;
                    }
                    Bend::OpAmp { memory, .. } => {
                        let last = state.op_amps[memory];
                        (flows[port], slopes[port][0]) = amplify(bend, v[0], last, power, at_rest);
                        port += 1;
                    }
                }
            }

            // Solves (1 - K S) d = given + K flows - v for the change d.
            let mut m = [[0.0; P]; P];
            let mut rest = [0.0; P];
            for row in 0..P {
                rest[row] = given[row] - state.ports[row];
                m[row][row] = 1.0;
            }
            for (column, k) in kernel.iter().enumerate() {
                let slope = slopes[column];
                for row in 0..P {
                    rest[row] += k[row] * flows[column];
                    m[row][column] -= k[row] * slope[0];
                }
                if slope[1] != 0.0 {
                    for row in 0..P {
                        m[row][column + 1] -= k[row] * slope[1];
                    }
                }
            }
            let change = settle(&mut m, rest);
            let mut settled = true;
            let damping = if round < MAX_ROUNDS / 2 { 1.0 } else { 0.5 };
            let mut port = 0;
            for bend in &self.bends {
                let (v, d) = (state.ports[port], damping * change[port]);
                match *bend {
                    Bend::Junction {
                        saturation,
                        thermal,
                    } => {
                        let held = hold(v + d, v, saturation, thermal);
                        settled &= (held - v).abs() < 0.008 * thermal && held == v + d;
                        state.ports[port] = held;
                        flows[port] += slopes[port][0] * (held - v);
                        port += 1;
                    }
                    Bend::Channel { .. } => {
                        let next = damping * change[port + 1];
                        settled &= d.abs().max(next.abs()) < 1e-4;
                        flows[port] += slopes[port][0] * d + slopes[port][1] * next;
                        state.ports[port] += d;
                        state.ports[port + 1] += next;
                        port += 2;
                    }
                    Bend::Tanh { .. } => {
                        settled &= d.abs() < 1e-4;
                        flows[port] += slopes[port][0] * d;
                        state.ports[port] += d;
                        port += 1;
                    }
                    Bend::OpAmp { memory, .. } => {
                        let last = state.op_amps[memory];
                        let guess = flows[port] + slopes[port][0] * d;
                        state.ports[port] = v + d;
                        flows[port] = amplify(bend, v + d, last, power, at_rest).0;
                        settled &= (flows[port] - guess).abs() < 1e-5;
                        port += 1;
                    }
                }
            }
            if settled && (round > 0 || !at_rest) {
                break;
            }
        }
    }

    /// Advances one step and returns the voltage at the output.
    #[inline]
    fn tick(&self, state: &mut State<P>, input: f64) -> f64 {
        let now = state.ports;
        for (port, earlier) in state.ports.iter_mut().zip(&state.earlier) {
            *port += (*port - earlier).clamp(-0.01, 0.01);
        }
        state.earlier = now;
        self.solve(state, input, 1.0, false);
        let voltages = &state.rows[P..];
        for ((store, voltage), [gain, keep]) in
            state.stores.iter_mut().zip(voltages).zip(&self.renew)
        {
            *store = flush(gain * voltage + keep * *store);
        }
        self.remember(state, 1.0, false);
        voltages_output(&state.rows)
    }

    fn remember(&self, state: &mut State<P>, power: f64, at_rest: bool) {
        let mut port = 0;
        for bend in &self.bends {
            if let Bend::OpAmp { memory, .. } = *bend {
                let last = state.op_amps[memory];
                state.op_amps[memory] = amplify(bend, state.ports[port], last, power, at_rest).0;
            }
            port += if matches!(bend, Bend::Channel { .. }) {
                2
            } else {
                1
            };
        }
    }

    /// Finds the resting point for these values, and gets ready to play.
    fn rest(&mut self, values: &[f64], state: &mut State<P>) {
        self.turn(values, true);
        state.stores.fill(0.0);
        state.ports.fill(0.0);
        // Bringing the supply up slowly finds the resting point reliably.
        const STEPS: u32 = 50;
        for step in 1..=STEPS {
            self.solve(state, 0.0, f64::from(step) / f64::from(STEPS), true);
        }
        self.remember(state, 1.0, true);
        // A capacitor holds its voltage, and an inductor its current.
        let mut store = 0;
        for part in &self.parts {
            let voltage = state.rows[(P + store).min(state.rows.len() - 1)];
            match *part {
                Part::Capacitor(_, _, farads) => {
                    state.stores[store] = 2.0 * farads * self.rate * voltage;
                    store += 1;
                }
                Part::Inductor(..) => {
                    state.stores[store] = SHORT * voltage;
                    store += 1;
                }
                _ => {}
            }
        }
        self.turn(values, false);
        state.earlier = state.ports;
        // In motion an op-amp needs a little voltage to hold its output.
        for _ in 0..8 {
            self.tick(state, 0.0);
        }
    }
}

fn voltages_output(rows: &[f64]) -> f64 {
    rows.last().copied().unwrap_or(0.0)
}

#[inline(always)]
fn accumulate(sums: &mut [f64], column: &[f64], x: f64) {
    for (sum, k) in sums.iter_mut().zip(column) {
        *sum += k * x;
    }
}

/// An op-amp's output and its slope: one pole, slew limited, clipping at the
/// rails.
#[inline]
fn amplify(op_amp: &Bend, across: f64, last: f64, power: f64, at_rest: bool) -> (f64, f64) {
    let Bend::OpAmp {
        gain,
        slew,
        low,
        high,
        ..
    } = *op_amp
    else {
        return (0.0, 0.0);
    };
    let (low, high) = (low * power, high * power);
    let middle = 0.5 * (low + high);
    let (open, slope) = if at_rest {
        (middle + DC_GAIN * across, DC_GAIN)
    } else {
        let leak = gain / DC_GAIN;
        let rise = gain * across;
        let slope = if rise.abs() > slew { 0.0 } else { gain };
        let open = last + rise.clamp(-slew, slew) + leak * middle;
        (open / (1.0 + leak), slope / (1.0 + leak))
    };
    let clipped = open.clamp(low, high);
    // Never quite flat, which would leave the feedback undetermined.
    let slope = if clipped == open {
        slope
    } else {
        slope.min(1.0) * 1e-6
    };
    (clipped, slope)
}

/// Limits how far a junction's voltage may rise in one round, as SPICE does.
#[inline]
fn hold(v: f64, last: f64, saturation: f64, thermal: f64) -> f64 {
    if (v - last).abs() <= 2.0 * thermal {
        return v;
    }
    let critical = thermal * (thermal / (std::f64::consts::SQRT_2 * saturation)).ln();
    if v <= critical {
        return v;
    }
    if last > 0.0 {
        let growth = 1.0 + (v - last) / thermal;
        if growth > 0.0 {
            last + thermal * growth.ln()
        } else {
            critical
        }
    } else {
        thermal * (v / thermal).ln()
    }
}

/// Solves a small system by Gaussian elimination with partial pivoting.
#[inline]
fn settle<const P: usize>(m: &mut [[f64; P]; P], mut x: [f64; P]) -> [f64; P] {
    for i in 0..P {
        let mut pivot = i;
        for row in i + 1..P {
            if m[row][i].abs() > m[pivot][i].abs() {
                pivot = row;
            }
        }
        if pivot != i {
            m.swap(i, pivot);
            x.swap(i, pivot);
        }
        let top = m[i];
        let scale = 1.0 / top[i];
        for row in i + 1..P {
            let factor = m[row][i] * scale;
            for (a, t) in m[row].iter_mut().zip(&top) {
                *a -= factor * t;
            }
            x[row] -= factor * x[i];
        }
    }
    for i in (0..P).rev() {
        let known: f64 = (i + 1..P).map(|j| m[i][j] * x[j]).sum();
        x[i] = (x[i] - known) / m[i][i];
    }
    x
}

/// Turns the first `n` columns into the identity, and so all others into
/// solutions.
fn eliminate(work: &mut [f64], n: usize, width: usize) {
    for i in 0..n {
        let size = |row: usize| work[row * width + i].abs();
        let pivot = (i..n).max_by(|a, b| size(*a).total_cmp(&size(*b)));
        let pivot = pivot.unwrap_or(i);
        if pivot != i {
            let (above, below) = work.split_at_mut(pivot * width);
            above[i * width..][..width].swap_with_slice(&mut below[..width]);
        }
        let scale = 1.0 / work[i * width + i];
        work[i * width + i..(i + 1) * width]
            .iter_mut()
            .for_each(|x| *x *= scale);
        let (above, rest) = work.split_at_mut(i * width);
        let (top, below) = rest.split_at_mut(width);
        for row in above
            .chunks_exact_mut(width)
            .chain(below.chunks_exact_mut(width))
        {
            let factor = row[i];
            if factor != 0.0 {
                for (x, t) in row[i..].iter_mut().zip(&top[i..]) {
                    *x -= factor * t;
                }
            }
        }
    }
}

/// Rounds inaudible values to zero before they become slow denormals.
#[inline(always)]
fn flush(x: f64) -> f64 {
    const TINY: f64 = 1e-18;
    (x + TINY) - TINY
}

/// An effect that plays a schematic.
#[allow(dead_code, reason = "the first pedals that use it are on their way")]
pub(crate) fn play(schematic: &'static Schematic, rate: f32) -> Box<dyn Effect> {
    let specs = schematic.params.iter();
    let values: Vec<f64> = specs.map(|spec| f64::from(spec.default)).collect();
    let mut parts = Vec::new();
    (schematic.parts)(&values, &mut parts);
    macro_rules! sized {
        ($($ports:literal)*) => {
            // A size of its own for each, so that the compiler can unroll loops.
            match count_ports(&parts) {
                $($ports => Box::new(Live::<$ports>::new(schematic, rate)),)*
                count => unreachable!("{count} nonlinear ports are too many"),
            }
        };
    }
    sized!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16)
}

/// A schematic being played.
pub(crate) struct Live<const P: usize> {
    network: Network<P>,
    /// Left and right. While both are the same, only the first one runs.
    states: [State<P>; 2],
    linked: bool,
    oversampler: Oversampler,
    /// In the log domain for [`Taper::Log`] parameters.
    knobs: Vec<Ramp>,
    values: Vec<f64>,
    until_update: u32,
}

impl<const P: usize> Live<P> {
    fn new(schematic: &'static Schematic, rate: f32) -> Self {
        let oversampler = Oversampler::new(rate);
        let ticks = (rate * GLIDE_SECONDS) as u32 / INTERVAL;
        let specs = schematic.params;
        let knobs = specs
            .iter()
            .map(|spec| Ramp::new(encode(spec, spec.default), ticks));
        let values: Vec<f64> = specs.iter().map(|spec| f64::from(spec.default)).collect();
        let fine = f64::from(rate * oversampler.factor());
        let network = Network::new(schematic, &values, fine);
        let states = [network.state(), network.state()];
        let mut live = Self {
            network,
            states,
            linked: true,
            oversampler,
            knobs: knobs.collect(),
            values,
            until_update: 0,
        };
        live.reset();
        live
    }

    fn read_knobs(&mut self) {
        let specs = self.network.schematic.params.iter();
        for ((value, knob), spec) in self.values.iter_mut().zip(&self.knobs).zip(specs) {
            *value = f64::from(match spec.taper {
                Taper::Linear => knob.value(),
                Taper::Log => knob.value().exp(),
            });
        }
    }
}

fn encode(spec: &ParamSpec, value: f32) -> f32 {
    match spec.taper {
        Taper::Linear => value,
        Taper::Log => value.ln(),
    }
}

impl<const P: usize> Effect for Live<P> {
    fn set_param(&mut self, index: usize, value: f32) {
        if let Some(spec) = self.network.schematic.params.get(index) {
            self.knobs[index].set(encode(spec, value));
        }
    }

    fn reset(&mut self) {
        self.knobs.iter_mut().for_each(Ramp::snap);
        self.read_knobs();
        self.oversampler.reset();
        self.until_update = 0;
        let [first, second] = &mut self.states;
        self.network.rest(&self.values, first);
        second.copy(first);
        self.linked = true;
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if left != right {
            if self.linked {
                let [first, second] = &mut self.states;
                second.copy(first);
            }
            self.linked = false;
        } else if !self.linked {
            self.linked = self.states[0].is_close(&self.states[1]);
        }
        let gain = self.network.schematic.gain / f64::from(VOLTS);
        for (l, r) in left.iter_mut().zip(right) {
            if self.until_update == 0 {
                self.until_update = INTERVAL;
                if self.knobs.iter().any(|knob| !knob.is_settled()) {
                    self.knobs.iter_mut().for_each(|knob| {
                        knob.tick();
                    });
                    self.read_knobs();
                    self.network.turn(&self.values, false);
                }
            }
            self.until_update -= 1;
            let (network, linked) = (&self.network, self.linked);
            let [first, second] = &mut self.states;
            [*l, *r] = self.oversampler.process([*l, *r], |x: Frame| {
                let [a, b] = x.map(|x| f64::from(x * VOLTS));
                let a = network.tick(first, a);
                let b = if linked { a } else { network.tick(second, b) };
                [a, b].map(|v| (v * gain) as f32)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;
    use crate::circuit::Circuit;
    use crate::part::Part::{
        Capacitor as C, Diode, Inductor, Input, Jfet, OpAmp, Ota, Resistor as R, Supply, Transistor,
    };

    const RATE: f64 = 384_000.0;

    fn diode(from: Node, to: Node) -> Part {
        Diode {
            from,
            to,
            saturation: 2.52e-9,
            ideality: 1.752,
        }
    }

    fn transistor([collector, base, emitter]: [Node; 3], pnp: bool) -> Part {
        Transistor {
            collector,
            base,
            emitter,
            saturation: 1e-14,
            forward: 200.0,
            reverse: 4.0,
            pnp,
        }
    }

    /// An op-amp with diodes around it, and a passive filter with a coil.
    fn overdrive(knobs: &[f64], parts: &mut Vec<Part>) {
        parts.extend([Input(1), Supply(2, 9.0), Supply(3, 4.5)]);
        parts.extend([C(1, 4, 47e-9), R(4, 3, 470e3)]);
        parts.push(OpAmp {
            plus: 4,
            minus: 5,
            out: 6,
            bandwidth: 3e6,
            slew: 1.7e6,
            low: 1.0,
            high: 8.0,
        });
        parts.extend([R(5, 6, 10e3 + 500e3 * knobs[0]), C(5, 6, 51e-12)]);
        parts.extend([diode(5, 6), diode(6, 5)]);
        parts.extend([R(5, 7, 4.7e3), C(7, 0, 47e-9)]);
        parts.extend([R(6, 8, 1e3), C(8, 9, 1e-6), Inductor(9, 10, 0.5)]);
        parts.extend([C(10, 0, 100e-9), R(10, 0, 10e3), R(2, 0, 1e5)]);
    }

    /// Two transistors with feedback around both, one of each polarity.
    fn fuzz(knobs: &[f64], parts: &mut Vec<Part>) {
        parts.extend([Input(1), Supply(2, 9.0)]);
        parts.extend([R(1, 3, 10e3), C(3, 4, 1e-6)]);
        parts.extend([transistor([5, 4, 0], false), R(2, 5, 33e3)]);
        parts.extend([transistor([6, 5, 7], false), R(2, 6, 8.2e3)]);
        parts.extend([R(7, 0, 1e3), R(7, 4, 100e3)]);
        parts.extend([C(7, 8, 20e-6), R(8, 0, 1.0 + 1e3 * (1.0 - knobs[0]))]);
        parts.extend([transistor([9, 6, 2], true), R(9, 0, 100e3)]);
        parts.extend([C(6, 10, 10e-9), R(10, 0, 500e3)]);
    }

    /// A field-effect transistor stage into a transconductance amplifier.
    fn gate(knobs: &[f64], parts: &mut Vec<Part>) {
        parts.extend([Input(1), Supply(2, 9.0)]);
        parts.extend([C(1, 3, 20e-9), R(3, 0, 1e6)]);
        parts.push(Jfet {
            drain: 4,
            gate: 3,
            source: 5,
            beta: 1e-3,
            pinch: -1.5,
            lambda: 0.01,
        });
        parts.extend([R(2, 4, 4.7e3), R(5, 0, 1e3), C(5, 0, 1e-6)]);
        parts.extend([C(4, 6, 100e-9), R(6, 7, 100e3), R(7, 0, 1e3)]);
        parts.push(Ota {
            plus: 7,
            minus: 0,
            out: 8,
            bias: 1e-4 + 1e-3 * knobs[0],
        });
        parts.push(R(8, 0, 10e3));
    }

    static SPEC: [ParamSpec; 1] = [ParamSpec {
        id: "x",
        name: "X",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        taper: Taper::Linear,
    }];

    static CIRCUITS: [Schematic; 3] = [
        Schematic {
            params: &SPEC,
            parts: overdrive,
            output: 10,
            gain: 1.0,
        },
        Schematic {
            params: &SPEC,
            parts: fuzz,
            output: 10,
            gain: 1.0,
        },
        Schematic {
            params: &SPEC,
            parts: gate,
            output: 8,
            gain: 1.0,
        },
    ];

    /// Plays a circuit step by step at [`RATE`].
    fn follower(schematic: &'static Schematic, values: &[f64]) -> Box<dyn FnMut(f64) -> f64> {
        fn sized<const P: usize>(
            schematic: &'static Schematic,
            values: &[f64],
        ) -> Box<dyn FnMut(f64) -> f64> {
            let mut network = Network::<P>::new(schematic, values, RATE);
            let mut state = network.state();
            network.rest(values, &mut state);
            Box::new(move |x| network.tick(&mut state, x))
        }
        let mut parts = Vec::new();
        (schematic.parts)(values, &mut parts);
        match count_ports(&parts) {
            3 => sized::<3>(schematic, values),
            6 => sized::<6>(schematic, values),
            count => unreachable!("{count} ports"),
        }
    }

    /// Sample by sample, with everything from a whisper to far too loud.
    #[test]
    fn agrees_with_the_simulator() {
        for (index, schematic) in CIRCUITS.iter().enumerate() {
            for knob in [0.0, 0.7, 1.0] {
                let mut parts = Vec::new();
                (schematic.parts)(&[knob], &mut parts);
                let mut circuit = Circuit::new(&parts, RATE);
                let mut play = follower(schematic, &[knob]);
                let (mut worst, mut loudest) = (0.0_f64, 0.0_f64);
                for n in 0..20_000 {
                    let t = f64::from(n) / RATE;
                    let level = 1e-3 * 3000.0_f64.powf(f64::from(n) / 20_000.0);
                    let x = level * ((TAU * 220.0 * t).sin() + 0.5 * (TAU * 1730.0 * t).sin());
                    let expected = circuit.tick(x, schematic.output);
                    let y = play(x);
                    worst = worst.max((y - expected).abs());
                    loudest = loudest.max(expected.abs());
                }
                assert!(loudest > 0.05, "{index} at {knob} says nothing");
                let error = worst / loudest;
                assert!(error < 0.05, "{index} at {knob}: {error}, peak {loudest}");
            }
        }
    }

    #[test]
    fn silence_stays_silent_and_reset_starts_afresh() {
        for schematic in &CIRCUITS {
            let mut live = play(schematic, 48_000.0);
            let mut first = Vec::new();
            for round in 0..2 {
                let (mut left, mut right) = (vec![0.0; 960], vec![0.0; 960]);
                live.process(&mut left, &mut right);
                let peak = left.iter().fold(0.0_f32, |m, x| m.max(x.abs()));
                assert!(peak < 1e-5, "{peak}");
                let wave = |n: usize| (n as f32 * 0.03).sin();
                let mut left: Vec<f32> = (0..4800).map(wave).collect();
                let mut right: Vec<f32> = left.iter().map(|x| x * 0.5).collect();
                live.process(&mut left, &mut right);
                assert!(left != right);
                if round == 0 {
                    first = left;
                } else {
                    assert!(first == left);
                }
                live.reset();
            }
        }
    }

    /// Prints the share of one core at 48 kHz, for release builds.
    #[test]
    #[ignore = "a measurement"]
    fn cost() {
        for schematic in &CIRCUITS {
            let mut live = play(schematic, 48_000.0);
            let input = crate::measure::chord(0.3, 48_000.0);
            let (mut left, mut right) = (input.clone(), input.clone());
            let start = std::time::Instant::now();
            live.process(&mut left, &mut right);
            let mono = start.elapsed().as_secs_f32() * 48_000.0 / input.len() as f32;
            let start = std::time::Instant::now();
            live.reset();
            let reset = start.elapsed();
            println!("{:.2} % in mono, reset in {reset:?}", mono * 100.0);
        }
    }
}
