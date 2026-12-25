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

use crate::part::{Node, Part, VT, part_turns};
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
const INTERVAL: u32 = 4;
/// Below this share of its own voltage, what a port adds to any other is left out
/// of the slopes, which only lead to the solution. The voltages still count it.
const IDLE: f64 = 1e-3;
const GLIDE_SECONDS: f32 = 0.03;
/// Rounds off both ends of a glide. A pot that carries a current clicks when it
/// starts or stops at once.
const EASE_SECONDS: f32 = 0.008;

/// A pedal as lists of parts.
pub(crate) struct Schematic {
    pub(crate) params: &'static [ParamSpec],
    /// From input to output. A circuit may be cut in two wherever an op-amp's
    /// output drives what follows, without any difference, because nothing that
    /// follows can change that voltage. Small stages are much faster than one
    /// large one.
    pub(crate) stages: &'static [Stage],
    /// Makes a strummed chord as loud as the bypassed signal by default.
    pub(crate) gain: f64,
}

/// A part of a pedal that drives the next one but is not loaded by it.
pub(crate) struct Stage {
    /// Lists the parts for the values of the parameters. It must always list the
    /// same ones in the same order; only their values may differ.
    pub(crate) parts: fn(&[f64], &mut Vec<Part>),
    /// Where the output is, against ground. That of the last stage should rest at
    /// zero volts.
    pub(crate) output: Node,
}

/// A pot between `a` and `b`, with its wiper `travel` of the way from `b` to `a`. An
/// ohm is left at either end of its track.
pub(crate) fn pot(a: Node, wiper: Node, b: Node, ohms: f64, travel: f64) -> [Part; 2] {
    [
        Part::Resistor(a, wiper, ohms * (1.0 - travel) + 1.0),
        Part::Resistor(wiper, b, ohms * travel + 1.0),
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
    /// Two equal junctions in opposite directions.
    Pair {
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

impl Bend {
    fn ports(&self) -> usize {
        match self {
            Self::Channel { .. } => 2,
            _ => 1,
        }
    }
}

/// Whether the diode at `index` is the second of two that differ in nothing but
/// their direction. The first one stands for both.
fn is_paired(parts: &[Part], index: usize) -> bool {
    let diode = |index: usize| match parts.get(index) {
        Some(&Part::Diode {
            from,
            to,
            saturation,
            ideality,
        }) => Some((from, to, [saturation, ideality])),
        _ => None,
    };
    let (Some(last), Some(this)) = (index.checked_sub(1).and_then(diode), diode(index)) else {
        return false;
    };
    let is_mirrored = (last.1, last.0, last.2) == this;
    is_mirrored && !is_paired(parts, index - 1)
}

/// Voltages that the nonlinear parts depend on.
fn count_ports(parts: &[Part]) -> usize {
    let ports = parts.iter().enumerate().map(|(i, part)| match part {
        Part::Diode { .. } if is_paired(parts, i) => 0,
        Part::Diode { .. } | Part::Ota { .. } | Part::OpAmp { .. } => 1,
        Part::Transistor { .. } | Part::Jfet { .. } => 2,
        _ => 0,
    });
    ports.sum()
}

/// The linear part of the circuit, solved. Matrices are stored by columns.
struct Network<const P: usize> {
    stage: &'static Stage,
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
    /// Inverse thermal voltages of the junctions.
    steepness: [f64; P],
    /// The greatest value in each column of the kernel.
    reach: [f64; P],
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
        self.rows.copy_from_slice(&other.rows);
    }

    fn is_close(&self, other: &Self) -> bool {
        let close = |a: &[f64], b: &[f64]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-7);
        close(&self.stores, &other.stores)
            && close(&self.ports, &other.ports)
            && close(&self.op_amps, &other.op_amps)
    }
}

impl<const P: usize> Network<P> {
    fn new(stage: &'static Stage, values: &[f64], rate: f64) -> Self {
        let mut parts = Vec::with_capacity(128);
        (stage.parts)(values, &mut parts);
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
            stage,
            parts,
            rate,
            bends: Vec::with_capacity(P),
            stores,
            memories,
            unknowns,
            from_known: vec![0.0; rows * (stores + 2)],
            from_bends: vec![0.0; rows * ports],
            kernel: [[0.0; P]; P],
            steepness: [0.0; P],
            reach: [0.0; P],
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
        (self.stage.parts)(values, &mut self.parts);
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
        for (index, part) in self.parts.iter().enumerate() {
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
                Part::Transformer { near, far, ratio } => {
                    branch += 1;
                    for (node, turns) in part_turns(near, far, ratio) {
                        add(node, branch - 1, -turns);
                        if node > 0 {
                            add(branch, node - 1, turns);
                        }
                    }
                }
                Part::Diode { .. } if is_paired(&self.parts, index) => {}
                Part::Diode {
                    from,
                    to,
                    saturation,
                    ideality,
                } => {
                    add(from, bend + port, -1.0);
                    add(to, bend + port, 1.0);
                    let thermal = ideality * VT;
                    self.bends.push(if is_paired(&self.parts, index + 1) {
                        Bend::Pair {
                            saturation,
                            thermal,
                        }
                    } else {
                        Bend::Junction {
                            saturation,
                            thermal,
                        }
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
        let mut port = 0;
        for bend in &self.bends {
            if let Bend::Junction { thermal, .. } | Bend::Pair { thermal, .. } = *bend {
                self.steepness[port] = 1.0 / thermal;
            }
            port += bend.ports();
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
        for (index, part) in self.parts.iter().enumerate() {
            match *part {
                Part::Capacitor(a, b, _) | Part::Inductor(a, b, _) => {
                    read(store, a, b, 1.0);
                    store += 1;
                }
                Part::Diode { .. } if is_paired(&self.parts, index) => {}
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
                Part::Resistor(..)
                | Part::Supply(..)
                | Part::Input(_)
                | Part::Transformer { .. } => {}
            }
        }
        read(ports + stores, self.stage.output, 0, 1.0);
        for (column, from) in self
            .kernel
            .iter_mut()
            .zip(self.from_bends.chunks_exact(rows))
        {
            column.copy_from_slice(&from[..P]);
        }
        self.reach = self
            .kernel
            .map(|column| column.iter().fold(0.0, |m, k| f64::max(m, k.abs())));
    }

    /// Finds the voltages for this input. `power` is how far the supply is up;
    /// `at_rest` treats op-amps as they are after a long time.
    #[inline]
    fn solve(&self, state: &mut State<P>, input: f64, power: f64, at_rest: bool) {
        let rows = P + self.stores + 1;
        let values = &mut state.rows[..rows];
        values.fill(0.0);
        let (stores, others) = self.from_known.split_at(self.stores * rows);
        combine(values, stores, &state.stores);
        combine(values, others, &[input, power]);
        if P == 0 {
            return;
        }
        let mut flows = [0.0; P];
        self.bend(state, &mut flows, power, at_rest);
        combine(&mut state.rows, &self.from_bends, &flows);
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
            let mut e = self.steepness;
            for (e, v) in e.iter_mut().zip(&state.ports) {
                *e = (*e * v).clamp(-600.0, 200.0);
            }
            exponentials(&mut e);
            let mut port = 0;
            for bend in &self.bends {
                let v = &state.ports[port..];
                match *bend {
                    Bend::Junction {
                        saturation,
                        thermal,
                    } => {
                        let e = saturation * e[port];
                        flows[port] = e - saturation + GMIN * v[0];
                        slopes[port][0] = e / thermal + GMIN;
                        port += 1;
                    }
                    Bend::Pair {
                        saturation,
                        thermal,
                    } => {
                        let (e, back) = (e[port], 1.0 / e[port]);
                        flows[port] = saturation * (e - back) + 2.0 * GMIN * v[0];
                        slopes[port][0] = saturation * (e + back) / thermal + 2.0 * GMIN;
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
            let mut change = [0.0; P];
            for row in 0..P {
                change[row] = given[row] - state.ports[row];
            }
            combine(&mut change, kernel.as_flattened(), flows);
            // Ports that hardly conduct depend on the others but not the other
            // way round, so only those that do take part in the system.
            let mut active = [(0, 0, 0.0); P];
            let mut count = 0;
            for port in 0..P {
                for (offset, slope) in slopes[port].into_iter().enumerate() {
                    if (slope * self.reach[port]).abs() > IDLE {
                        active[count] = (port + offset, port, slope);
                        count += 1;
                    }
                }
            }
            let active = &active[..count];
            let mut m = [[0.0; P]; P];
            let mut x = [0.0; P];
            for (i, (row, ..)) in active.iter().enumerate() {
                for (j, (_, from, slope)) in active.iter().enumerate() {
                    m[i][j] = -kernel[*from][*row] * slope;
                }
                m[i][i] += 1.0;
                x[i] = change[*row];
            }
            settle(&mut m, &mut x, count);
            let mut turned = [0.0; P];
            for ((_, from, slope), x) in active.iter().zip(&x) {
                turned[*from] += slope * x;
            }
            combine(&mut change, kernel.as_flattened(), &turned);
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
                    Bend::Pair {
                        saturation,
                        thermal,
                    } => {
                        let sign = 1.0_f64.copysign(v + d);
                        let held = sign * hold(sign * (v + d), sign * v, saturation, thermal);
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
                        let held = if at_rest {
                            v + d
                        } else {
                            corner(bend, v, v + d, last)
                        };
                        let guess = flows[port] + slopes[port][0] * d;
                        state.ports[port] = held;
                        flows[port] = amplify(bend, held, last, power, at_rest).0;
                        settled &= held == v + d && (flows[port] - guess).abs() < 1e-5;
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
            port += bend.ports();
        }
    }

    /// Finds the resting point for these values and this input, and gets ready to
    /// play. Returns the voltage at the output.
    fn rest(&mut self, values: &[f64], state: &mut State<P>, input: f64) -> f64 {
        self.turn(values, true);
        state.stores.fill(0.0);
        state.ports.fill(0.0);
        // Bringing the supply up slowly finds the resting point reliably.
        const STEPS: u32 = 50;
        for step in 1..=STEPS {
            let power = f64::from(step) / f64::from(STEPS);
            self.solve(state, input * power, power, true);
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
            self.tick(state, input);
        }
        voltages_output(&state.rows)
    }
}

fn voltages_output(rows: &[f64]) -> f64 {
    rows.last().copied().unwrap_or(0.0)
}

/// Adds a matrix stored by columns, times `xs`, to `sums`.
#[inline]
fn combine(sums: &mut [f64], matrix: &[f64], xs: &[f64]) {
    let rows = sums.len();
    // Four columns at a time go through the sums only once.
    let (fours, rest) = xs.as_chunks::<4>();
    let (blocks, last) = matrix.split_at(4 * rows * fours.len());
    for ([a, b, c, d], block) in fours.iter().zip(blocks.chunks_exact(4 * rows)) {
        let (first, second) = block.split_at(2 * rows);
        let ((p, q), (r, s)) = (first.split_at(rows), second.split_at(rows));
        for ((((sum, p), q), r), s) in sums.iter_mut().zip(p).zip(q).zip(r).zip(s) {
            *sum += p * a + q * b + (r * c + s * d);
        }
    }
    for (x, column) in rest.iter().zip(last.chunks_exact(rows)) {
        accumulate(sums, column, *x);
    }
}

/// e to the power of every number, to about 1e-8 of it, for -700 to 700. A plain
/// loop, so that the compiler can work on several at once.
#[inline]
fn exponentials<const P: usize>(xs: &mut [f64; P]) {
    /// Adding this leaves the nearest integer in the last bits.
    const SHIFT: f64 = 6_755_399_441_055_744.0;
    for x in xs {
        let y = *x * std::f64::consts::LOG2_E;
        let shifted = y + SHIFT;
        let r = (y - (shifted - SHIFT)) * std::f64::consts::LN_2;
        let power = f64::from_bits(shifted.to_bits().wrapping_add(1023) << 52);
        let tail = 1.0 / 24.0 + r * (1.0 / 120.0 + r * (1.0 / 720.0 + r * (1.0 / 5040.0)));
        *x = (1.0 + r * (1.0 + r * (0.5 + r * (1.0 / 6.0 + r * tail)))) * power;
    }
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

/// Limits how far a junction's voltage may rise in one round, as SPICE does: to
/// where the current would be if it went on rising as steeply as at `last`. Below
/// a microamp nothing depends on it yet, so it starts from there at the least.
#[inline]
fn hold(v: f64, last: f64, saturation: f64, thermal: f64) -> f64 {
    if v - last <= 2.0 * thermal {
        return v;
    }
    let knee = thermal * (1.0 + 1e-6 / saturation).ln();
    let start = last.max(knee);
    if v <= start {
        return v;
    }
    start + thermal * (1.0 + (v - start) / thermal).ln()
}

/// Stops an op-amp's input on the way from `v` to `next` where its output reaches
/// the end of its range or of its speed, just beyond that corner. Newton's method
/// would otherwise jump from one side to the other for ever.
#[inline]
fn corner(op_amp: &Bend, v: f64, next: f64, last: f64) -> f64 {
    let Bend::OpAmp {
        gain,
        slew,
        low,
        high,
        ..
    } = *op_amp
    else {
        return next;
    };
    let leak = gain / DC_GAIN;
    let reaches = |out: f64| (out * (1.0 + leak) - last - leak * 0.5 * (low + high)) / gain;
    let bend = [reaches(low), reaches(high), -slew / gain, slew / gain];
    let mut stop = next;
    for at in bend {
        if v < next && v < at && at < stop {
            stop = at + 1e-12;
        } else if v > next && v > at && at > stop {
            stop = at - 1e-12;
        }
    }
    stop
}

/// Solves the first `n` equations by Gaussian elimination with partial pivoting.
#[inline]
fn settle<const P: usize>(m: &mut [[f64; P]; P], x: &mut [f64; P], n: usize) {
    let n = n.min(P);
    for i in 0..n {
        let mut pivot = i;
        for row in i + 1..n {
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
        for row in i + 1..n {
            let factor = m[row][i] * scale;
            for (a, t) in m[row][i..n].iter_mut().zip(&top[i..n]) {
                *a -= factor * t;
            }
            x[row] -= factor * x[i];
        }
    }
    for i in (0..n).rev() {
        let known: f64 = (i + 1..n).map(|j| m[i][j] * x[j]).sum();
        x[i] = (x[i] - known) / m[i][i];
    }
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

/// A stage being played on both channels, whatever its size.
trait Player: Send {
    /// Starts afresh with these values, resting at this input, and returns the
    /// voltage at the output.
    fn rest(&mut self, values: &[f64], input: f64) -> f64;
    fn turn(&mut self, values: &[f64]);
    /// Lets the right channel go on from where the left one is.
    fn part(&mut self);
    fn is_together(&self) -> bool;
    /// `linked` leaves out the right channel, which is the same.
    fn tick(&mut self, x: [f64; 2], linked: bool) -> [f64; 2];
}

struct Playing<const P: usize> {
    network: Network<P>,
    states: [State<P>; 2],
}

impl<const P: usize> Player for Playing<P> {
    fn rest(&mut self, values: &[f64], input: f64) -> f64 {
        let output = self.network.rest(values, &mut self.states[0], input);
        self.part();
        output
    }

    fn turn(&mut self, values: &[f64]) {
        self.network.turn(values, false);
    }

    fn part(&mut self) {
        let [left, right] = &mut self.states;
        right.copy(left);
    }

    fn is_together(&self) -> bool {
        self.states[0].is_close(&self.states[1])
    }

    fn tick(&mut self, [l, r]: [f64; 2], linked: bool) -> [f64; 2] {
        let [left, right] = &mut self.states;
        let l = self.network.tick(left, l);
        let r = if linked {
            l
        } else {
            self.network.tick(right, r)
        };
        [l, r]
    }
}

/// Swing of the output over a long step, as a share of how far it has been moving
/// lately, above which it counts as a jump.
const JUMP: f64 = 0.04;
/// How much more or less that may be than in the long step before, or else there
/// is a corner in between.
const BEND: f64 = 0.0015;
/// Parts of a sample in which a jump is followed.
const SPLIT: usize = 6;
/// How much of the known range of the output is forgotten in every long step.
const FORGET: f64 = 2e-5;

/// A stage played in steps of two samples while it is calm, and in small parts of
/// one where its output jumps. Fuzz pedals jump twice in every wave and hardly
/// move in between, so this is both cheaper and cleaner than even steps. The
/// output is two samples late. It is the average over each sample, which softens
/// jumps shorter than that before they alias.
struct Striding<const P: usize> {
    long: Network<P>,
    short: Network<P>,
    strides: [Stride<P>; 2],
}

#[derive(Clone, Debug)]
struct Stride<const P: usize> {
    state: State<P>,
    /// The state before a long step that may have to be taken back.
    before: State<P>,
    /// Whether the state is one of the long network.
    is_long: bool,
    calm: bool,
    /// First input of a pair, if it is waiting for the second.
    waiting: Option<f64>,
    /// Input at the end of the last pair, and the outputs of that pair.
    input: f64,
    output: [f64; 2],
    /// How far the output went in the last long step.
    slope: f64,
    /// Output at the very end of the last pair, and between what it has been.
    end: f64,
    range: [f64; 2],
}

impl<const P: usize> Stride<P> {
    fn new(network: &Network<P>) -> Self {
        Self {
            state: network.state(),
            before: network.state(),
            is_long: true,
            calm: true,
            waiting: None,
            input: 0.0,
            output: [0.0; 2],
            end: 0.0,
            slope: 0.0,
            range: [0.0; 2],
        }
    }

    fn copy(&mut self, other: &Self) {
        self.state.copy(&other.state);
        self.is_long = other.is_long;
        self.calm = other.calm;
        self.waiting = other.waiting;
        self.input = other.input;
        self.output = other.output;
        self.end = other.end;
        self.slope = other.slope;
        self.range = other.range;
    }

    /// Carries the state over to steps of another length.
    fn change(&mut self, from: &Network<P>, to: &Network<P>) {
        let voltages = &self.state.rows[P..];
        let conductances = from.renew.iter().zip(&to.renew);
        for ((store, v), ([old, _], [new, _])) in
            (self.state.stores.iter_mut().zip(voltages)).zip(conductances)
        {
            *store += 0.5 * (new - old) * v;
        }
        self.state.earlier = self.state.ports;
        self.is_long = !self.is_long;
    }

    #[inline]
    fn tick(&mut self, long: &Network<P>, short: &Network<P>, input: f64) -> f64 {
        let Some(first) = self.waiting.take() else {
            self.waiting = Some(input);
            return self.output[0];
        };
        let late = self.output[1];
        let before = self.end;
        let [low, high] = self.range;
        let far = JUMP * (high - low) + 1e-9;
        let bent = BEND * (high - low) + 1e-9;
        if self.calm {
            if !self.is_long {
                self.change(short, long);
            }
            self.before.copy(&self.state);
            let end = long.tick(&mut self.state, input);
            if (end - before).abs() < far && (end - before - self.slope).abs() < bent {
                self.slope = end - before;
                self.output = [0.75 * before + 0.25 * end, 0.25 * before + 0.75 * end];
                self.end = end;
                self.input = input;
                self.widen();
                return late;
            }
            self.state.copy(&self.before);
        }
        if self.is_long {
            self.change(long, short);
        }
        self.output = [first, input].map(|x| {
            let mut sum = 0.5 * self.end;
            for n in 1..=SPLIT {
                let part = n as f64 / SPLIT as f64;
                self.end = short.tick(&mut self.state, self.input + part * (x - self.input));
                sum += self.end;
            }
            self.input = x;
            (sum - 0.5 * self.end) / SPLIT as f64
        });
        self.widen();
        self.calm =
            (self.end - before).abs() < far && (self.end - before - self.slope).abs() < bent;
        self.slope = self.end - before;
        late
    }

    fn widen(&mut self) {
        let [low, high] = &mut self.range;
        *low = (*low + FORGET * (self.end - *low)).min(self.end);
        *high = (*high + FORGET * (self.end - *high)).max(self.end);
    }
}

impl<const P: usize> Player for Striding<P> {
    fn rest(&mut self, values: &[f64], input: f64) -> f64 {
        self.short.turn(values, false);
        let [left, _] = &mut self.strides;
        let output = self.long.rest(values, &mut left.state, input);
        left.is_long = true;
        left.calm = true;
        left.waiting = None;
        left.input = input;
        left.output = [output; 2];
        left.end = output;
        left.slope = 0.0;
        left.range = [output; 2];
        self.part();
        output
    }

    fn turn(&mut self, values: &[f64]) {
        // A capacitor whose value changes keeps its charge in either length.
        self.long.turn(values, false);
        self.short.turn(values, false);
    }

    fn part(&mut self) {
        let [left, right] = &mut self.strides;
        right.copy(left);
    }

    fn is_together(&self) -> bool {
        let [left, right] = &self.strides;
        left.is_long == right.is_long
            && left.calm == right.calm
            && (left.end - right.end).abs() < 1e-7
            && left.state.is_close(&right.state)
    }

    fn tick(&mut self, [l, r]: [f64; 2], linked: bool) -> [f64; 2] {
        let [left, right] = &mut self.strides;
        let l = left.tick(&self.long, &self.short, l);
        let r = if linked {
            l
        } else {
            right.tick(&self.long, &self.short, r)
        };
        [l, r]
    }
}

fn player(stage: &'static Stage, values: &[f64], rate: f64, pace: Pace) -> Box<dyn Player> {
    fn sized<const P: usize>(
        stage: &'static Stage,
        values: &[f64],
        rate: f64,
        pace: Pace,
    ) -> Box<dyn Player> {
        if pace == Pace::Striding {
            let long = Network::<P>::new(stage, values, 0.5 * rate);
            let strides = [Stride::new(&long), Stride::new(&long)];
            return Box::new(Striding {
                long,
                short: Network::new(stage, values, rate * SPLIT as f64),
                strides,
            });
        }
        let network = Network::<P>::new(stage, values, rate);
        let states = [network.state(), network.state()];
        Box::new(Playing { network, states })
    }
    macro_rules! any_of {
        ($ports:expr, $($count:literal)*) => {
            // A size of its own for each, so that the compiler can unroll loops.
            match $ports {
                $($count => sized::<$count>(stage, values, rate, pace),)*
                count => unreachable!("{count} nonlinear ports are too many"),
            }
        };
    }
    let mut parts = Vec::new();
    (stage.parts)(values, &mut parts);
    any_of!(count_ports(&parts), 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16)
}

/// Which steps a schematic is played in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pace {
    Even,
    Striding,
}

/// An effect that plays a schematic.
pub(crate) fn play(schematic: &'static Schematic, rate: f32) -> Box<dyn Effect> {
    play_at(schematic, rate, Pace::Even)
}

/// The same for pedals that jump between the ends of their range, as fuzz does,
/// see [`Striding`].
pub(crate) fn play_fuzz(schematic: &'static Schematic, rate: f32) -> Box<dyn Effect> {
    play_at(schematic, rate, Pace::Striding)
}

fn play_at(schematic: &'static Schematic, rate: f32, pace: Pace) -> Box<dyn Effect> {
    let oversampler = Oversampler::new(rate);
    let ticks = (rate * GLIDE_SECONDS) as u32 / INTERVAL;
    let specs = schematic.params.iter();
    let values: Vec<f64> = specs.clone().map(|spec| f64::from(spec.default)).collect();
    let fine = f64::from(rate * oversampler.factor());
    let stages = schematic.stages.iter();
    let mut live = Live {
        schematic,
        stages: stages
            .map(|stage| player(stage, &values, fine, pace))
            .collect(),
        linked: true,
        oversampler,
        knobs: specs
            .map(|spec| Ramp::new(encode(spec, spec.default), ticks))
            .collect(),
        eased: vec![0.0; values.len()],
        ease: (INTERVAL as f32 / (EASE_SECONDS * rate)).min(1.0),
        values,
        until_update: 0,
    };
    live.reset();
    Box::new(live)
}

/// A schematic being played.
struct Live {
    schematic: &'static Schematic,
    stages: Vec<Box<dyn Player>>,
    /// While both channels are the same, only the left one runs.
    linked: bool,
    oversampler: Oversampler,
    /// In the log domain for [`Taper::Log`] parameters.
    knobs: Vec<Ramp>,
    /// These lag behind the knobs a little, by a share of the way in every update.
    eased: Vec<f32>,
    ease: f32,
    values: Vec<f64>,
    until_update: u32,
}

impl Live {
    fn read_knobs(&mut self) {
        let specs = self.schematic.params.iter();
        for ((value, eased), spec) in self.values.iter_mut().zip(&self.eased).zip(specs) {
            *value = f64::from(match spec.taper {
                Taper::Linear => *eased,
                Taper::Log => eased.exp(),
            });
        }
    }

    fn is_moving(&self) -> bool {
        let mut pairs = self.eased.iter().zip(&self.knobs);
        pairs.any(|(eased, knob)| *eased != knob.value() || !knob.is_settled())
    }

    fn move_knobs(&mut self) {
        for (eased, knob) in self.eased.iter_mut().zip(&mut self.knobs) {
            let target = knob.tick();
            let left = target - *eased;
            *eased = if knob.is_settled() && left.abs() < 1e-3 {
                target
            } else {
                *eased + self.ease * left
            };
        }
        self.read_knobs();
    }
}

fn encode(spec: &ParamSpec, value: f32) -> f32 {
    match spec.taper {
        Taper::Linear => value,
        Taper::Log => value.ln(),
    }
}

impl Effect for Live {
    fn set_param(&mut self, index: usize, value: f32) {
        if let Some(spec) = self.schematic.params.get(index) {
            self.knobs[index].set(encode(spec, value));
        }
    }

    fn reset(&mut self) {
        self.knobs.iter_mut().for_each(Ramp::snap);
        for (eased, knob) in self.eased.iter_mut().zip(&self.knobs) {
            *eased = knob.value();
        }
        self.read_knobs();
        self.oversampler.reset();
        self.until_update = 0;
        self.linked = true;
        let mut volts = 0.0;
        for stage in &mut self.stages {
            volts = stage.rest(&self.values, volts);
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if left != right {
            if self.linked {
                self.stages.iter_mut().for_each(|stage| stage.part());
            }
            self.linked = false;
        } else if !self.linked {
            self.linked = self.stages.iter().all(|stage| stage.is_together());
        }
        let gain = self.schematic.gain / f64::from(VOLTS);
        for (l, r) in left.iter_mut().zip(right) {
            if self.until_update == 0 {
                self.until_update = INTERVAL;
                if self.is_moving() {
                    self.move_knobs();
                    for stage in &mut self.stages {
                        stage.turn(&self.values);
                    }
                }
            }
            self.until_update -= 1;
            let (stages, linked) = (&mut self.stages, self.linked);
            [*l, *r] = self.oversampler.process([*l, *r], |x: Frame| {
                let mut volts = x.map(|x| f64::from(x * VOLTS));
                for stage in &mut *stages {
                    volts = stage.tick(volts, linked);
                }
                volts.map(|v| (v * gain) as f32)
            });
        }
    }
}

/// How far a schematic, played step by step, is from what the simulator makes of
/// it: the greatest difference as a share of the loudest voltage. Everything from
/// a whisper to far too loud goes in.
#[cfg(test)]
pub(crate) fn distance_from_simulator(schematic: &'static Schematic, values: &[f64]) -> f64 {
    use std::f64::consts::TAU;
    const RATE: f64 = 384_000.0;
    const STEPS: u32 = 20_000;
    let mut volts = 0.0;
    let mut both: Vec<_> = (schematic.stages.iter())
        .map(|stage| {
            let mut parts = Vec::new();
            (stage.parts)(values, &mut parts);
            let mut player = player(stage, values, RATE, Pace::Even);
            let circuit = crate::circuit::Circuit::with_input(&parts, RATE, volts);
            volts = player.rest(values, volts);
            (player, circuit, stage.output)
        })
        .collect();
    let (mut worst, mut loudest) = (0.0_f64, 0.0_f64);
    for n in 0..STEPS {
        let t = f64::from(n) / RATE;
        let level = 1e-3 * 3000.0_f64.powf(f64::from(n) / f64::from(STEPS));
        let x = level * ((TAU * 220.0 * t).sin() + 0.5 * (TAU * 1730.0 * t).sin());
        let (mut ours, mut expected) = ([x; 2], x);
        for (player, circuit, output) in &mut both {
            ours = player.tick(ours, true);
            expected = circuit.tick(expected, *output);
        }
        worst = worst.max((ours[0] - expected).abs());
        loudest = loudest.max(expected.abs());
    }
    worst / loudest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part::Part::{
        Capacitor as C, Diode, Inductor, Input, Jfet, OpAmp, Ota, Resistor as R, Supply,
        Transformer, Transistor,
    };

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

    /// A transformer with a tapped winding that feeds two diodes.
    fn rectifier(knobs: &[f64], parts: &mut Vec<Part>) {
        parts.extend([Input(1), C(1, 2, 10e-6), R(2, 3, 1e3)]);
        parts.push(Inductor(3, 0, 0.5));
        for far in [[4, 0], [0, 5]] {
            parts.push(Transformer {
                near: [3, 0],
                far,
                ratio: 1.0 + knobs[0],
            });
        }
        parts.extend([diode(4, 6), diode(5, 6), R(6, 0, 10e3)]);
    }

    #[test]
    fn a_transformer_keeps_its_ratio_and_the_power() {
        let mut parts = vec![Input(1), R(1, 2, 100.0), Inductor(2, 0, 1e3)];
        parts.push(Transformer {
            near: [2, 0],
            far: [0, 3],
            ratio: 3.0,
        });
        parts.push(R(3, 0, 900.0));
        // The load looks like 100 ohms from the near side.
        let mut circuit = crate::circuit::Circuit::new(&parts, 48_000.0);
        let far = circuit.tick(1.0, 3);
        assert!((far + 1.5).abs() < 1e-3, "{far}");
        assert!((circuit.voltage(2) - 0.5).abs() < 1e-3);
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

    static CIRCUITS: [Schematic; 4] = [
        Schematic {
            params: &SPEC,
            stages: &[Stage {
                parts: rectifier,
                output: 6,
            }],
            gain: 1.0,
        },
        Schematic {
            params: &SPEC,
            stages: &[Stage {
                parts: overdrive,
                output: 10,
            }],
            gain: 1.0,
        },
        Schematic {
            params: &SPEC,
            stages: &[Stage {
                parts: fuzz,
                output: 10,
            }],
            gain: 1.0,
        },
        Schematic {
            params: &SPEC,
            stages: &[Stage {
                parts: gate,
                output: 8,
            }],
            gain: 1.0,
        },
    ];

    #[test]
    fn agrees_with_the_simulator() {
        for (index, schematic) in CIRCUITS.iter().enumerate() {
            for knob in [0.0, 0.7, 1.0] {
                let error = distance_from_simulator(schematic, &[knob]);
                assert!(error < 0.05, "{index} at {knob}: {error}");
            }
        }
    }

    /// The harmonics tell, as the two are not equally late.
    #[test]
    fn long_steps_sound_like_even_ones() {
        use crate::measure::{db, run, sine, tone_level};
        for (index, schematic) in CIRCUITS.iter().enumerate() {
            for peak in [0.001, 0.05, 1.0] {
                let input = sine(330.0, peak, 48_000.0, 48_000);
                let levels = [play, play_fuzz].map(|play| {
                    let output = run(&mut *play(schematic, 48_000.0), &input);
                    [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]
                        .map(|n| db(tone_level(&output, 330.0 * n, 48_000.0)))
                });
                let loudest = levels[0].into_iter().fold(f32::MIN, f32::max);
                for (even, long) in levels[0].iter().zip(&levels[1]) {
                    let is_same = (even - long).abs() < 0.3 || even.max(*long) < loudest - 50.0;
                    assert!(is_same, "{index} at {peak}: {levels:.2?}");
                }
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
