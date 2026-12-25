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

use crate::part::{Node, Part, VT, pair_up, part_turns};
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
/// Volts by which the gate of a transistor may move in one round.
const STRIDE: f64 = 1.0;
/// Frames between looking at the knobs while they move.
const INTERVAL: u32 = 2;
const GLIDE_SECONDS: f32 = 0.03;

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
        /// Between a transistor's base and collector, where it mostly blocks.
        blocks: bool,
    },
    /// One in each direction, with the thermal voltage of both.
    Pair {
        saturation: f64,
        thermal: [f64; 2],
    },
    /// Gate to source.
    Gate {
        beta: f64,
        pinch: f64,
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
        Part::Diode { .. }
        | Part::Pair { .. }
        | Part::SaturatedJfet { .. }
        | Part::Ota { .. }
        | Part::OpAmp { .. } => 1,
        Part::Transistor { .. } | Part::Jfet { .. } => 2,
        _ => 0,
    });
    ports.sum()
}

/// The linear part of the circuit, solved. Matrices are stored by columns.
struct Network<const P: usize> {
    stage: &'static Stage,
    parts: Vec<Part>,
    /// The parts that the matrices are for, unless those are for a rest.
    solved: Vec<Part>,
    rate: f64,
    bends: Vec<Bend>,
    /// Capacitors and inductors.
    stores: usize,
    memories: usize,
    unknowns: usize,
    /// The voltages at the ports from what is known: stores, input, supplies.
    to_ports: Blocks,
    /// Those of the stores and the output from the same, and then from the flows. An
    /// op-amp's flow is its output, and the second one of a channel stays zero.
    to_rest: Blocks,
    /// The part of it that joins ports to ports, by columns.
    kernel: [[f64; P]; P],
    /// How a store follows from its voltage: twice its conductance, and the
    /// factor of its last state.
    renew: Vec<[f64; 2]>,
    /// Room for solving: every row has the unknowns, then the right-hand sides.
    work: Vec<f64>,
    calm: Calm<P>,
    /// Whether it uses that. Steps of changing length need voltages it leaves out.
    glides: bool,
}

/// The network once more, for when every op-amp amplifies without clipping or slewing
/// and no transistor saturates. All of them are then as good as linear and part of the
/// matrices, which leaves far fewer ports, often none.
struct Calm<const P: usize> {
    /// Ports that are linear, and those that are not.
    folded: Vec<usize>,
    lively: Vec<usize>,
    /// Ports of junctions that must block, and up to which voltage they do.
    blocked: Vec<(usize, f64)>,
    /// Nonlinear parts of the lively ports.
    bends: Vec<Bend>,
    /// How far each op-amp moves in a step, and its limits.
    reach: Vec<[f64; 3]>,
    /// The voltages at the lively ports from stores, input, supplies and the last
    /// outputs of op-amps.
    to_lively: Blocks,
    /// The next stores, the output, the next outputs of op-amps and the voltages of
    /// blocked ports from the same, and then from the flows of the lively ones.
    to_rest: Blocks,
    kernel: [[f64; P]; P],
    /// Room for a column of the network: ports, stores, output.
    work: Vec<f64>,
}

impl<const P: usize> Calm<P> {
    fn new(bends: &[Bend], stores: usize) -> Self {
        let (mut folded, mut lively) = (Vec::new(), Vec::new());
        let (mut blocked, mut reach) = (Vec::new(), Vec::new());
        let mut port = 0;
        for bend in bends {
            let ports = port..port + bend.ports();
            match *bend {
                Bend::OpAmp {
                    slew, low, high, ..
                } => reach.push([slew, low, high]),
                Bend::Junction {
                    thermal,
                    blocks: true,
                    ..
                } => blocked.push((port, -BLOCKED * thermal)),
                _ => {}
            }
            port = ports.end;
            if bend.line().is_some() {
                folded.extend(ports);
            } else {
                lively.extend(ports);
            }
        }
        let known = stores + 2 + reach.len();
        let rest = stores + 1 + folded.len();
        Self {
            to_lively: Blocks::new(lively.len(), known),
            to_rest: Blocks::new(rest, known + lively.len()),
            folded,
            lively,
            blocked,
            bends: Vec::with_capacity(P),
            reach,
            kernel: [[0.0; P]; P],
            work: vec![0.0; P + stores + 1],
        }
    }

    /// Finds the flows of the lively ports and their voltages. `N` is their number.
    #[inline]
    fn solve<const N: usize>(&self, given: &[f64], ports: &mut [f64; P], flows: &mut [f64]) {
        let (mut all_given, mut volts, mut all_flows) = ([0.0; N], [0.0; N], [0.0; N]);
        let mut kernel = [[0.0; N]; N];
        for (i, &port) in self.lively.iter().enumerate().take(N) {
            all_given[i] = given[i];
            volts[i] = ports[port];
            for (to, from) in kernel[i].iter_mut().zip(&self.kernel[i]) {
                *to = *from;
            }
        }
        let system = System {
            bends: &self.bends,
            kernel: &kernel,
        };
        system.solve(&all_given, &mut volts, &mut all_flows, (&[], 1.0, false));
        for ((&port, v), (to, flow)) in
            (self.lively.iter().zip(volts)).zip(flows.iter_mut().zip(all_flows))
        {
            ports[port] = v;
            *to = flow;
        }
    }
}

/// A junction this many thermal voltages below zero only leaks.
const BLOCKED: f64 = 10.0;

impl Bend {
    fn ports(&self) -> usize {
        match self {
            Self::Channel { .. } => 2,
            _ => 1,
        }
    }

    /// What flows while it is calm: a constant, the share of an op-amp's last output,
    /// and the slope.
    fn line(&self) -> Option<[f64; 3]> {
        match *self {
            Self::OpAmp {
                gain, low, high, ..
            } => {
                let leak = gain / DC_GAIN;
                let line = [leak * 0.5 * (low + high), 1.0, gain];
                Some(line.map(|x| x / (1.0 + leak)))
            }
            Self::Junction {
                saturation,
                blocks: true,
                ..
            } => Some([-saturation, 0.0, GMIN]),
            _ => None,
        }
    }

    /// Whether [`Self::line`] holds at this voltage.
    #[inline]
    fn is_calm(&self, v: f64, op_amps: &[f64]) -> bool {
        match *self {
            Self::OpAmp {
                gain,
                slew,
                low,
                high,
                memory,
            } => {
                let rise = gain * v;
                rise.abs() <= slew && (low..=high).contains(&(op_amps[memory] + rise))
            }
            Self::Junction {
                thermal,
                blocks: true,
                ..
            } => v < -BLOCKED * thermal,
            _ => true,
        }
    }
}

/// What one channel remembers.
#[derive(Clone, Debug)]
struct State<const P: usize> {
    stores: Vec<f64>,
    ports: [f64; P],
    /// The ports a step earlier, to guess where they go next.
    earlier: [f64; P],
    op_amps: Vec<f64>,
    /// Stores, input, supplies, flows.
    known: Vec<f64>,
    at_ports: Vec<f64>,
    /// Voltages of the stores and at the output. While all is calm: the next stores, the
    /// output, the next outputs of op-amps and the voltages of blocked ports.
    at_rest: Vec<f64>,
    /// Whether everything that can be calm was so in the last step.
    calm: bool,
}

impl<const P: usize> State<P> {
    fn copy(&mut self, other: &Self) {
        self.stores.copy_from_slice(&other.stores);
        self.ports = other.ports;
        self.earlier = other.earlier;
        self.op_amps.copy_from_slice(&other.op_amps);
        self.calm = other.calm;
        self.at_rest.copy_from_slice(&other.at_rest);
    }

    fn is_close(&self, other: &Self) -> bool {
        let close = |a: &[f64], b: &[f64]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-7);
        close(&self.stores, &other.stores)
            // While it is calm, most ports are left alone.
            && (self.calm && other.calm || close(&self.ports, &other.ports))
            && close(&self.op_amps, &other.op_amps)
    }
}

impl<const P: usize> Network<P> {
    fn new(stage: &'static Stage, values: &[f64], rate: f64) -> Self {
        let mut parts = Vec::with_capacity(128);
        (stage.parts)(values, &mut parts);
        pair_up(&mut parts);
        let (mut stores, mut memories) = (0, 0);
        for part in &parts {
            stores += usize::from(matches!(part, Part::Capacitor(..) | Part::Inductor(..)));
            memories += usize::from(matches!(part, Part::OpAmp { .. }));
        }
        let branches = parts.iter().filter(|part| part.has_branch()).count();
        let ports = P;
        let nodes = parts.iter().map(Part::highest_node).max().unwrap_or(0);
        let unknowns = nodes + branches;
        let mut network = Self {
            stage,
            parts,
            solved: Vec::with_capacity(128),
            rate,
            bends: Vec::with_capacity(P),
            stores,
            memories,
            unknowns,
            to_ports: Blocks::new(ports, stores + 2),
            to_rest: Blocks::new(stores + 1, stores + 2 + ports),
            kernel: [[0.0; P]; P],
            renew: vec![[0.0; 2]; stores],
            work: vec![0.0; unknowns * (unknowns + stores + 2 + ports)],
            calm: Calm::new(&[], stores),
            glides: true,
        };
        network.turn(values, true);
        network.calm = Calm::new(&network.bends, stores);
        network
    }

    fn state(&self) -> State<P> {
        State {
            stores: vec![0.0; self.stores],
            ports: [0.0; P],
            earlier: [0.0; P],
            op_amps: vec![0.0; self.memories],
            known: vec![0.0; self.stores + 2 + P],
            at_ports: vec![0.0; P.next_multiple_of(LANES)],
            at_rest: vec![0.0; (self.stores + 1 + P).next_multiple_of(LANES)],
            calm: false,
        }
    }

    /// Solves everything linear for these values of the parameters, in motion or
    /// at rest. Does not allocate.
    fn turn(&mut self, values: &[f64], at_rest: bool) {
        self.parts.clear();
        (self.stage.parts)(values, &mut self.parts);
        pair_up(&mut self.parts);
        // Most knobs only change one of a pedal's stages.
        if !at_rest && self.parts == self.solved {
            return;
        }
        self.solved.clear();
        if !at_rest {
            self.solved.extend_from_slice(&self.parts);
        }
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
                Part::Transformer { near, far, ratio } => {
                    branch += 1;
                    for (node, turns) in part_turns(near, far, ratio) {
                        add(node, branch - 1, -turns);
                        if node > 0 {
                            add(branch, node - 1, turns);
                        }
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
                        blocks: false,
                    });
                    port += 1;
                }
                Part::Pair {
                    a,
                    b,
                    saturation,
                    ideality,
                } => {
                    add(a, bend + port, -1.0);
                    add(b, bend + port, 1.0);
                    self.bends.push(Bend::Pair {
                        saturation,
                        thermal: ideality.map(|n| n * VT),
                    });
                    port += 1;
                }
                Part::SaturatedJfet {
                    drain,
                    source,
                    beta,
                    pinch,
                    ..
                } => {
                    add(drain, bend + port, -1.0);
                    add(source, bend + port, 1.0);
                    self.bends.push(Bend::Gate { beta, pinch });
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
                    for (near, far, beta, blocks) in [
                        (emitter, collector, forward, false),
                        (collector, emitter, reverse, true),
                    ] {
                        add(far, bend + port, -sign);
                        add(near, bend + port, sign * (1.0 + 1.0 / beta));
                        add(base, bend + port, -sign / beta);
                        self.bends.push(Bend::Junction {
                            saturation,
                            thermal: VT,
                            blocks,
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
        if self.glides && !at_rest {
            self.fold();
        }
    }

    /// Picks the voltages that matter out of the solution.
    fn read(&mut self, width: usize) {
        let (n, stores, ports) = (self.unknowns, self.stores, P);
        let work = &self.work;
        let (to_ports, to_rest, kernel) = (&mut self.to_ports, &mut self.to_rest, &mut self.kernel);
        // Rows are the ports, then the stores, then the output.
        let mut read = |row: usize, a: Node, b: Node, sign: f64| {
            let at = |node: Node, column: usize| match node {
                0 => 0.0,
                node => work[(node - 1) * width + n + column],
            };
            for column in 0..stores + 2 + ports {
                let value = sign * (at(a, column) - at(b, column));
                if row >= ports {
                    to_rest.set(row - ports, column, value);
                } else if column < stores + 2 {
                    to_ports.set(row, column, value);
                } else {
                    kernel[column - stores - 2][row] = value;
                }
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
                Part::Pair { a, b, .. } => {
                    read(port, a, b, 1.0);
                    port += 1;
                }
                Part::SaturatedJfet { gate, source, .. } => {
                    read(port, gate, source, 1.0);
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
    }

    /// Makes the calm parts linear.
    fn fold(&mut self) {
        let Self {
            calm,
            to_ports,
            to_rest,
            kernel,
            bends,
            renew,
            ..
        } = self;
        let stores = self.stores;
        let Calm {
            folded,
            lively,
            blocked,
            bends: calm_bends,
            reach,
            to_lively,
            to_rest: calm_to_rest,
            kernel: calm_kernel,
            work,
        } = calm;
        // A voltage of the network, those at the ports first, from what is known or
        // what flows.
        let volts = |row: usize, column: usize| match (row < P, column < stores + 2) {
            (true, true) => to_ports.get(row, column),
            (true, false) => kernel[column - stores - 2][row],
            _ => to_rest.get(row - P, column),
        };
        let add = |work: &mut [f64], flows: &[f64; P]| {
            for (port, flow) in flows.iter().enumerate().filter(|(_, flow)| **flow != 0.0) {
                for (row, to) in work.iter_mut().enumerate() {
                    *to += flow * volts(row, stores + 2 + port);
                }
            }
        };
        // What flows in the parts to fold is c + s v, so for their voltages
        // (1 - K S) v = known + K c + what the lively ones add.
        let mut lines = [[0.0; 3]; P];
        calm_bends.clear();
        let mut port = 0;
        for bend in bends.iter() {
            match bend.line() {
                Some(line) => lines[port] = line,
                None => calm_bends.push(*bend),
            }
            port += bend.ports();
        }
        let mut system = [[0.0; P]; P];
        for (i, row) in system.iter_mut().enumerate() {
            row[i] = 1.0;
        }
        for &column in folded.iter() {
            for &row in folded.iter() {
                system[row][column] -= kernel[column][row] * lines[column][2];
            }
        }
        let known = stores + 2 + reach.len();
        for index in 0..known + lively.len() {
            // Flows that this column causes by itself.
            let mut flows = [0.0; P];
            let mut last = None;
            if index < stores + 2 {
                for (row, to) in work.iter_mut().enumerate() {
                    *to = volts(row, index);
                }
                if index == stores + 1 {
                    folded.iter().for_each(|&port| flows[port] = lines[port][0]);
                }
            } else {
                work.fill(0.0);
                if index < known {
                    let mut port = 0;
                    for bend in bends.iter() {
                        if matches!(*bend, Bend::OpAmp { memory, .. } if memory == index - stores - 2)
                        {
                            flows[port] = lines[port][1];
                            last = Some(port);
                        }
                        port += bend.ports();
                    }
                } else {
                    flows[lively[index - known]] = 1.0;
                }
            }
            add(work, &flows);
            let constant = flows;
            // Lets the voltages it causes flow through the parts to fold.
            let mut at_folded = [0.0; P];
            folded.iter().for_each(|&port| at_folded[port] = work[port]);
            let at_folded = settle(&mut system.clone(), at_folded);
            let mut flows = [0.0; P];
            for &port in folded.iter() {
                flows[port] = lines[port][2] * at_folded[port];
            }
            add(work, &flows);

            for (row, &port) in lively.iter().enumerate() {
                if index < known {
                    to_lively.set(row, index, work[port]);
                } else {
                    calm_kernel[index - known][row] = work[port];
                }
            }
            for (row, [gain, keep]) in renew.iter().enumerate() {
                let kept = if row == index { *keep } else { 0.0 };
                calm_to_rest.set(row, index, gain * work[P + row] + kept);
            }
            calm_to_rest.set(stores, index, work[P + stores]);
            let mut port = 0;
            for bend in bends.iter() {
                if let Bend::OpAmp { memory, .. } = *bend {
                    let own = if index == stores + 1 || last == Some(port) {
                        constant[port]
                    } else {
                        0.0
                    };
                    let next = lines[port][2] * work[port] + own;
                    calm_to_rest.set(stores + 1 + memory, index, next);
                }
                port += bend.ports();
            }
            for (i, (port, _)) in blocked.iter().enumerate() {
                let row = stores + 1 + reach.len() + i;
                calm_to_rest.set(row, index, work[*port]);
            }
        }
    }

    /// Takes a step and returns the output, as long as everything that can be calm is
    /// so. Otherwise it only guesses where the ports go.
    #[inline]
    fn glide(&self, state: &mut State<P>, input: f64) -> Option<f64> {
        let (calm, stores) = (&self.calm, self.stores);
        let op_amps = calm.reach.len();
        let known = stores + 2 + op_amps;
        state.known[..stores].copy_from_slice(&state.stores);
        state.known[stores..stores + 2].copy_from_slice(&[input, 1.0]);
        state.known[stores + 2..known].copy_from_slice(&state.op_amps);
        let (given, flows) = state.known.split_at_mut(known);
        calm.to_lively.multiply(given, &mut state.at_ports);
        let (at, ports) = (&state.at_ports, &mut state.ports);
        match calm.lively.len() {
            0 => {}
            1 => calm.solve::<1>(at, ports, flows),
            2 => calm.solve::<2>(at, ports, flows),
            3 => calm.solve::<3>(at, ports, flows),
            4 => calm.solve::<4>(at, ports, flows),
            _ => calm.solve::<P>(at, ports, flows),
        }
        calm.to_rest.multiply(&state.known, &mut state.at_rest);

        let (next_stores, rest) = state.at_rest.split_at(stores);
        let (next, blocked) = rest[1..].split_at(op_amps);
        let blocks = blocked
            .iter()
            .zip(&calm.blocked)
            .all(|(v, (_, most))| v < most);
        let steps = next.iter().zip(&state.op_amps).zip(&calm.reach);
        let mut amplifies = steps.map(|((next, last), [slew, low, high])| {
            (next - last).abs() <= *slew && (*low..=*high).contains(next)
        });
        if blocks && amplifies.all(|calm| calm) {
            for (store, next) in state.stores.iter_mut().zip(next_stores) {
                *store = flush(*next);
            }
            state.op_amps.copy_from_slice(next);
            return Some(rest[0]);
        }
        for (v, (port, most)) in blocked.iter().zip(&calm.blocked) {
            // Too high a guess would mean an enormous current.
            state.ports[*port] = v.min(*most);
        }
        let mut port = 0;
        for bend in &self.bends {
            if let Bend::OpAmp { gain, memory, .. } = *bend {
                state.ports[port] = (next[memory] - state.op_amps[memory]) / gain;
            }
            port += bend.ports();
        }
        None
    }

    #[inline]
    fn is_calm(&self, ports: &[f64], op_amps: &[f64]) -> bool {
        let mut port = 0;
        self.bends.iter().all(|bend| {
            let v = ports[port];
            port += bend.ports();
            bend.is_calm(v, op_amps)
        })
    }

    /// Finds the voltages for this input. `power` is how far the supply is up;
    /// `at_rest` treats op-amps as they are after a long time.
    #[inline]
    fn solve(&self, state: &mut State<P>, input: f64, power: f64, at_rest: bool) {
        let stores = self.stores;
        state.known[..stores].copy_from_slice(&state.stores);
        state.known[stores..stores + 2].copy_from_slice(&[input, power]);
        if P > 0 {
            (self.to_ports).multiply(&state.known[..stores + 2], &mut state.at_ports);
            let (mut given, mut flows) = ([0.0; P], [0.0; P]);
            given.copy_from_slice(&state.at_ports[..P]);
            let system = System {
                bends: &self.bends,
                kernel: &self.kernel,
            };
            let context = (&state.op_amps[..], power, at_rest);
            system.solve(&given, &mut state.ports, &mut flows, context);
            state.known[stores + 2..].copy_from_slice(&flows);
        }
        self.to_rest.multiply(&state.known, &mut state.at_rest);
    }

    /// Advances one step and returns the voltage at the output.
    #[inline]
    fn tick(&self, state: &mut State<P>, input: f64) -> f64 {
        let now = state.ports;
        for (port, earlier) in state.ports.iter_mut().zip(&state.earlier) {
            *port += (*port - earlier).clamp(-0.01, 0.01);
        }
        state.earlier = now;
        if state.calm
            && let Some(output) = self.glide(state, input)
        {
            return output;
        }
        self.solve(state, input, 1.0, false);
        state.calm = self.glides && self.is_calm(&state.ports, &state.op_amps);
        let voltages = &state.at_rest;
        for ((store, voltage), [gain, keep]) in
            state.stores.iter_mut().zip(voltages).zip(&self.renew)
        {
            *store = flush(gain * voltage + keep * *store);
        }
        self.remember(state, 1.0, false);
        state.at_rest[self.stores]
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
            let voltage = state.at_rest[store.min(self.stores)];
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
        state.calm = false;
        // In motion an op-amp needs a little voltage to hold its output.
        for _ in 0..8 {
            self.tick(state, input);
        }
        state.at_rest[self.stores]
    }
}

/// Voltages at ports that depend on each other through a kernel.
struct System<'a, const P: usize> {
    bends: &'a [Bend],
    kernel: &'a [[f64; P]; P],
}

impl<const P: usize> System<'_, P> {
    /// Finds what flows in the nonlinear parts by Newton's method, for the voltages
    /// that are given and the last outputs of the op-amps.
    #[inline(always)]
    fn solve(
        &self,
        given: &[f64; P],
        ports: &mut [f64; P],
        flows: &mut [f64; P],
        (op_amps, power, at_rest): (&[f64], f64, bool),
    ) {
        let rounds = if at_rest { 200 } else { MAX_ROUNDS };
        for round in 0..rounds {
            // Slopes of every flow with its own port, and with the next one.
            let mut slopes = [[0.0; 2]; P];
            let mut port = 0;
            for bend in self.bends {
                let v = &ports[port..];
                match *bend {
                    Bend::Junction {
                        saturation,
                        thermal,
                        ..
                    } => {
                        let e = saturation * (v[0] / thermal).min(200.0).exp();
                        flows[port] = e - saturation + GMIN * v[0];
                        slopes[port][0] = e / thermal + GMIN;
                        port += 1;
                    }
                    Bend::Pair {
                        saturation,
                        thermal,
                    } => {
                        let exp = |v: f64, thermal: f64| {
                            let scale = 1.0 / thermal;
                            let e = saturation * (v * scale).clamp(-200.0, 200.0).exp();
                            (e, e * scale)
                        };
                        let [on, back] = thermal;
                        let (forward, rise) = exp(v[0], on);
                        let (backward, fall) = if on == back {
                            let e = saturation * saturation / forward;
                            (e, rise * e / forward)
                        } else {
                            exp(-v[0], back)
                        };
                        flows[port] = forward - backward + GMIN * v[0];
                        slopes[port][0] = rise + fall + GMIN;
                        port += 1;
                    }
                    Bend::Gate { beta, pinch } => {
                        let open = (v[0] - pinch).max(0.0);
                        flows[port] = beta * open * open;
                        slopes[port][0] = 2.0 * beta * open;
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
                        let last = op_amps[memory];
                        (flows[port], slopes[port][0]) = amplify(bend, v[0], last, power, at_rest);
                        port += 1;
                    }
                }
            }

            // Solves (1 - K S) d = given + K flows - v for the change d.
            let mut m = [[0.0; P]; P];
            let mut rest = [0.0; P];
            for row in 0..P {
                rest[row] = given[row] - ports[row];
                m[row][row] = 1.0;
            }
            for (column, k) in self.kernel.iter().enumerate() {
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
            for bend in self.bends {
                let (v, d) = (ports[port], damping * change[port]);
                match *bend {
                    Bend::Junction {
                        saturation,
                        thermal,
                        ..
                    } => {
                        let held = hold(v + d, v, saturation, thermal);
                        settled &= (held - v).abs() < 0.02 * thermal && held == v + d;
                        ports[port] = held;
                        flows[port] += slopes[port][0] * (held - v);
                        port += 1;
                    }
                    Bend::Pair {
                        saturation,
                        thermal,
                    } => {
                        let side = 1.0_f64.copysign(v + d);
                        let thermal = thermal[usize::from(side < 0.0)];
                        let held = side * hold(side * (v + d), side * v, saturation, thermal);
                        settled &= (held - v).abs() < 0.02 * thermal && held == v + d;
                        ports[port] = held;
                        flows[port] += slopes[port][0] * (held - v);
                        port += 1;
                    }
                    Bend::Gate { .. } => {
                        let d = d.clamp(-STRIDE, STRIDE);
                        settled &= d.abs() < 1e-4;
                        flows[port] += slopes[port][0] * d;
                        ports[port] += d;
                        port += 1;
                    }
                    Bend::Channel { .. } => {
                        // Its current grows with the square of the voltage, so long
                        // strides overshoot more and more.
                        let next = (damping * change[port + 1]).clamp(-STRIDE, STRIDE);
                        let d = d.clamp(-STRIDE, STRIDE);
                        settled &= d.abs().max(next.abs()) < 1e-4;
                        flows[port] += slopes[port][0] * d + slopes[port][1] * next;
                        ports[port] += d;
                        ports[port + 1] += next;
                        port += 2;
                    }
                    Bend::Tanh { .. } => {
                        settled &= d.abs() < 1e-4;
                        flows[port] += slopes[port][0] * d;
                        ports[port] += d;
                        port += 1;
                    }
                    Bend::OpAmp { memory, .. } => {
                        let last = op_amps[memory];
                        let held = hold_op_amp(bend, v + d, v, last, power, at_rest);
                        let guess = flows[port] + slopes[port][0] * (held - v);
                        ports[port] = held;
                        flows[port] = amplify(bend, held, last, power, at_rest).0;
                        settled &= (flows[port] - guess).abs() < 1e-5 && held == v + d;
                        port += 1;
                    }
                }
            }
            if settled && (round > 0 || !at_rest) {
                break;
            }
        }
    }
}

/// Rows that are calculated together.
const LANES: usize = 4;

/// A matrix in blocks of a few rows, each stored by columns, so that a product
/// keeps its sums at hand.
struct Blocks {
    columns: usize,
    values: Vec<[f64; LANES]>,
}

impl Blocks {
    fn new(rows: usize, columns: usize) -> Self {
        Self {
            columns,
            values: vec![[0.0; LANES]; rows.div_ceil(LANES) * columns],
        }
    }

    fn set(&mut self, row: usize, column: usize, value: f64) {
        self.values[row / LANES * self.columns + column][row % LANES] = value;
    }

    fn get(&self, row: usize, column: usize) -> f64 {
        self.values[row / LANES * self.columns + column][row % LANES]
    }

    /// The length of `product` is a multiple of [`LANES`].
    #[inline]
    fn multiply(&self, x: &[f64], product: &mut [f64]) {
        let blocks = self.values.chunks_exact(self.columns);
        for (block, sums) in blocks.zip(product.as_chunks_mut::<LANES>().0) {
            let mut sum = [0.0; LANES];
            for (column, x) in block.iter().zip(x) {
                for (sum, k) in sum.iter_mut().zip(column) {
                    *sum += k * x;
                }
            }
            *sums = sum;
        }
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

/// Stops an op-amp that comes from where its output cannot follow at the corner of
/// where it can. Otherwise Newton's method may jump over that narrow range forever,
/// from clipping to slewing the other way and back.
#[inline]
fn hold_op_amp(op_amp: &Bend, v: f64, from: f64, last: f64, power: f64, at_rest: bool) -> f64 {
    let Bend::OpAmp {
        gain,
        slew,
        low,
        high,
        ..
    } = *op_amp
    else {
        return v;
    };
    let (low, high) = (low * power, high * power);
    let middle = 0.5 * (low + high);
    let (start, end) = if at_rest {
        ((low - middle) / DC_GAIN, (high - middle) / DC_GAIN)
    } else {
        let leak = gain / DC_GAIN;
        let rise = |rail: f64| (1.0 + leak) * rail - last - leak * middle;
        (rise(low).max(-slew) / gain, rise(high).min(slew) / gain)
    };
    let inside = 1e-9 * (end - start);
    if from < start && v > start {
        start + inside
    } else if from > end && v < end {
        end - inside
    } else {
        v
    }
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

/// Solves a small system by Gaussian elimination. Rows only change places when they
/// have to, because looking for the best one takes longer than all the rest. That is
/// good enough here: the matrix is the identity plus something.
#[inline]
fn settle<const P: usize>(m: &mut [[f64; P]; P], mut x: [f64; P]) -> [f64; P] {
    const SMALL: f64 = 0.1;
    let mut scales = [0.0; P];
    for i in 0..P {
        if m[i][i].abs() < SMALL {
            let size = |row: &usize| m[*row][i].abs();
            let pivot = (i..P).max_by(|a, b| size(a).total_cmp(&size(b)));
            let pivot = pivot.unwrap_or(i);
            m.swap(i, pivot);
            x.swap(i, pivot);
        }
        let (above, below) = m.split_at_mut(i + 1);
        let top = &above[i];
        let scale = 1.0 / top[i];
        scales[i] = scale;
        let (known, rest) = x.split_at_mut(i + 1);
        for (line, x) in below.iter_mut().zip(rest) {
            let factor = line[i] * scale;
            // All of it, because a fixed length is faster.
            for (a, t) in line.iter_mut().zip(top) {
                *a -= factor * t;
            }
            *x -= factor * known[i];
        }
    }
    for i in (0..P).rev() {
        let known: f64 = (i + 1..P).map(|j| m[i][j] * x[j]).sum();
        x[i] = (x[i] - known) * scales[i];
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
        let voltages = &self.state.at_rest;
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
            let [long, short] = [0.5, SPLIT as f64].map(|steps| {
                let mut network = Network::<P>::new(stage, values, steps * rate);
                network.glides = false;
                network
            });
            let strides = [Stride::new(&long), Stride::new(&long)];
            return Box::new(Striding {
                long,
                short,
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
    pair_up(&mut parts);
    any_of!(count_ports(&parts), 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16)
}

/// A stage that runs at twice the rate, on inputs that move evenly from step to step,
/// and hands on the mean of both halves.
struct Halved {
    player: Box<dyn Player>,
    input: [f64; 2],
}

impl Player for Halved {
    fn rest(&mut self, values: &[f64], input: f64) -> f64 {
        self.input = [input; 2];
        self.player.rest(values, input)
    }

    fn turn(&mut self, values: &[f64]) {
        self.player.turn(values);
    }

    fn part(&mut self) {
        self.input[1] = self.input[0];
        self.player.part();
    }

    fn is_together(&self) -> bool {
        let [left, right] = self.input;
        (left - right).abs() < 1e-7 && self.player.is_together()
    }

    fn tick(&mut self, x: [f64; 2], linked: bool) -> [f64; 2] {
        let middle = [0, 1].map(|i| 0.5 * (self.input[i] + x[i]));
        self.input = x;
        let first = self.player.tick(middle, linked);
        let second = self.player.tick(x, linked);
        [0, 1].map(|i| 0.5 * (first[i] + second[i]))
    }
}

/// Which steps a schematic is played in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pace {
    Even,
    Striding,
}

/// An effect that plays a schematic.
pub(crate) fn play(schematic: &'static Schematic, rate: f32) -> Box<dyn Effect> {
    play_at(schematic, rate, Pace::Even, &[])
}

/// The same for pedals that jump between the ends of their range, as fuzz does,
/// see [`Striding`].
pub(crate) fn play_fuzz(schematic: &'static Schematic, rate: f32) -> Box<dyn Effect> {
    play_at(schematic, rate, Pace::Striding, &[])
}

/// The same as [`play`] with these stages at twice the rate, for diodes that turn an
/// op-amp's already steep edges into far steeper ones, which would alias.
/// One that is listed twice runs at four times the rate.
pub(crate) fn play_finely(
    schematic: &'static Schematic,
    rate: f32,
    halved: &[usize],
) -> Box<dyn Effect> {
    play_at(schematic, rate, Pace::Even, halved)
}

fn play_at(
    schematic: &'static Schematic,
    rate: f32,
    pace: Pace,
    halved: &[usize],
) -> Box<dyn Effect> {
    let oversampler = Oversampler::new(rate);
    let ticks = (rate * GLIDE_SECONDS) as u32 / INTERVAL;
    let specs = schematic.params.iter();
    let values: Vec<f64> = specs.clone().map(|spec| f64::from(spec.default)).collect();
    let fine = f64::from(rate * oversampler.factor());
    let stages = schematic.stages.iter();
    let player_at = |(index, stage): (usize, &'static Stage)| -> Box<dyn Player> {
        let times = halved.iter().filter(|&&stage| stage == index).count();
        let rate = (0..times).fold(fine, |rate, _| 2.0 * rate);
        (0..times).fold(player(stage, &values, rate, pace), |player, _| {
            let input = [0.0; 2];
            Box::new(Halved { player, input })
        })
    };
    let mut live = Live {
        schematic,
        stages: stages.enumerate().map(player_at).collect(),
        linked: true,
        oversampler,
        knobs: specs
            .map(|spec| Ramp::new(encode(spec, spec.default), ticks))
            .collect(),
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
    values: Vec<f64>,
    until_update: u32,
}

impl Live {
    fn read_knobs(&mut self) {
        let specs = self.schematic.params.iter();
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

impl Effect for Live {
    fn set_param(&mut self, index: usize, value: f32) {
        if let Some(spec) = self.schematic.params.get(index) {
            self.knobs[index].set(encode(spec, value));
        }
    }

    fn reset(&mut self) {
        self.knobs.iter_mut().for_each(Ramp::snap);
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
                if self.knobs.iter().any(|knob| !knob.is_settled()) {
                    self.knobs.iter_mut().for_each(|knob| {
                        knob.tick();
                    });
                    self.read_knobs();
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
