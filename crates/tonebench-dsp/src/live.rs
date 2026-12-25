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
    /// Two diodes in opposite directions, with the thermal voltage of each.
    Pair {
        saturation: f64,
        thermal: [f64; 2],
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
        /// What its finite gain at DC leaves of the output after a step.
        keep: f64,
        slew: f64,
        low: f64,
        high: f64,
        /// Index of its last output.
        memory: usize,
    },
}

/// Voltages that the nonlinear parts depend on.
fn count_ports(parts: &[Part]) -> usize {
    let ports = parts.iter().enumerate().map(|(i, part)| match part {
        Part::Diode { .. } if ends_pair(parts, i) => 0,
        Part::Diode { .. } | Part::Ota { .. } | Part::OpAmp { .. } => 1,
        Part::Transistor { .. } | Part::Jfet { .. } => 2,
        _ => 0,
    });
    ports.sum()
}

/// Whether this part is a diode and the one before it a like diode turned around.
/// The first of them then stands for both.
fn ends_pair(parts: &[Part], index: usize) -> bool {
    let is_twin = |index: usize| {
        index > 0
            && match (&parts[index - 1], &parts[index]) {
                (
                    Part::Diode {
                        from: a,
                        to: b,
                        saturation: i,
                        ..
                    },
                    Part::Diode {
                        from,
                        to,
                        saturation,
                        ..
                    },
                ) => a == to && b == from && i == saturation,
                _ => false,
            }
    };
    // Of three in a row, the last one is on its own.
    is_twin(index) && !(is_twin(index - 1) && !(index > 1 && is_twin(index - 2)))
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
    calm: Calm<P>,
}

/// The network once more, for when every op-amp amplifies without clipping or slewing
/// and no transistor saturates. All of them are then as good as linear and part of the
/// matrices, which leaves far fewer ports, often none, and one product for a step.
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
    /// Rows: lively ports, blocked ports, the next stores, the next outputs of
    /// op-amps, output. Columns: stores, input, supplies, the last outputs of op-amps.
    from_known: Vec<f64>,
    /// Columns: lively ports.
    from_bends: Vec<f64>,
    kernel: [[f64; P]; P],
    /// Room for the same with the rows of the network.
    work: Vec<f64>,
}

impl<const P: usize> Calm<P> {
    fn new(bends: &[Bend], stores: usize) -> Self {
        let mut calm = Self {
            folded: Vec::new(),
            lively: Vec::new(),
            blocked: Vec::new(),
            bends: Vec::with_capacity(P),
            reach: Vec::new(),
            from_known: Vec::new(),
            from_bends: Vec::new(),
            kernel: [[0.0; P]; P],
            work: vec![0.0; P + stores + 1],
        };
        let mut port = 0;
        for bend in bends {
            let ports = port..port + bend.ports();
            match *bend {
                Bend::OpAmp {
                    slew, low, high, ..
                } => calm.reach.push([slew, low, high]),
                Bend::Junction {
                    thermal,
                    blocks: true,
                    ..
                } => calm.blocked.push((port, -10.0 * thermal)),
                _ => {}
            }
            port = ports.end;
            if bend.line().is_some() {
                calm.folded.extend(ports);
            } else {
                calm.lively.extend(ports);
            }
        }
        // As many as the network has.
        let rows = P + stores + 1;
        calm.from_known = vec![0.0; rows * (stores + 2 + calm.reach.len())];
        calm.from_bends = vec![0.0; rows * calm.lively.len()];
        calm
    }

    /// Adds what the lively parts do to the rows, which hold the rest. `N` is their
    /// number of ports, or more.
    #[inline]
    fn solve<const N: usize>(&self, rows: &mut [f64], last: &mut [f64; P]) {
        let (mut given, mut ports, mut flows) = ([0.0; N], [0.0; N], [0.0; N]);
        let mut kernel = [[0.0; N]; N];
        for (i, &port) in self.lively.iter().enumerate().take(N) {
            given[i] = rows[i];
            ports[i] = last[port];
            for (to, from) in kernel[i].iter_mut().zip(&self.kernel[i]) {
                *to = *from;
            }
        }
        let system = System {
            bends: &self.bends,
            kernel: &kernel,
        };
        system.solve(&given, &mut ports, &mut flows, (&[], 1.0, false));
        for (column, flow) in self.from_bends.chunks_exact(rows.len()).zip(&flows) {
            accumulate(rows, column, *flow);
        }
        for (&port, v) in self.lively.iter().zip(ports) {
            last[port] = v;
        }
    }
}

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
                ..
            } => {
                let rise = gain * v;
                rise.abs() <= slew && (low..=high).contains(&(op_amps[memory] + rise))
            }
            Self::Junction {
                thermal,
                blocks: true,
                ..
            } => v < -10.0 * thermal,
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
    rows: Vec<f64>,
    /// Room for what multiplies the known columns.
    known: Vec<f64>,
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
        let mut network = Self {
            stage,
            parts,
            solved: Vec::with_capacity(128),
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
            calm: Calm::new(&[], stores),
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
            rows: vec![0.0; P + self.stores + 1],
            known: vec![0.0; self.stores + 2 + self.memories],
            calm: false,
        }
    }

    /// Solves everything linear for these values of the parameters, in motion or
    /// at rest. Does not allocate.
    fn turn(&mut self, values: &[f64], at_rest: bool) {
        self.parts.clear();
        (self.stage.parts)(values, &mut self.parts);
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
        for (i, part) in self.parts.iter().enumerate() {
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
                Part::Diode { .. } if ends_pair(&self.parts, i) => {}
                Part::Diode {
                    from,
                    to,
                    saturation,
                    ideality,
                } => {
                    add(from, bend + port, -1.0);
                    add(to, bend + port, 1.0);
                    let thermal = ideality * VT;
                    let other = match self.parts.get(i + 1) {
                        Some(&Part::Diode { ideality, .. }) if ends_pair(&self.parts, i + 1) => {
                            Some(ideality * VT)
                        }
                        _ => None,
                    };
                    self.bends.push(match other {
                        Some(other) => Bend::Pair {
                            saturation,
                            thermal: [thermal, other],
                        },
                        None => Bend::Junction {
                            saturation,
                            thermal,
                            blocks: false,
                        },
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
                    let gain = std::f64::consts::TAU * bandwidth / self.rate;
                    self.bends.push(Bend::OpAmp {
                        gain,
                        keep: 1.0 / (1.0 + gain / DC_GAIN),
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
        if !at_rest {
            self.fold();
        }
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
        for (i, part) in self.parts.iter().enumerate() {
            match *part {
                Part::Capacitor(a, b, _) | Part::Inductor(a, b, _) => {
                    read(store, a, b, 1.0);
                    store += 1;
                }
                Part::Diode { .. } if ends_pair(&self.parts, i) => {}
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
        read(ports + stores, self.stage.output, 0, 1.0);
        for (column, from) in self
            .kernel
            .iter_mut()
            .zip(self.from_bends.chunks_exact(rows))
        {
            column.copy_from_slice(&from[..P]);
        }
    }

    /// Makes the calm parts linear.
    fn fold(&mut self) {
        let rows = P + self.stores + 1;
        let calm = &mut self.calm;
        let folded = &calm.folded;
        // What flows in the parts to fold is c + s v, so for their voltages
        // (1 - K S) v = known + K c + what the lively ones add.
        let mut lines = [[0.0; 3]; P];
        calm.bends.clear();
        let mut port = 0;
        for bend in &self.bends {
            match bend.line() {
                Some(line) => lines[port] = line,
                None => calm.bends.push(*bend),
            }
            port += bend.ports();
        }
        let mut system = [[0.0; P]; P];
        for (i, row) in system.iter_mut().enumerate() {
            row[i] = 1.0;
        }
        for &column in folded {
            for &row in folded {
                system[row][column] -= self.kernel[column][row] * lines[column][2];
            }
        }
        // Lets the voltages it causes there flow through the parts to fold.
        let bends = &self.from_bends;
        let spread = |column: &mut [f64]| {
            let mut known = [0.0; P];
            for &row in folded {
                known[row] = column[row];
            }
            let volts = settle(&mut system.clone(), known);
            for &port in folded {
                accumulate(
                    column,
                    &bends[port * rows..][..rows],
                    lines[port][2] * volts[port],
                );
            }
        };
        // Picks what a step needs out of a column of the network. What an op-amp puts
        // out follows from its voltage, and the next state of a store from its own.
        let (bends_list, renew, stores) = (&self.bends, &self.renew, self.stores);
        let (lively, blocked) = (&calm.lively, &calm.blocked);
        let pick = |from: &[f64], to: &mut [f64]| {
            let ports = lively.iter().chain(blocked.iter().map(|(port, _)| port));
            let mut to = to.iter_mut();
            for (&port, to) in ports.zip(&mut to) {
                *to = from[port];
            }
            for ((from, [gain, _]), to) in from[P..].iter().zip(renew).zip(&mut to) {
                *to = gain * from;
            }
            let mut port = 0;
            for bend in bends_list {
                if matches!(bend, Bend::OpAmp { .. })
                    && let Some(to) = to.next()
                {
                    *to = lines[port][2] * from[port];
                }
                port += bend.ports();
            }
            if let Some(to) = to.next() {
                *to = voltages_output(from);
            }
        };
        let picked = calm.lively.len() + calm.blocked.len();
        let work = &mut calm.work[..];
        let mut columns = calm.from_known.chunks_exact_mut(rows);
        for (index, from) in self.from_known.chunks_exact(rows).enumerate() {
            let Some(to) = columns.next() else { return };
            work.copy_from_slice(from);
            let is_supply = index == stores + 1;
            if is_supply {
                for &port in folded {
                    accumulate(work, &bends[port * rows..][..rows], lines[port][0]);
                }
            }
            spread(work);
            pick(work, to);
            if index < stores {
                to[picked + index] += renew[index][1];
            }
            if is_supply {
                let mut port = 0;
                let mut memory = 0;
                for bend in bends_list {
                    if matches!(bend, Bend::OpAmp { .. }) {
                        to[picked + stores + memory] += lines[port][0];
                        memory += 1;
                    }
                    port += bend.ports();
                }
            }
        }
        let mut port = 0;
        for bend in bends_list {
            if let Bend::OpAmp { memory, .. } = *bend {
                let Some(to) = columns.next() else { return };
                work.fill(0.0);
                accumulate(work, &bends[port * rows..][..rows], lines[port][1]);
                spread(work);
                pick(work, to);
                to[picked + stores + memory] += lines[port][1];
            }
            port += bend.ports();
        }
        let columns = calm.from_bends.chunks_exact_mut(rows);
        for ((i, &port), to) in lively.iter().enumerate().zip(columns) {
            work.copy_from_slice(&bends[port * rows..][..rows]);
            spread(work);
            pick(work, to);
            for (row, &from) in lively.iter().enumerate() {
                calm.kernel[i][row] = work[from];
            }
        }
    }

    /// Takes a step and returns the output, as long as everything that can be calm is
    /// so. Otherwise it only guesses where the ports go.
    #[inline]
    fn glide(&self, state: &mut State<P>, input: f64) -> Option<f64> {
        let calm = &self.calm;
        let values = &mut state.rows[..P + self.stores + 1];
        values.fill(0.0);
        state.known[..self.stores].copy_from_slice(&state.stores);
        state.known[self.stores..][..2].copy_from_slice(&[input, 1.0]);
        state.known[self.stores + 2..].copy_from_slice(&state.op_amps);
        combine(values, &calm.from_known, &state.known);
        match calm.lively.len() {
            0 => {}
            1 => calm.solve::<1>(values, &mut state.ports),
            2 => calm.solve::<2>(values, &mut state.ports),
            3 => calm.solve::<3>(values, &mut state.ports),
            4 => calm.solve::<4>(values, &mut state.ports),
            _ => calm.solve::<P>(values, &mut state.ports),
        }
        let (blocked, next) = values[calm.lively.len()..].split_at(calm.blocked.len());
        let (stores, op_amps) = next.split_at(self.stores);
        let blocks = blocked
            .iter()
            .zip(&calm.blocked)
            .all(|(v, (_, most))| v < most);
        let amplifies = op_amps.iter().zip(&state.op_amps).zip(&calm.reach);
        let mut amplifies = amplifies.map(|((next, last), [slew, low, high])| {
            (next - last).abs() <= *slew && (*low..=*high).contains(next)
        });
        if blocks && amplifies.all(|calm| calm) {
            for (store, next) in state.stores.iter_mut().zip(stores) {
                *store = flush(*next);
            }
            for (last, next) in state.op_amps.iter_mut().zip(op_amps) {
                *last = *next;
            }
            return Some(voltages_output(values));
        }
        for (v, (port, most)) in blocked.iter().zip(&calm.blocked) {
            // Too high a guess would mean an enormous current.
            state.ports[*port] = v.min(*most);
        }
        let mut port = 0;
        for bend in &self.bends {
            if let Bend::OpAmp { gain, memory, .. } = *bend {
                state.ports[port] = (op_amps[memory] - state.op_amps[memory]) / gain;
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
        let rows = P + self.stores + 1;
        let values = &mut state.rows[..rows];
        values.fill(0.0);
        state.known[self.stores..][..2].copy_from_slice(&[input, power]);
        state.known[..self.stores].copy_from_slice(&state.stores);
        combine(values, &self.from_known, &state.known[..self.stores + 2]);
        if P == 0 {
            return;
        }
        let (mut given, mut flows) = ([0.0; P], [0.0; P]);
        given.copy_from_slice(&state.rows[..P]);
        let system = System {
            bends: &self.bends,
            kernel: &self.kernel,
        };
        let context = (&state.op_amps[..], power, at_rest);
        system.solve(&given, &mut state.ports, &mut flows, context);
        for (column, flow) in self.from_bends.chunks_exact(rows).zip(&flows) {
            accumulate(&mut state.rows, column, *flow);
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
        if state.calm
            && let Some(output) = self.glide(state, input)
        {
            return output;
        }
        self.solve(state, input, 1.0, false);
        state.calm = self.is_calm(&state.ports, &state.op_amps);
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
        state.calm = false;
        // In motion an op-amp needs a little voltage to hold its output.
        for _ in 0..8 {
            self.tick(state, input);
        }
        voltages_output(&state.rows)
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
                        let (e, slope) = exponential(v[0], saturation, thermal);
                        flows[port] = e - saturation + GMIN * v[0];
                        slopes[port][0] = slope + GMIN;
                        port += 1;
                    }
                    Bend::Pair {
                        saturation,
                        thermal,
                    } => {
                        let (on, rise) = exponential(v[0], saturation, thermal[0]);
                        let (back, fall) = if thermal[0] == thermal[1] {
                            let back = saturation * saturation / on;
                            (back, back / thermal[1])
                        } else {
                            exponential(-v[0], saturation, thermal[1])
                        };
                        flows[port] = on - back + 2.0 * GMIN * v[0];
                        slopes[port][0] = rise + fall + 2.0 * GMIN;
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
                        settled &= (held - v).abs() < 0.008 * thermal && held == v + d;
                        ports[port] = held;
                        flows[port] += slopes[port][0] * (held - v);
                        port += 1;
                    }
                    Bend::Pair {
                        saturation,
                        thermal,
                    } => {
                        // Seen from the side it moves to.
                        let side = 1.0_f64.copysign(v + d);
                        let thermal = thermal[usize::from(side < 0.0)];
                        let held = side * hold(side * (v + d), side * v, saturation, thermal);
                        settled &= (held - v).abs() < 0.008 * thermal && held == v + d;
                        ports[port] = held;
                        flows[port] += slopes[port][0] * (held - v);
                        port += 1;
                    }
                    Bend::Channel { .. } => {
                        let next = damping * change[port + 1];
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
                        let guess = flows[port] + slopes[port][0] * d;
                        let next = if at_rest {
                            v + d
                        } else {
                            land(v + d, v, reach(bend, last))
                        };
                        ports[port] = next;
                        flows[port] = amplify(bend, next, last, power, at_rest).0;
                        settled &= next == v + d && (flows[port] - guess).abs() < 1e-5;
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

fn voltages_output(rows: &[f64]) -> f64 {
    rows.last().copied().unwrap_or(0.0)
}

/// Adds a matrix, stored by columns, times a vector. Four columns at a time, which
/// loads and stores the sums less often.
#[inline(always)]
fn combine(sums: &mut [f64], matrix: &[f64], known: &[f64]) {
    let rows = sums.len();
    debug_assert_eq!(matrix.len(), rows * known.len());
    let (fours, left) = known.as_chunks::<4>();
    let mut columns = matrix.chunks_exact(4 * rows);
    for (x, four) in fours.iter().zip(&mut columns) {
        let (ab, cd) = four.split_at(2 * rows);
        let ((a, b), (c, d)) = (ab.split_at(rows), cd.split_at(rows));
        let pairs = a.iter().zip(b).zip(c.iter().zip(d));
        for (sum, ((a, b), (c, d))) in sums.iter_mut().zip(pairs) {
            *sum += x[0] * a + x[1] * b + x[2] * c + x[3] * d;
        }
    }
    let columns = columns.remainder().chunks_exact(rows);
    for (x, column) in left.iter().zip(columns) {
        accumulate(sums, column, *x);
    }
}

#[inline(always)]
fn accumulate(sums: &mut [f64], column: &[f64], x: f64) {
    for (sum, k) in sums.iter_mut().zip(column) {
        *sum += k * x;
    }
}

/// A junction's current without its constant part, and its slope.
#[inline(always)]
fn exponential(v: f64, saturation: f64, thermal: f64) -> (f64, f64) {
    let scale = 1.0 / thermal;
    let e = saturation * (v * scale).clamp(-200.0, 200.0).exp();
    (e, e * scale)
}

/// An op-amp's output and its slope: one pole, slew limited, clipping at the
/// rails.
#[inline]
fn amplify(op_amp: &Bend, across: f64, last: f64, power: f64, at_rest: bool) -> (f64, f64) {
    let Bend::OpAmp {
        gain,
        keep,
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
        let leak = gain * (1.0 / DC_GAIN);
        let rise = gain * across;
        let slope = if rise.abs() > slew { 0.0 } else { gain };
        let open = last + rise.clamp(-slew, slew) + leak * middle;
        (open * keep, slope * keep)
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

/// The voltages between an op-amp's inputs at which it starts to clip or slew, for
/// the last output.
#[inline]
fn reach(op_amp: &Bend, last: f64) -> [f64; 2] {
    let Bend::OpAmp {
        gain,
        slew,
        low,
        high,
        ..
    } = *op_amp
    else {
        return [0.0; 2];
    };
    [
        (low - last).max(-slew) / gain,
        (high - last).min(slew) / gain,
    ]
}

/// Lets an op-amp not go from one limit to the other in one round, but only to where
/// it amplifies. Otherwise Newton's method, which sees no slope at either limit, may
/// jump back and forth forever.
#[inline]
pub(crate) fn land(v: f64, last: f64, [low, high]: [f64; 2]) -> f64 {
    if (last > high && v < low) || (last < low && v > high) {
        0.5 * (low + high)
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

fn player(stage: &'static Stage, values: &[f64], rate: f64) -> Box<dyn Player> {
    fn sized<const P: usize>(stage: &'static Stage, values: &[f64], rate: f64) -> Box<dyn Player> {
        let network = Network::<P>::new(stage, values, rate);
        let states = [network.state(), network.state()];
        Box::new(Playing { network, states })
    }
    macro_rules! any_of {
        ($ports:expr, $($count:literal)*) => {
            // A size of its own for each, so that the compiler can unroll loops.
            match $ports {
                $($count => sized::<$count>(stage, values, rate),)*
                count => unreachable!("{count} nonlinear ports are too many"),
            }
        };
    }
    let mut parts = Vec::new();
    (stage.parts)(values, &mut parts);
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

/// An effect that plays a schematic.
pub(crate) fn play(schematic: &'static Schematic, rate: f32) -> Box<dyn Effect> {
    play_finely(schematic, rate, &[])
}

/// The same with these stages at twice the rate, for diodes that turn an op-amp's
/// already steep edges into far steeper ones, which would alias.
pub(crate) fn play_finely(
    schematic: &'static Schematic,
    rate: f32,
    halved: &[usize],
) -> Box<dyn Effect> {
    let oversampler = Oversampler::new(rate);
    let ticks = (rate * GLIDE_SECONDS) as u32 / INTERVAL;
    let specs = schematic.params.iter();
    let values: Vec<f64> = specs.clone().map(|spec| f64::from(spec.default)).collect();
    let fine = f64::from(rate * oversampler.factor());
    let stages = schematic.stages.iter();
    let player_at = |(index, stage): (usize, &'static Stage)| -> Box<dyn Player> {
        if halved.contains(&index) {
            let (player, input) = (player(stage, &values, 2.0 * fine), [0.0; 2]);
            Box::new(Halved { player, input })
        } else {
            player(stage, &values, fine)
        }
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
            let mut player = player(stage, values, RATE);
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
        Capacitor as C, Diode, Inductor, Input, Jfet, OpAmp, Ota, Resistor as R, Supply, Transistor,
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

    #[test]
    fn opposite_diodes_go_together() {
        let [on, back] = [diode(1, 2), diode(2, 1)];
        assert_eq!(count_ports(&[on, back]), 1);
        assert_eq!(count_ports(&[on, on]), 2);
        assert_eq!(count_ports(&[on, back, on]), 2);
        assert_eq!(count_ports(&[on, back, on, back]), 2);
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
